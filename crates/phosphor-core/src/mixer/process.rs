//! One block of the mix, from the commands drained at its top to the
//! samples handed to the device: the window, recording, clip and pattern
//! playback, the two passes over the tracks, the buses, the master, the
//! metronome and the limiter.
//!
//! Moved out of the mixer's own file whole. One function, because the
//! block is one sequence and every step of it reads what the one before
//! left; the work each step hands off lives in the modules beside it.

use super::*;

impl Mixer {
    /// The tempo this block plays at, and how many ticks a frame is worth.
    ///
    /// One tempo for the song: the transport's own, read as it always was.
    /// A tempo map with changes: the map's tempo at the playhead, written
    /// back into the transport so the count-in and the screen read it too;
    /// and the block's ticks-per-frame taken from where the map says the
    /// playhead will be after it — the average over the block — so that a
    /// window ends where the next block starts even when a change falls
    /// inside it (see [`PlaybackWindow::MAX_TICK_GAP`]). The half tick is
    /// there so the window's `frames × rate` truncates to that span and not
    /// one under it. Effects, the arpeggiator and the sequencer's clock all
    /// read these, so they follow the map block by block. Inside the one
    /// block that straddles a change, events are placed by that average:
    /// a few milliseconds either side of exact at the change at most, and
    /// exact again from the next block's edge, which the transport lands on
    /// to the tick.
    pub(super) fn block_tempo(&mut self, transport: &Transport, tick: i64, frames: usize) -> (f64, f64) {
        let map = &*self.tempo_map;
        let fresh = std::mem::take(&mut self.tempo_map_fresh);
        // Following a MIDI clock, the master's tempo is the song's, set on
        // the transport by the follower: the map's tempos stand aside, and
        // the song plays as one of a single tempo.
        let following = self.follow.on();
        if following || map.is_constant() {
            // A map of one tempo arriving is the song's tempo being set — or
            // the last change being taken away, after the block before this
            // one wrote the old map's tempo into the transport.
            if fresh && !following {
                transport.set_tempo_centi(map.base_centibpm());
            }
            let bpm = transport.tempo_bpm();
            let tps = (bpm * Transport::PPQ as f64) / (60.0 * self.sample_rate as f64);
            // The playhead is steered into step with a followed master;
            // everything told a tempo — effects, MIDI effects, the clock
            // sent on — hears the master's own, so a synced delay does not
            // bend with each correction.
            let told = match self.follow.base().filter(|_| following) {
                Some(base) => f64::from(base) / 100.0,
                None => bpm,
            };
            return (told, tps);
        }
        let centibpm = map.centibpm_at(tick);
        transport.set_tempo_centi(centibpm);
        let frames = frames.max(1);
        let (end, _) = map.advance(tick, 0, frames as u64, self.sample_rate);
        let loop_end = transport.loop_end();
        let tps = if transport.is_looping() && tick < loop_end && end > loop_end {
            // The block goes round the loop: its window stops at the loop's
            // end, so its ticks are spread at the tempo up to there, not
            // at whatever follows the loop.
            (loop_end - tick) as f64 / map.frames_to(tick, loop_end, self.sample_rate).max(f64::MIN_POSITIVE)
        } else {
            ((end - tick) as f64 + 0.5) / frames as f64
        };
        (f64::from(centibpm) / 100.0, tps)
    }

    /// One block, or one part of the block a count-in runs out in: see
    /// [`Mixer::process`], in `count_in`.
    ///
    /// # Two passes
    ///
    /// ```text
    /// pass 1  every track: MIDI → instrument → buf_l/buf_r    ← the key tap
    /// pass 2  every track: buf → inserts → fader → pan → meter
    ///                                            ├→ send A ─┐
    ///                                            └→ send B ─┤
    /// buses   send sum → inserts → return → bus meter ───────┤
    /// master  mix ─────────────────────────────────────────→ inserts
    ///                                → metronome → limiter → out
    /// ```
    ///
    /// The split into two passes is what makes sidechaining honest. A single
    /// pass would let a compressor on track 3 key off track 1's *current*
    /// block and track 5's *previous* one, because track 5 has not rendered
    /// yet — a one-block error that depends on the order tracks happen to sit
    /// in and moves when the user reorders them. With every instrument
    /// rendered before any insert runs, every key is the same block, whatever
    /// the order.
    ///
    /// It also means pass 2 must not write over what pass 1 produced: a
    /// track's own buffers *are* the key tap, so the inserts run on the
    /// track's work pair (`work_l`/`work_r`) instead of in place. That is one
    /// memcpy per track per block, and it is what buys order-independence.
    ///
    /// Pass 2 is itself two halves. Every strip's inserts run first, each
    /// strip on its own ([`inserts`]); then, in track order, each strip's
    /// fader, pan, meter and sends add it into the mix. The first half is
    /// the expensive one and has no order; the second is cheap and keeps the
    /// summing order, which keeps the mix bit-identical however the first
    /// half was run.
    pub(super) fn process_block(&mut self, output: &mut [f32], midi_messages: &[MidiMessage], transport: &Transport) {
        // Fading tails make subnormal numbers, and subnormal arithmetic can be
        // many times slower than ordinary arithmetic: flush them to zero for
        // the whole block, the same way the worker threads always do, so a
        // track sounds the same whichever thread renders it. See
        // `crate::denormal`.
        let _no_denormals = crate::denormal::NoDenormals::new();

        // Bounded: whatever does not fit in this callback's budget is applied
        // by the next one, in order. See `commands`.
        let _ = self.drain_commands();
        let num_frames = output.len() / 2;
        growth::grow(self, num_frames);

        let playing = transport.is_playing();
        let stopped = self.was_playing && !playing;

        // ── Key listen clears itself on a stop ──
        //
        // The audio thread's own safety net, on the edge rather than on the
        // level: a front end that crashed, or a panel that was closed by
        // something that forgot, cannot leave a track monitoring its
        // sidechain for the rest of the session. Setting it while the
        // transport is already stopped is left alone, because auditioning a
        // key against live playing is a thing people do.
        if self.was_playing && !playing {
            self.key_listen = None;
            // A stop cuts clip playback mid-note, and the note-offs that
            // would have closed those notes never render. Anything in the
            // MIDI-FX layer that tracks held notes — the arpeggiator's
            // pool, a chord device's release book — would keep them
            // forever and fold them into whatever the player does next.
            // Flush on the edge: generated notes get their offs, the pools
            // empty, and the next play starts from what the hands say.
            for track in &mut self.tracks {
                for slot in &mut track.midi_fx {
                    slot.fx.flush(&mut track.midi_fx_owed);
                }
                // The follow stage's held pitches close the same way.
                track.follower.flush(&mut track.midi_fx_owed);
            }
        }
        self.was_playing = playing;

        let recording = transport.is_recording();
        let count_left = transport.count_in_remaining();
        let counting = count_left > 0;
        // Ticks until a take starts on its own — the count-in's end, or a
        // followed master's predicted downbeat: what a note struck a hair
        // early is measured against, to be written on the take's first tick.
        let early_window = if counting { Some(count_left) } else { self.follow.ahead() };
        let looping = transport.is_looping();
        let current_tick = transport.position_ticks();
        let (bpm, ticks_per_sample) = self.block_tempo(transport, current_tick, num_frames);
        let loop_end = transport.loop_end();
        // The punch keeps a take to the loop brace: notes inside it, a
        // recording a handle past each edge so its seams can crossfade.
        // Read at the block's first tick, two comparisons. Notes reach a
        // block further each way — a note is drained a block after it is
        // struck, so one struck on the punch-in arrives in the first block
        // past it — and the front end keeps the take's notes to the brace
        // exactly when it lands.
        let punch = transport.punch_window();
        let block_ticks = (num_frames as f64 * ticks_per_sample).ceil() as i64;
        let records_notes = recording && crate::transport::punch_reaches(punch, current_tick, block_ticks);
        let records_sound =
            recording && crate::transport::punch_reaches(punch, current_tick, crate::transport::PUNCH_HANDLE_TICKS);

        // ── The window ──
        //
        // The span of song time this callback renders, computed once and read
        // by everything that turns song time into notes. Clip playback and
        // pattern playback both take their events from this one value, which
        // is what makes them sample-identical on the same beat rather than
        // two implementations that have to be kept in agreement.
        //
        // A section jump waiting on a bar line inside this block ends the
        // window there, the way a loop's end does; the block after the jump
        // starts where it landed.
        let loop_region = looping.then(|| (transport.loop_start(), loop_end));
        let reach = current_tick + (num_frames as f64 * ticks_per_sample) as i64;
        let jump = transport
            .pending_jump()
            .filter(|&(at, _)| at > current_tick && at <= reach && loop_region.is_none_or(|(_, end)| at <= end))
            .map(|(at, to)| (to, at));
        let region = jump.or(loop_region);
        // Chance throws new dice each time the loop goes round: a playhead
        // that went backwards while the loop is on is a new pass, and a
        // stop puts the next play back on the first. Two comparisons a
        // block.
        if !playing {
            self.loop_pass = 0;
        } else if looping && self.last_window.is_some_and(|prev| current_tick < prev.position()) {
            self.loop_pass = self.loop_pass.wrapping_add(1);
        }
        let mut window =
            PlaybackWindow::for_block(current_tick, num_frames as u32, ticks_per_sample, region, self.last_window);
        if let Some(landed) = transport.take_landing() {
            window = window.landed(landed);
        }
        self.last_window = playing.then_some(window);
        // The same block, as audio clips read it: the transport's position
        // to the fraction of a tick, and the song's clock — its one tempo,
        // or the map — which they move through themselves, splitting at the
        // loop wrap. The map is borrowed for the block, not counted.
        // Following a MIDI clock, the clock is the tempos the song has
        // played at, so a clip sounding through a change plays on without
        // a seam (see `tempo_history`).
        let following = self.follow.on();
        if following {
            let history = &mut self.follow.history;
            if playing {
                history.block((current_tick, transport.residual()), transport.tempo_centi(), num_frames, self.sample_rate);
            } else {
                history.stop();
            }
        }
        let clock_map: &crate::tempo_map::TempoMap = &self.tempo_map;
        let audio_block = audio_clips::AudioBlock {
            frames: num_frames,
            playing,
            position: current_tick,
            residual: transport.residual(),
            clock: if following {
                audio_clips::Clock::Followed(&self.follow.history)
            } else if clock_map.is_constant() {
                audio_clips::Clock::Steady(transport.tempo_centi())
            } else {
                audio_clips::Clock::Map(clock_map)
            },
            // A jump back to an earlier section is a wrap from its bar line
            // to its target for this one block, so audio is split on the
            // very frame the transport jumps. A jump forward is played as
            // a jump: the next block finds the new place and fades to it.
            loop_region: jump.filter(|&(to, at)| to < at).or(loop_region),
            sample_rate: self.sample_rate,
            recording,
            punch,
        };
        // The playground's block: at the song's tempo — the playhead's
        // while it rolls, the song's own while it is stopped — and on the
        // song's grid while it rolls.
        self.playground.begin_block(&playground::Block {
            frames: num_frames,
            sample_rate: self.sample_rate,
            centibpm: if playing || following || clock_map.is_constant() {
                transport.tempo_centi()
            } else {
                clock_map.base_centibpm()
            },
            signature: clock_map.signature_at(0),
            song: playing.then_some(playground::SongAt {
                position: current_tick,
                residual: audio_block.residual,
                clock: audio_block.clock,
                map: clock_map,
            }),
        });
        // This block's input, or nothing: a block the engine did not
        // fill — no interface, or a render — has none.
        let inputs = input_block::Inputs::of_block(&self.input, &self.computer, num_frames);

        // Convert live MIDI to plugin events (reuse pre-allocated buffer).
        // Each event carries its age in ticks: how far into the past, in
        // song time, the note was actually struck. Messages arrive between
        // callbacks and are drained at the top of the next one, so with no
        // correction every note lands on a block edge — a 10ms-plus grid at
        // large buffers. The age puts it back where the player put it.
        self.live_events.clear();
        // The callback's one clock reading, moved on to where this part of
        // it begins: the take's part of a count-in's last block starts at
        // the downbeat, later in the callback than its top.
        let drain_micros = self.callback.clock(self.sample_rate);
        // The pair every live note is placed against, for the app's capture
        // to place notes by the same rule. Four atomic stores.
        transport.anchor.publish(current_tick, drain_micros);
        for msg in midi_messages {
            if let Some(ev) = midi_to_plugin_event(msg) {
                let age = event_age_ticks(
                    msg.received_micros,
                    drain_micros,
                    ticks_per_sample,
                    self.sample_rate,
                );
                self.live_events.push((ev, age));
            }
        }

        // Where the LFOs are, for the whole block: read off the song while
        // it plays, off the engine's own count while it is stopped.
        let lfo_clock = lfo::LfoClock::of(
            playing,
            (transport.position_exact(self.sample_rate), ticks_per_sample, bpm),
            audio_block.clock,
            (num_frames, self.lfo_free_frames, self.sample_rate),
        );
        if !playing {
            self.lfo_free_frames = self.lfo_free_frames.wrapping_add(num_frames as u64);
        }
        // Where the automation lanes read the song: the block's ticks, to
        // the fraction, as the LFOs read them; stopped, the playhead.
        let lane_start = transport.position_exact(self.sample_rate);
        let lane_ticks = (lane_start, lane_start + num_frames as f64 * ticks_per_sample);

        let live_events = std::mem::take(&mut self.live_events);
        // Spare lists in and waiting passes out, before any pass can end.
        self.clip_tx.service(self.retire.as_ref());
        let takes = &mut self.clip_tx;
        let bars = &self.tempo_map;
        let retire = self.retire.as_ref();
        let tempo_map = &*self.tempo_map;
        // Taken, not read: a discard applies to exactly one block, whether or
        // not anything was recording when it landed.
        let discard = std::mem::take(&mut self.discard_recording);
        let loop_pass = self.loop_pass;
        // The lanes' region: the loop's goes round, a jump's lands once.
        let lane_region = region.map(|(to, at)| (to, at, jump.is_none()));

        // ── Pass 1: every instrument into its own buffers ──
        //
        // Nothing downstream of the instrument happens here. What each track
        // leaves behind is the sidechain key tap: post-instrument,
        // pre-insert, and still there when pass 2 reads it. The events each
        // instrument plays are gathered first, in track order; the
        // instruments then run together.
        for track in &mut self.tracks {
            if track.buf_l.len() < num_frames {
                track.buf_l.resize(num_frames, 0.0);
                track.buf_r.resize(num_frames, 0.0);
            }
            track.buf_l[..num_frames].fill(0.0);
            track.buf_r[..num_frames].fill(0.0);
            track.plugin_events.clear();
            track.run_lfos(&lfo_clock);
            let mut jumped = false;
            track.run_envelopes(playing, lane_ticks, lane_region, &mut jumped);
            if jumped {
                track.lfos.mark_jumped();
            }

            // An audio track records here, before anything is heard: the
            // input raw, the edges as marks. See `track_record`.
            if track.kind == TrackKind::Audio {
                track.record_audio(inputs, &audio_block, records_sound, discard);
            }

            let is_midi_active = track.kind == TrackKind::Instrument
                && track.handle.config.is_midi_active();
            let is_armed = track.handle.config.is_armed();
            let should_record = playing && records_notes && is_armed && is_midi_active;

            // ── Recording: the take's edges. See `midi_record`. ──
            let edges = midi_record::RecordEdges {
                should_record,
                looping,
                loop_start: transport.loop_start(),
                loop_end,
                current_tick,
                discard,
                bars,
                retire,
            };
            midi_record::record_edges(track, takes, &edges);

            // Record live MIDI events (and pass through for monitoring).
            // Monitoring renders at the block edge — an already-played note
            // should sound as soon as possible. The recorded tick walks back
            // by the event's age, clamped to the take's start so a note
            // struck just before the loop wrapped lands on the downbeat
            // instead of before the take exists.
            //
            // And back by the plugins' delay too: the player kept time with
            // a mix heard that much late. See [`compensation`].
            //
            // During a count-in an armed track listens for the take's early
            // downbeat instead: how long before the count runs out each
            // note was struck, against the click as it was heard. Out of
            // a count the list is empty: the take's start, just above, has
            // written it, and nothing else may.
            // So does one waiting on a followed master's predicted
            // downbeat: the take starts there as it does on the count's.
            let counting_here = early_window.is_some() && is_armed && is_midi_active;
            if early_window.is_none() {
                track.early.clear();
            }
            // Which track a live message reaches is the track's book's
            // answer, not the target flag alone: a key's release and its
            // pressure go where its strike went, a pedal lifts where it went
            // down, even after the player has selected another track. See
            // `live_held`. A bit test an event, on an instrument track only.
            if track.kind == TrackKind::Instrument {
                let heard_late = delay_ticks(self.pdc_total, ticks_per_sample);
                track.live.arrive(is_midi_active, &mut track.plugin_events);
                for (ev, age_ticks) in &live_events {
                    if !track.live.admit(is_midi_active, ev) {
                        continue;
                    }
                    track.plugin_events.push(*ev);
                    if should_record {
                        let played_tick =
                            (current_tick - age_ticks - heard_late).max(track.record_buf.start_tick());
                        track.record_buf.record(played_tick, ev.status, ev.data1, ev.data2);
                    } else if counting_here {
                        let before = early_window.unwrap_or(0) + age_ticks + heard_late;
                        track.early.hear(ev.status, ev.data1, ev.data2, before <= RecordBuffer::ANTICIPATION);
                    }
                }
                track.live.settle(is_midi_active, &mut track.plugin_events);
            } else if track.kind == TrackKind::Audio && Self::plays_to_own_keys(track) {
                // An audio track whose insert plays to the keys — Tune on a
                // voice, the melody played live — takes them by the same
                // book while the keyboard reaches it. Only its inserts hear
                // them: it has no instrument, and records no notes.
                let hears = track.handle.config.is_midi_active();
                track.live.arrive(hears, &mut track.plugin_events);
                for (ev, _) in &live_events {
                    if track.live.admit(hears, ev) && track.plugin_events.len() < track.plugin_events.capacity() {
                        track.plugin_events.push(*ev);
                    }
                }
                track.live.settle(hears, &mut track.plugin_events);
            }

            // ── Chance ──
            //
            // Decided here, as the notes are gathered and before the chord
            // follow and the MIDI effects, so a note that does not play never
            // reaches an arpeggiator's pool. A note-off still owed to a
            // skipped note belongs to a time a stop, a jump or the loop's
            // wrap has left behind, so the book starts clean with the window.
            let dice = crate::chance::Dice { seat: track.handle.config.seat(), pass: loop_pass };
            // The clip notes sounding end with them — and, after an edit to
            // the clips, any whose off is no longer coming. See `sounding`.
            let edited = std::mem::take(&mut track.sounding.edited);
            if !playing || !window.is_continuous() {
                track.skipped.clear();
                track.sounding.release_all(&mut track.plugin_events);
            } else if edited {
                track.sounding.release_orphans(&track.clips, window.from(), &mut track.plugin_events);
            }

            // ── Pattern playback ──
            //
            // Before the clips, and unconditionally: a player that has just
            // been stopped still has note-offs to write, and the transport
            // being stopped is exactly when it has to write them.
            if let Some(ref mut player) = track.pattern {
                let mut sink = TrackEventSink { events: &mut track.plugin_events, window: &window };
                player.render(&window, playing, tempo_map, dice, &mut sink);
                track.handle.pattern.publish(
                    player.live_slot(),
                    player.queued_slot(),
                    player.current_step(),
                    playing && player.is_playing(),
                );
            }

            // ── Clip playback ──
            //
            // Same window, same `sample_offset`. The loop wrap needs no
            // branch of its own any more: the window already starts at the
            // loop point when the transport has just gone round. A track
            // the playground is playing a clip of has that in place of its
            // arrangement, the way a session clip overrides one.
            // What the arrangement has sounding is released as a player
            // takes the track — first, so the player's own notes on the
            // same keys come after the releases — or they would hang.
            let held = self.playground.holds_arrangement(track.id);
            if held {
                track.sounding.release_all(&mut track.plugin_events);
            }
            self.playground.track_events(track.id, &track.clips, &mut track.plugin_events);
            if playing && !track.clips.is_empty() && !held {
                for clip in &track.clips {
                    for (tick, event) in clip.events_between(window.from(), window.to()) {
                        if track.plugin_events.len() >= track.plugin_events.capacity() {
                            break;
                        }
                        if !track.skipped.admit(dice, tick, event) {
                            continue;
                        }
                        track.sounding.note(event.status, event.data1, event.data2);
                        track.plugin_events.push(MidiEvent {
                            sample_offset: window.sample_offset(tick),
                            status: event.status,
                            data1: event.data1,
                            data2: event.data2,
                        });
                    }
                }
            }

            if !track.plugin_events.is_empty() {
                sort_events_by_offset(&mut track.plugin_events);
            }

            // ── Chord follow, then the MIDI effects ──
            //
            // Where a clip of the arrangement begins in this window, if one
            // does: a walk through the Tonnetz starts again there. A walk
            // over the clips, which are a handful, once a block.
            let clip_start = (playing && !held)
                .then(|| track.clips.iter().map(|c| c.start_tick).filter(|&t| window.contains(t)).min())
                .flatten()
                .map(|t| window.sample_offset(t));
            let ctx = crate::midi_fx::MidiFxContext {
                sample_rate: self.sample_rate as f32,
                tempo_bpm: bpm,
                playing,
                num_frames: num_frames as u32,
                block_start_tick: current_tick,
                ticks_per_sample,
                chords: &self.chord_map,
                first_tick: window.from(),
                clip_start,
            };
            track.run_midi_stage(&ctx, &mut self.midi_fx_scratch);

            // Track position for wrap detection (used by both recording and playback)
            if playing {
                track.last_record_tick = current_tick;
            }
        }
        self.live_events = live_events;

        // ── The sidechain keys ──
        //
        // Every slot's, resolved from the stored identity to a position
        // every block, never cached: a track that has been deleted must
        // fall back to the internal key *this* block rather than reading
        // whatever now sits where it used to. A key that names this same
        // track is no key at all. Monitoring a slot's key needs it resolved
        // whether or not its effect asked for one — the point of the switch
        // is to hear what a compressor *would* be keying off.
        //
        // At most six slots a track, each a walk of the track list only
        // when it names a key: the cost the one key a track had before.
        //
        // Settled before any sound is made, because it decides which
        // strips can run alongside their own instrument.
        let key_listen = self.key_listen;
        for index in 0..self.tracks.len() {
            let track = &self.tracks[index];
            let listened = inserts::listened_slot(key_listen, track.id);
            let mut from = [None; MAX_FX_SLOTS];
            for (at, slot) in track.chain.slots().enumerate() {
                // A frozen track's inserts are in its frozen audio: there
                // is nothing left on it to key.
                from[at] = slot
                    .key()
                    .source()
                    .filter(|_| !track.is_frozen() && (slot.effect().wants_key() || listened == Some(at)))
                    // A group is never a key: what a key reads is a track's
                    // own sound before its inserts, and a group's is its
                    // tracks' sum, which is not made until after every
                    // keyed strip has run — a key on one would read
                    // silence. The slot keys off its own track instead, as
                    // with a key whose track is gone.
                    //
                    // Nor is a frozen track: its sound before its inserts
                    // is gone, rendered into audio that is after them —
                    // keying off that would duck differently from the song
                    // as it was. The slot keys off its own track, and the
                    // front end says so.
                    .and_then(|id| {
                        self.tracks.iter().position(|t| t.id == id && t.kind != TrackKind::Group && !t.is_frozen())
                    })
                    .filter(|&position| position != index);
            }
            let track = &mut self.tracks[index];
            for (slot, from) in track.chain.slots_mut().zip(from) {
                slot.key.from = from;
                slot.key.tap = None;
            }
            track.keyed = from.iter().any(Option::is_some);
            if track.work_l.len() < num_frames {
                track.work_l.resize(num_frames, 0.0);
                track.work_r.resize(num_frames, 0.0);
            }
        }
        // A key that names one pad of its track: see `pad_keys`.
        pad_keys::resolve(&mut self.tracks, num_frames);
        let retire = self.retire.as_ref();
        pad_keys::release_unused(&mut self.tracks, |taps| retire_to(retire, Retired::PadTaps(taps)));
        // The notes an insert plays to, every track's list now complete.
        Self::hand_out_notes(&mut self.tracks, &mut self.note_scratch);

        // Where the song is, for whatever syncs to it: a few binary searches
        // of the map, once a block. A song of one tempo is the transport's
        // own tempo, which the map need not know about yet.
        let context = FxContext {
            sample_rate: self.sample_rate as f32,
            tempo_bpm: bpm as f32,
            playing,
            transport: self.tempo_map.transport_at(current_tick, bpm, playing),
            key: None,
            // The chords as the MIDI effects read them, and where the block
            // stands in the song, for an effect that follows them.
            chords: &self.chord_map,
            tick: window.from(),
            ticks_per_sample,
            // Each slot that plays to notes is handed its own by the chain.
            notes: crate::fx::NO_NOTES,
        };

        // ── Every instrument, and every unkeyed strip, spread over the cores ──
        //
        // The events are assembled; what is left is the sound, and each
        // track's touches only that track — its inserts too, unless another
        // track keys them, so they run straight after its instrument in the
        // same job.
        {
            let each = EachMut::new(&mut self.tracks);
            self.workers.for_each(each.len(), &|index| {
                // SAFETY: the job's own index.
                let track = unsafe { each.get(index) };
                track.render_source(num_frames, &audio_block, inputs, &context);
                // A frozen track's inserts are in its frozen audio; a
                // group's wait for its children's sum.
                if track.is_frozen() {
                    track.frozen_strip(num_frames, &context);
                } else if !track.keyed && track.kind != TrackKind::Group {
                    track.render_unkeyed_strip(num_frames, key_listen, &context);
                }
            });
        }

        // ── Pass 2: inserts, fader, pan, meters, sends ──

        // How far every meter falls this block, worked out once for all.
        let vu_release = crate::engine::vu_release(num_frames, self.sample_rate as f32);

        // Buses and the master are exempt from solo. Without that, soloing
        // one track takes the reverb return with it and the mix goes dry —
        // and since the buses are not in the track list at all, the exemption
        // is structural rather than a rule someone has to remember.
        let any_solo = self
            .tracks
            .iter()
            .any(|t| !is_bus(t.kind) && t.handle.config.is_soloed());

        // Reuse pre-allocated scratch buffers for master mix.
        // Swap out of self to avoid borrow conflicts in the track loop.
        let mut master_l = std::mem::take(&mut self.scratch_l);
        let mut master_r = std::mem::take(&mut self.scratch_r);
        // Dead code in practice, and deliberately kept. `max_buffer_size` is
        // the largest block the device said it could deliver, so a block that
        // does not fit means a driver exceeded its own stated maximum. One
        // allocation is a glitch; the alternative here is wrong output or a
        // panic on the audio thread.
        if master_l.len() < num_frames {
            master_l.resize(num_frames, 0.0);
            master_r.resize(num_frames, 0.0);
        }
        master_l[..num_frames].fill(0.0);
        master_r[..num_frames].fill(0.0);

        {
            // Disjoint fields, borrowed at once: the track list is split
            // around the track being rendered so its key can be read out of
            // one of the halves, while the work buffers and the crossfade
            // scratch come from the mixer itself.
            let Self {
                tracks, returns, workers, has_groups, direct_pdc, live_input, playground, cue_l, cue_r, cue_frames, callback, stems,
                feed_scratch, ..
            } = self;
            // Someone can be playing along only while the song is not just
            // playing back: stopped, or recording. See `mix::Pass`.
            let (has_groups, live_input) = (*has_groups, *live_input && (!playing || recording));

            // Which returns take their sends before the fader: a bit each,
            // eight looks a block.
            let mut pre_sends = 0u8;
            for (slot, bus) in returns.iter_mut().enumerate() {
                bus.begin_block(num_frames);
                pre_sends |= u8::from(bus.pre_fader) << slot;
            }

            // ── The keyed strips, spread over the cores ──
            //
            // Every other strip ran beside its instrument. These read
            // another track's instrument as well, so they wait until every
            // instrument is done — and when nothing is keyed, which is most
            // sessions, there is no second batch at all.
            if tracks.iter().any(|t| t.keyed) {
                let strips = inserts::Strips::new(tracks, num_frames, key_listen);
                workers.for_each(strips.len(), &|index| {
                    if strips.keyed(index) {
                        // SAFETY: each index is one job.
                        unsafe { strips.run(index, &context) };
                    }
                });
            }

            // ── Fader, pan, meter, sends — into the master or the groups,
            // and the groups into the master. See [`mix`].
            playground.render_audio(num_frames);
            mix::mix_tracks(
                tracks,
                (returns, feed_scratch),
                workers,
                (&mut master_l[..num_frames], &mut master_r[..num_frames]),
                playground,
                stems.as_mut(),
                &mix::Pass { frames: num_frames, any_solo, has_groups, key_listen, context: &context, live_input, vu_release, pre_sends },
            );

            // ── The buses ──
            //
            // Their own inserts, then their returns into the mix, in slot
            // order: A before B, as always. A slot nothing feeds and nothing
            // is in returns at once from its job.
            {
                let each = EachMut::new(returns.as_mut_slice());
                workers.for_each(each.len(), &|index| {
                    // SAFETY: the job's own index.
                    inserts::run_bus(unsafe { each.get(index) }, num_frames, &context);
                });
            }
            // The master holds only the tracks' direct sum so far: held back
            // here to meet the latest bus's return.
            if let Some(line) = direct_pdc.as_mut() {
                line.process(&mut master_l[..num_frames], &mut master_r[..num_frames]);
            }
            for (slot, bus) in returns.iter_mut().enumerate() {
                let played = return_bus(bus, &mut master_l[..num_frames], &mut master_r[..num_frames], vu_release);
                // A render of stems takes the same samples into the
                // return's own: eight look-ups a block, in that render only.
                if let Some((stems, at)) = stems.as_mut().and_then(|s| s.bus(slot).map(|at| (s, at))) {
                    stems.take_return(at, num_frames, bus, played);
                }
            }
            // The decks through the crossfader, ahead of the master's
            // inserts so they play through them; the cue beside — where
            // this part sits in the callback, which the take's part of a
            // count-in's last block does not start at the top of.
            let (at, end) = (callback.at, callback.at + num_frames);
            if cue_l.len() < end {
                cue_l.resize(end, 0.0);
                cue_r.resize(end, 0.0);
            }
            // Each loop through its circle's own effects first, so the
            // crossfader carries their tails as it carries the loop.
            playground.run_fx(num_frames, &context);
            let cued = playground.finish(
                (&mut master_l[..num_frames], &mut master_r[..num_frames]),
                (&mut cue_l[at..end], &mut cue_r[at..end]),
                num_frames,
            );
            if cued {
                // A part before this one that cued nothing is silence.
                let from = (*cue_frames).min(at);
                cue_l[from..at].fill(0.0);
                cue_r[from..at].fill(0.0);
                *cue_frames = end;
            } else if at == 0 {
                *cue_frames = 0;
            }
        }

        // ── The master's inserts, then its fader ──
        //
        // Ahead of the metronome and the limiter: the click is a monitoring
        // aid rather than part of the mix, and the limiter is a safety device
        // rather than a slot. Post-insert, the way a console's master fader
        // sits after its inserts, so a compressor there sees the same level
        // whatever the fader says.
        if !self.master_chain.is_empty() {
            self.master_chain.process(
                &mut master_l[..num_frames],
                &mut master_r[..num_frames],
                &context,
                &mut self.fx_scratch,
            );
        }
        let master_gain = strip_gain(self.master_handle.as_deref());
        // Unity is left alone rather than multiplied, so a song that never
        // touched the master is the very same samples it always was. Mute
        // writes zeros rather than multiplying by zero: `NaN * 0.0` is
        // `NaN`, and a muted master has to be silent.
        if master_gain == 0.0 {
            master_l[..num_frames].fill(0.0);
            master_r[..num_frames].fill(0.0);
        } else if master_gain != 1.0 {
            for i in 0..num_frames {
                master_l[i] *= master_gain;
                master_r[i] *= master_gain;
            }
        }

        // Write tracks to interleaved output
        for i in 0..num_frames {
            output[i * 2] = master_l[i];
            output[i * 2 + 1] = master_r[i];
        }
        // The setup card's tone, after the master fader so a muted song
        // still sounds it — it is a test of the speakers, not of the song.
        if let Some(tone) = self.test_tone.as_mut() {
            tone.add(&mut output[..num_frames * 2], self.sample_rate);
        }
        self.input.done();
        self.computer.done();

        // Return scratch buffers to self (no allocation, just moves)
        self.scratch_l = master_l;
        self.scratch_r = master_r;

        // ── Out to hardware: the routed tracks and the clock. See
        // `midi_out`. Nothing on a render, which has no ring.
        let clock = clock_out::ClockBlock {
            playing,
            position: transport.position_exact(self.sample_rate),
            ticks_per_frame: ticks_per_sample,
            map: None,
            frames: num_frames,
            loop_region,
            bpm,
            sample_rate: self.sample_rate,
        };
        self.send_midi_out(clock, any_solo, (stopped, counting));

        // Mix metronome click into output (after tracks, so it's always
        // audible) — the count-in's own while one runs, see `count_in`.
        if counting {
            self.count_in_click(output, transport, current_tick, ticks_per_sample);
        } else if let Some((bpm, pattern)) = self.practice_click {
            // The practice room's click owns the metronome while it is set:
            // free-running on its own beat phase, transport ignored, so a
            // player can drill with the song stopped — or with it playing,
            // where the ordinary metronome would double it.
            self.was_counting = false;
            let mut phase = self.practice_beat_phase;
            self.metronome.practice_click(output, bpm, pattern, &mut phase);
            self.practice_beat_phase = phase;
        } else {
            self.was_counting = false;
            self.metronome.process(output, transport, &self.tempo_map, ticks_per_sample, self.pdc_total);
        }

        // ── Master limiter ──
        // Everything that reaches the device passes through here, the
        // metronome included: it is summed on top of the track mix, so
        // limiting before it would leave a gap in the guarantee.
        if self.limiting {
            self.limiter.process(output);
        }
        // A set being recorded takes what leaves for the device, to the
        // sample: what is recorded is what was heard.
        if let Some(tap) = self.set_tap.as_mut().filter(|_| self.recording_set) {
            tap.push_block(&output[..num_frames * 2]);
        }
        // The scope reads the same frames, while it is open.
        if let Some(tap) = self.scope_tap.as_mut() {
            tap.push_block(&output[..num_frames * 2]);
        }

        // What it took off, as a number a meter can draw. Computed here
        // rather than in the UI because only this side sees every sample —
        // see `fx::GrBallistics`.
        self.limiter_gr.publish(
            &self.limiter_gr_meter,
            self.limiter.block_min_gain,
            num_frames,
            self.sample_rate as f32,
        );

        // Master VU (includes metronome), read after limiting so the meter
        // shows what actually left rather than what would have.
        let mut mp_l = 0.0f32;
        let mut mp_r = 0.0f32;
        for i in 0..num_frames {
            mp_l = mp_l.max(output[i * 2].abs());
            mp_r = mp_r.max(output[i * 2 + 1].abs());
        }

        self.master_vu.publish(mp_l, mp_r, vu_release);
        if let Some(handle) = &self.master_handle {
            handle.vu.publish(mp_l, mp_r, vu_release);
        }

        // ── The mono check ──
        // Last of all, after everything that measures or keeps the mix: the
        // sides added and halved, as a console's mono button sums them, so
        // a centred sound keeps its level and what is wide thins out.
        if self.mono_check {
            for frame in output[..num_frames * 2].as_chunks_mut::<2>().0 {
                let mid = (frame[0] + frame[1]) * 0.5;
                frame[0] = mid;
                frame[1] = mid;
            }
        }
    }
}
