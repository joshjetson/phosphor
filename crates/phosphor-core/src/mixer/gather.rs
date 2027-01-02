//! Pass 1's gathering: the events a track plays this block, in the order
//! they are decided — the live keys by each track's book, then chance, a
//! pattern, the playground and the arrangement's clips — sorted, ready
//! for the chord follow and the MIDI effects (`midi_stage`).
//!
//! Each piece is a track's own, handed what of the block it needs, so
//! `process` reads as the order things happen in and this file holds how.

use super::*;

/// How one track takes this block's live keys.
pub(super) struct LiveTake {
    /// Whether the keys reach this track now — its book decides the rest.
    pub hears: bool,
    /// A take is recording on it: each note written where it was played.
    pub should_record: bool,
    /// A count-in or a followed master's downbeat is coming: notes struck
    /// early are kept for the take's first tick.
    pub counting: bool,
    pub early_window: Option<i64>,
    /// How late the player heard the mix, ticks: what a note is walked
    /// back by.
    pub heard_late: i64,
    pub current_tick: i64,
}

/// The song's side of the block, as the clips and a pattern read it.
pub(super) struct SongBlock<'a> {
    pub playing: bool,
    pub window: &'a PlaybackWindow,
    pub tempo_map: &'a crate::tempo_map::TempoMap,
    pub loop_pass: u32,
}

impl AudioTrack {
    /// This block's live keys, through the track's book: which track a
    /// message reaches is the book's answer, not the target flag alone — a
    /// key's release and its pressure go where its strike went, a pedal
    /// lifts where it went down, even after the player has selected
    /// another track (see `live_held`). An instrument's track plays them,
    /// recording while a take runs; an audio track whose insert plays to
    /// its own keys (Tune on a voice, the melody played live) takes them
    /// for its inserts alone and records nothing. A bit test an event.
    pub(super) fn take_live(&mut self, live: &[(MidiEvent, i64)], take: &LiveTake) {
        let instrument = self.kind == TrackKind::Instrument;
        if !instrument && !(self.kind == TrackKind::Audio && Mixer::plays_to_own_keys(self)) {
            return;
        }
        self.live.arrive(take.hears, &mut self.plugin_events);
        for (ev, age_ticks) in live {
            if !self.live.admit(take.hears, ev) {
                continue;
            }
            if !instrument {
                if self.plugin_events.len() < self.plugin_events.capacity() {
                    self.plugin_events.push(*ev);
                }
                continue;
            }
            self.plugin_events.push(*ev);
            if take.should_record {
                let played_tick = (take.current_tick - age_ticks - take.heard_late).max(self.record_buf.start_tick());
                self.record_buf.record(played_tick, ev.status, ev.data1, ev.data2);
            } else if take.counting {
                let before = take.early_window.unwrap_or(0) + age_ticks + take.heard_late;
                self.early.hear(ev.status, ev.data1, ev.data2, before <= RecordBuffer::ANTICIPATION);
            }
        }
        self.live.settle(take.hears, &mut self.plugin_events);
    }

    /// The song's notes for this block: chance's dice, a pattern, the
    /// playground's clip or the arrangement's, then every event sorted.
    /// Answers whether the playground holds the track in place of its
    /// arrangement.
    pub(super) fn gather_song(&mut self, song: &SongBlock<'_>, playground: &mut playground::Playground) -> bool {
        let window = song.window;
        // ── Chance ──
        //
        // Decided here, as the notes are gathered and before the chord
        // follow and the MIDI effects, so a note that does not play never
        // reaches an arpeggiator's pool. A note-off still owed to a
        // skipped note belongs to a time a stop, a jump or the loop's
        // wrap has left behind, so the book starts clean with the window.
        let dice = crate::chance::Dice { seat: self.handle.config.seat(), pass: song.loop_pass };
        // The clip notes sounding end with them — and, after an edit to
        // the clips, any whose off is no longer coming. See `sounding`.
        let edited = std::mem::take(&mut self.sounding.edited);
        if !song.playing || !window.is_continuous() {
            self.skipped.clear();
            self.sounding.release_all(&mut self.plugin_events);
        } else if edited {
            self.sounding.release_orphans(&self.clips, window.from(), &mut self.plugin_events);
        }

        // ── Pattern playback ──
        //
        // Before the clips, and unconditionally: a player that has just
        // been stopped still has note-offs to write, and the transport
        // being stopped is exactly when it has to write them.
        if let Some(ref mut player) = self.pattern {
            let mut sink = TrackEventSink { events: &mut self.plugin_events, window };
            player.render(window, song.playing, song.tempo_map, dice, &mut sink);
            self.handle.pattern.publish(
                player.live_slot(),
                player.queued_slot(),
                player.current_step(),
                song.playing && player.is_playing(),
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
        let held = playground.holds_arrangement(self.id);
        if held {
            self.sounding.release_all(&mut self.plugin_events);
        }
        playground.track_events(self.id, &self.clips, &mut self.plugin_events);
        if song.playing && !self.clips.is_empty() && !held {
            for clip in &self.clips {
                for (tick, event) in clip.events_between(window.from(), window.to()) {
                    if self.plugin_events.len() >= self.plugin_events.capacity() {
                        break;
                    }
                    if !self.skipped.admit(dice, tick, event) {
                        continue;
                    }
                    self.sounding.note(event.status, event.data1, event.data2);
                    self.plugin_events.push(MidiEvent {
                        sample_offset: window.sample_offset(tick),
                        status: event.status,
                        data1: event.data1,
                        data2: event.data2,
                    });
                }
            }
        }

        if !self.plugin_events.is_empty() {
            sort_events_by_offset(&mut self.plugin_events);
        }
        held
    }
}
