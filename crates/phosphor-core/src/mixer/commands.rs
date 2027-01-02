//! The mixer's command queue: what each command does when it is applied.
//! What each costs, and how much of the queue one callback drains, is
//! `command_cost`.
//!
//! Moved out of the mixer's own file whole; the audio path that calls
//! [`Mixer::drain_commands`] once a block is in `process.rs`.

use super::command_cost::{command_cost, COMMAND_BUDGET, MAX_RANGE_PADS};
use super::*;
use crate::fx::tap::{FxTap, TapAt};
use crate::modulation::{ChainEdit, Target};
use phosphor_plugin::PartTap;

impl Mixer {
    /// Put a built track in the mix. Moves only: the track list has room
    /// for [`TRACK_CAPACITY`] tracks, the takes' pool for their spares, and
    /// the groups' walk allocates nothing.
    fn install_track(&mut self, mut track: AudioTrack) {
        // A track that records notes brings the spare lists its takes are
        // handed on with — see `takes`.
        if track.kind == TrackKind::Instrument {
            self.clip_tx.add_track(&mut track);
        }
        self.tracks.push(track);
        self.resolve_groups();
    }

    /// The effect tap moved to `at`, or taken away. The old one comes out
    /// of whatever held it — a chain, the playground, a Dream instrument;
    /// one since removed holds none to take — and every tap that leaves
    /// goes home to be dropped, as does a new one with nowhere to go.
    fn set_fx_tap(&mut self, at: TapAt, tap: Option<Box<FxTap>>) {
        let gone: Option<PartTap> = match self.fx_tap_at.take() {
            Some(TapAt::Strip(target)) => self.chain_mut(target).and_then(|c| c.set_tap(None)).map(|t| t as PartTap),
            Some(TapAt::Circle(_)) => self.playground.set_tap(None).map(|t| t as PartTap),
            Some(TapAt::Layer { track, part }) => self.instrument_mut(track).and_then(|i| i.swap_part_tap(part, None)),
            None => None,
        };
        if let Some(gone) = gone {
            self.retire(Retired::FxTap(gone));
        }
        let Some(tap) = tap else { return };
        let refused: Option<PartTap> = match at {
            TapAt::Strip(target) => match self.chain_mut(target) {
                Some(chain) => chain.set_tap(Some(tap)).map(|t| t as PartTap),
                None => Some(tap),
            },
            TapAt::Circle(circle) => self.playground.set_tap(Some((circle, tap))).map(|t| t as PartTap),
            TapAt::Layer { track, part } => match self.instrument_mut(track) {
                Some(instrument) => instrument.swap_part_tap(part, Some(tap)),
                None => Some(tap),
            },
        };
        self.fx_tap_at = Some(at);
        if let Some(refused) = refused {
            self.retire(Retired::FxTap(refused));
        }
    }

    /// The instrument on track `track_id`, when there is one — what every
    /// sampler command is addressed to.
    fn instrument_mut(&mut self, track_id: usize) -> Option<&mut Box<dyn Plugin>> {
        self.tracks.iter_mut().find(|t| t.id == track_id)?.instrument.as_mut()
    }

    /// What a track, an instrument or an effect for this mixer is built
    /// to, for the front end to build them with — see [`TrackShape`].
    #[must_use]
    pub fn track_shape(&self) -> TrackShape {
        TrackShape::new(self.sample_rate, self.max_buffer_size)
    }

    /// Apply every queued command now, however many there are.
    ///
    /// For an offline mixer only: a render builds its whole song before the
    /// first block and has no deadline to spread the work over. **Never call
    /// this on the audio thread** — it is unbounded, and loading a song here
    /// allocates instruments, delay lines and pads by the dozen. The
    /// callback's own [`Mixer::process`] drains under a budget instead.
    pub fn apply_pending(&mut self) {
        while let Ok(cmd) = self.command_rx.try_recv() {
            self.apply_command(cmd);
        }
    }

    /// Apply queued commands until the callback's budget is spent.
    ///
    /// Returns the units spent, which is what the tests assert the bound on.
    ///
    /// Anything left in the channel stays there, in the order it was sent, and
    /// the next callback continues from it. That is the whole of the ordering
    /// guarantee: commands are taken one at a time from a FIFO and applied
    /// immediately, so `AddTrack` before `SetInstrument` for the same track
    /// cannot be seen the other way round even when the two land in different
    /// callbacks.
    pub(super) fn drain_commands(&mut self) -> u32 {
        let mut spent = 0;
        while spent < COMMAND_BUDGET {
            let Ok(cmd) = self.command_rx.try_recv() else { break };
            spent += command_cost(&cmd);
            self.apply_command(cmd);
        }
        spent
    }

    pub(super) fn apply_command(&mut self, cmd: MixerCommand) {
        // A chain staged for a launch goes with the very next command, or
        // not at all — see `playground::LoopFx::Stage`.
        let stages = matches!(cmd, MixerCommand::LoopFx(playground::LoopFx::Stage { .. }));
        self.apply_one(cmd);
        if !stages {
            self.playground.unstage();
        }
    }

    fn apply_one(&mut self, cmd: MixerCommand) {
        match cmd {
            // The `kind` finally decides something: a bus handle attaches to
            // the strip it names instead of becoming a track. The returns'
            // slots and the master are permanent strips, built with the
            // mixer — a second `AddTrack` for one of them replaces the
            // handle rather than making a second bus; the one it replaces
            // goes home.
            MixerCommand::AddTrack { kind, handle } => {
                let strip = match kind {
                    TrackKind::Return(slot) => &mut self.returns[slot.index()].handle,
                    // The master's handle carries its fader and mute, read
                    // once a block after the master's inserts, and the meter
                    // its own row on the track strip draws.
                    TrackKind::Master => &mut self.master_handle,
                    // A group is a strip like any track's, with no
                    // instrument in its slot: what is in its buffers is its
                    // children's. Built here, allocating — the tools' and
                    // tests' road; the live engine and renders build it
                    // first (`InstallTrack`).
                    TrackKind::Instrument | TrackKind::Audio | TrackKind::Group => {
                        let track = AudioTrack::new(handle, self.sample_rate, self.max_buffer_size);
                        self.install_track(track);
                        return;
                    }
                };
                if let Some(old) = strip.replace(handle) {
                    self.retire(Retired::Handle(old));
                }
            }
            MixerCommand::InstallTrack(track) => self.install_track(track),
            // The tools' and the tests' road: built here, allocating, by
            // the same hands the front end builds with, then installed as
            // the live engine's are.
            raw @ (MixerCommand::SetInstrument { .. }
            | MixerCommand::AddFx { .. }
            | MixerCommand::AddChannel { .. }
            | MixerCommand::AddMidiFx { .. }
            | MixerCommand::SetSamplerChild { .. }
            | MixerCommand::SetKeyPad { pad: Some(_), taps: None, .. }) => {
                let built = self.track_shape().built(raw);
                self.apply_one(built);
            }
            MixerCommand::InstallInstrument { track_id, instrument } => {
                // A Dream layer's tap moves from the instrument going to the
                // one coming, so a patch rebuilt in place with its panel open
                // keeps being heard.
                let layer = match self.fx_tap_at {
                    Some(TapAt::Layer { track, part }) if track == track_id => Some(part),
                    _ => None,
                };
                match self.tracks.iter_mut().find(|t| t.id == track_id) {
                    Some(track) => {
                        track.forget_instrument_lfos();
                        let mut instrument = instrument;
                        let mut refused = None;
                        if let (Some(part), Some(old)) = (layer, track.instrument.as_mut()) {
                            let tap = old.swap_part_tap(part, None);
                            refused = instrument.swap_part_tap(part, tap);
                        }
                        if let Some(old) = track.instrument.replace(instrument) {
                            self.retire(Retired::Instrument(old));
                        }
                        if let Some(refused) = refused {
                            self.retire(Retired::FxTap(refused));
                        }
                    }
                    // A track removed while this was on its way.
                    None => self.retire(Retired::Instrument(instrument)),
                }
            }
            MixerCommand::RemoveTrack { track_id } => {
                if let Some(at) = self.tracks.iter().position(|t| t.id == track_id) {
                    let track = self.tracks.remove(at);
                    midi_out::cut(self.midi_out.as_mut(), track.midi_route);
                    if track.kind == TrackKind::Instrument {
                        self.clip_tx.remove_track();
                    }
                    // The whole track goes home to be freed — instrument,
                    // inserts, buffers, record list, clips — not one piece
                    // of it here.
                    self.retire(Retired::Track(track));
                }
                self.resolve_groups();
            }
            MixerCommand::SetParameter { track_id, param_index, value } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(ref mut inst) = track.instrument {
                        inst.set_parameter(param_index, value);
                    }
                    track.rebase_lfos(Target::Instrument(param_index), value);
                    track.touch_envelope(Target::Instrument(param_index), Some(value));
                }
            }
            MixerCommand::CreateClip { track_id, start_tick, length_ticks } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.clips.push(MidiClip::new(start_tick, length_ticks, Vec::new()));
                    // Any clip edit may take away a sounding note's off —
                    // see `sounding`.
                    track.sounding.edited = true;
                }
            }
            MixerCommand::UpdateClip { track_id, clip_index, events } => {
                // Sorted where they were built — offs first, controllers
                // between, ons last (see `clip::sort_clip_events`) — so the
                // callback does no work that grows with the clip. The list
                // they replace, or these when there is no such clip, go
                // back to be freed off this thread.
                debug_assert!(crate::clip::clip_events_sorted(&events), "a clip's events arrived out of order");
                let mut gone = events;
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.sounding.edited = true;
                    if let Some(clip) = track.clips.get_mut(clip_index) {
                        std::mem::swap(&mut clip.events, &mut gone);
                    }
                }
                // A new clip's empty list holds nothing to free, and is not
                // worth a place on the channel.
                if gone.capacity() > 0 {
                    self.retire(Retired::Events(gone));
                }
            }
            MixerCommand::UpdateClipPosition { track_id, clip_index, start_tick, length_ticks } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.sounding.edited = true;
                    if let Some(clip) = track.clips.get_mut(clip_index) {
                        clip.start_tick = start_tick;
                        clip.length_ticks = length_ticks;
                    }
                }
            }
            MixerCommand::RemoveClip { track_id, clip_index } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.sounding.edited = true;
                    if clip_index < track.clips.len() {
                        // Freed off this thread, the recording too.
                        let gone = track.clips.remove(clip_index);
                        retire_to(self.retire.as_ref(), Retired::Clip(gone));
                    }
                }
            }
            MixerCommand::SetClipAudio { track_id, clip_index, audio } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(clip) = track.clips.get_mut(clip_index) {
                        if let Some(old) = std::mem::replace(&mut clip.audio, audio) {
                            retire_to(self.retire.as_ref(), Retired::ClipAudio(old));
                        }
                    }
                }
            }
            MixerCommand::SetClipRun { track_id, clip_index, run } => {
                if let Some(clip) = self.tracks.iter_mut().find(|t| t.id == track_id).and_then(|t| t.clips.get_mut(clip_index)) {
                    clip.run = run;
                }
            }
            MixerCommand::DiscardRecording => {
                self.discard_recording = true;
            }
            MixerCommand::SetPattern { track_id, slot, block } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    // The first one wakes the player built with the track.
                    // A track with none to wake plays no notes — an audio
                    // track or a group — so there is nothing to sequence.
                    if track.pattern.is_none() {
                        track.pattern = track.pattern_room.take();
                    }
                    if let Some(player) = track.pattern.as_mut() {
                        player.apply(slot, block);
                    }
                }
            }

            // ── Inserts ──
            MixerCommand::InstallFx { target, slot, effect } => match self.chain_mut(target) {
                // A full chain hands the effect back, and it is sent back.
                // The UI is expected to have refused already — this is the
                // audio thread declining to grow a `Vec` for a seventh
                // effect it was told it would never be sent.
                Some(chain) => match chain.insert(slot, effect) {
                    Some(refused) => self.retire(Retired::Effect(refused)),
                    None => self.follow_chain(target, ChainEdit::Insert(slot)),
                },
                None => self.retire(Retired::Effect(effect)),
            },
            MixerCommand::RemoveFx { target, slot } => {
                // A pad key's spare buffers go home with the slot, freed
                // off the audio thread like the effect itself.
                if let Some(spare) = self.chain_mut(target).and_then(|chain| chain.key_mut(slot)?.spare.take()) {
                    self.retire(Retired::PadTaps(spare));
                }
                if let Some(effect) = self.chain_mut(target).and_then(|chain| chain.remove(slot)) {
                    self.retire(Retired::Effect(effect));
                    self.follow_chain(target, ChainEdit::Remove(slot));
                }
            }
            MixerCommand::InstallMidiFx { track_id, slot, fx } => {
                match self.tracks.iter_mut().find(|t| t.id == track_id) {
                    // The rack was made with room for every slot, so this
                    // insert never grows it.
                    Some(track) if track.midi_fx.len() < crate::midi_fx::MAX_MIDI_FX_SLOTS => {
                        let slot = slot.min(track.midi_fx.len());
                        track.midi_fx.insert(slot, crate::midi_fx::MidiFxSlot { fx, bypassed: false });
                    }
                    // A full rack sends the newcomer home — the UI is
                    // expected to have refused already — as does a track
                    // removed while it was on its way.
                    _ => self.retire(Retired::MidiFx(fx)),
                }
            }
            MixerCommand::RemoveMidiFx { track_id, slot } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if slot < track.midi_fx.len() {
                        let mut gone = track.midi_fx.remove(slot);
                        gone.fx.flush(&mut track.midi_fx_owed);
                        // What the devices after it made of its notes goes
                        // too — an arp would cycle them forever.
                        track.flush_midi_fx_from(slot);
                        retire_to(self.retire.as_ref(), Retired::MidiFx(gone.fx));
                    }
                }
            }
            MixerCommand::SetMidiFxParam { track_id, slot, param_index, value } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(s) = track.midi_fx.get_mut(slot) {
                        s.fx.set_parameter(param_index, value);
                    }
                }
            }
            MixerCommand::SetTempoMap(map) => {
                let old = std::mem::replace(&mut self.tempo_map, map);
                self.tempo_map_fresh = true;
                self.retire(Retired::TempoMap(old));
            }
            MixerCommand::SetChordMap(map) => {
                let old = std::mem::replace(&mut self.chord_map, map);
                self.retire(Retired::ChordMap(old));
            }
            MixerCommand::SetPracticeClick { bpm, pattern } => {
                if bpm > 0.0 {
                    self.practice_click = Some((bpm, pattern));
                    self.practice_beat_phase = 0.0;
                    self.metronome.reset();
                } else {
                    self.practice_click = None;
                }
            }
            MixerCommand::SetMidiFxProgression { track_id, slot, chords } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(s) = track.midi_fx.get_mut(slot) {
                        s.fx.set_progression(&chords);
                    }
                }
                // Copied in; the list it came in is freed at home.
                if chords.capacity() > 0 {
                    self.retire(Retired::Chords(chords));
                }
            }
            // Each sampler delivery is copied into slots the sampler already
            // owns, and what it came in goes home to be freed — whether or
            // not there was a sampler to take it.
            MixerCommand::SetSamplerPad { track_id, pad, config, layers } => {
                if let Some(instrument) = self.instrument_mut(track_id) {
                    instrument.set_sampler_pad(pad, &config, &layers);
                }
                if layers.capacity() > 0 {
                    self.retire(Retired::Layers(layers));
                }
            }
            MixerCommand::SetSamplerRange { track_id, pads } => {
                if let Some(instrument) = self.instrument_mut(track_id) {
                    // Bounded by the bed, whatever the sender claims — see
                    // [`MAX_RANGE_PADS`]. Both halves of each pad go
                    // together: a range that shipped the layers and not the
                    // phrases would leave a performance playing on a key the
                    // player has just emptied.
                    for (pad, config, layers, phrases) in pads.iter().take(MAX_RANGE_PADS) {
                        instrument.set_sampler_pad(*pad, config, layers);
                        instrument.set_sampler_phrases(*pad, phrases);
                    }
                }
                if pads.capacity() > 0 {
                    self.retire(Retired::Range(pads));
                }
            }
            MixerCommand::SetSamplerPreview { track_id, preview } => {
                if let Some(instrument) = self.instrument_mut(track_id) {
                    instrument.set_sampler_preview(preview.as_ref());
                }
                if let Some(preview) = preview {
                    self.retire(Retired::Preview(preview));
                }
            }
            MixerCommand::InstallSamplerChild { track_id, child } => {
                let child = child.map(|c| c as Box<dyn Plugin>);
                // Handed back by the sampler when it replaces one, by
                // anything that is not a sampler, or straight back when
                // there is no instrument to give it to.
                let back = match self.instrument_mut(track_id) {
                    Some(instrument) => instrument.set_sampler_child(child),
                    None => child,
                };
                if let Some(back) = back {
                    self.retire(Retired::Instrument(back));
                }
            }
            MixerCommand::SetWavetable { track_id, osc, table } => {
                // Handed back by the instrument (the table it was fading
                // out), by anything with no such oscillator, or straight
                // back when there is no instrument to give it to.
                let back = match self.instrument_mut(track_id) {
                    Some(instrument) => instrument.set_wavetable(osc, table),
                    None => Some(table),
                };
                if let Some(back) = back {
                    self.retire(Retired::Wavetable(back));
                }
            }
            MixerCommand::SetModTap { track_id, tap } => {
                // Handed back as a table is: the one it replaces, or this
                // one by anything without a matrix or no instrument at all.
                let back = match self.instrument_mut(track_id) {
                    Some(instrument) => instrument.set_mod_tap(tap),
                    None => Some(tap),
                };
                if let Some(back) = back {
                    self.retire(Retired::ModTap(back));
                }
            }
            MixerCommand::SetLfoCurves { track_id, curves } => {
                // Handed back as a tap is.
                let back = match self.instrument_mut(track_id) {
                    Some(instrument) => instrument.set_lfo_curves(curves),
                    None => Some(curves),
                };
                if let Some(back) = back {
                    self.retire(Retired::Curves(back));
                }
            }
            MixerCommand::SetSamplerChildParam { track_id, param_index, value } => {
                if let Some(instrument) = self.instrument_mut(track_id) {
                    instrument.set_sampler_child_param(param_index, value);
                }
            }
            MixerCommand::SetPartEffectParam { track_id, part, slot, param, value } => {
                if let Some(instrument) = self.instrument_mut(track_id) {
                    instrument.set_part_effect_param(part, slot, param, value);
                }
            }
            MixerCommand::SetPartEffectBypass { track_id, part, slot, bypass } => {
                if let Some(instrument) = self.instrument_mut(track_id) {
                    instrument.set_part_effect_bypass(part, slot, bypass);
                }
            }
            MixerCommand::SetSamplerPhrases { track_id, pad, phrases } => {
                if let Some(instrument) = self.instrument_mut(track_id) {
                    instrument.set_sampler_phrases(pad, &phrases);
                }
                if phrases.capacity() > 0 {
                    self.retire(Retired::Phrases(phrases));
                }
            }
            MixerCommand::SetMidiFxBypass { track_id, slot, bypassed } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(s) = track.midi_fx.get_mut(slot) {
                        let flush = bypassed && !s.bypassed;
                        s.bypassed = bypassed;
                        // The slot's own notes, and what the devices after
                        // it made of them.
                        if flush {
                            track.flush_midi_fx_from(slot);
                        }
                    }
                }
            }
            MixerCommand::CueMidiFx { track_id, slot, cue } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(s) = track.midi_fx.get_mut(slot).filter(|s| !s.bypassed) {
                        s.fx.cue(cue);
                    }
                }
            }
            MixerCommand::MoveFx { target, from, to } => {
                if self.chain_mut(target).is_some_and(|chain| chain.move_slot(from, to)) {
                    self.follow_chain(target, ChainEdit::Move { from, to });
                }
            }
            MixerCommand::SetFxParam { target, slot, param, value } => {
                if let Some(chain) = self.chain_mut(target) {
                    chain.set_parameter(slot, param, value);
                }
                if let FxTarget::Track(id) = target {
                    if let Some(track) = self.tracks.iter_mut().find(|t| t.id == id) {
                        track.rebase_lfos(Target::Effect { slot, param }, value);
                        track.touch_envelope(Target::Effect { slot, param }, Some(value));
                    }
                }
            }
            MixerCommand::SetFxBypass { target, slot, bypass } => {
                if let Some(chain) = self.chain_mut(target) {
                    chain.set_bypass(slot, bypass);
                }
            }

            // ── Sends, pan, key ──
            MixerCommand::SetSendLevel { track_id, send, gain } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.set_send(send, gain);
                }
            }
            MixerCommand::RemoveReturn { slot } => self.remove_return(slot),
            MixerCommand::SetReturn { slot, pan, pre_fader } => {
                let bus = &mut self.returns[slot.index()];
                bus.pan = if pan.is_nan() { 0.0 } else { pan.clamp(-1.0, 1.0) };
                bus.pre_fader = pre_fader;
            }
            MixerCommand::SetSends { track_id, gains } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    for (slot, gain) in ReturnSlot::all().zip(gains) {
                        track.set_send(slot, gain);
                    }
                }
            }
            MixerCommand::InstallChannel { target, effect } => {
                let old = match self.channel_mut(target) {
                    Some(channel) => channel.replace(effect),
                    // The master, or a track removed while this was on its
                    // way: it goes straight home.
                    None => Some(effect),
                };
                if let Some(old) = old {
                    self.retire(Retired::Effect(old));
                }
            }
            MixerCommand::SetChannelParam { target, param, value } => {
                if let Some(effect) = self.channel_mut(target).and_then(Option::as_mut) {
                    effect.set_parameter(param, value);
                }
            }
            MixerCommand::SetPan { track_id, pan } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.pan = if pan.is_nan() { 0.0 } else { pan.clamp(-1.0, 1.0) };
                    track.rebase_lfos(Target::Pan, track.pan);
                }
            }
            MixerCommand::SetLfo { track_id, slot, spec } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.set_lfo(slot, spec);
                }
            }
            MixerCommand::SetEnvelopes { track_id, envelopes } => {
                let old = match self.tracks.iter_mut().find(|t| t.id == track_id) {
                    Some(track) => track.set_envelopes(envelopes),
                    // A track removed while this was on its way.
                    None => envelopes,
                };
                if let Some(old) = old {
                    self.retire(Retired::Envelopes(old));
                }
            }
            // Setting one clears the other by construction — see the field.
            // A track the mixer has never heard of is refused rather than
            // stored, so the flag cannot outlive the track it names.
            MixerCommand::SetRecordTap { track_id, tap } => {
                let gone = match self.tracks.iter_mut().find(|t| t.id == track_id) {
                    Some(track) => track.tap.replace(tap),
                    None => Some(tap),
                };
                if let Some(gone) = gone {
                    self.retire(Retired::Tap(gone));
                }
            }
            MixerCommand::SetCompensation(mut plan) => {
                // A plan still growing lines is overtaken: the strips keep
                // what they have, and the new plan decides from there.
                if let Some(overtaken) = self.growing.take() {
                    self.retire(Retired::Compensation(overtaken.into_plan()));
                }
                if compensation::apply(self, &mut plan) {
                    self.growing = Some(growth::Growth::new(plan));
                } else {
                    self.retire(Retired::Compensation(plan));
                }
            }
            MixerCommand::SetFxParamRetimed { target, slot, param, value, plan } => {
                self.apply_one(MixerCommand::SetFxParam { target, slot, param, value });
                match plan {
                    compensation::Replan::Lines(plan) => self.apply_one(MixerCommand::SetCompensation(plan)),
                    compensation::Replan::Delays(delays) => {
                        compensation::retime(self, &delays);
                        self.retire(Retired::Retime(delays));
                    }
                }
            }
            MixerCommand::SetTestTone { on } => {
                self.test_tone = on.then(test_tone::TestTone::default);
            }
            MixerCommand::SetMidiRoute { track_id, route } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    let old = std::mem::replace(&mut track.midi_route, route);
                    // A move to another port or channel leaves nothing
                    // sounding where it was; a latency turned changes no
                    // note.
                    if old.map(|r| (r.port, r.channel)) != route.map(|r| (r.port, r.channel)) {
                        midi_out::cut(self.midi_out.as_mut(), old);
                        track.midi_heard = false;
                        // Another synth: its volume and pan are its own
                        // until the strip moves.
                        track.midi_mix = None;
                    }
                }
            }
            MixerCommand::SetClockOut { on, always } => {
                self.midi_clock.on = on;
                self.midi_clock.always = always;
            }
            // On again — another port, or the same one picked afresh — reads
            // the next clock from scratch.
            MixerCommand::FollowClock(on) => {
                if on || self.follow.on() {
                    self.follow.set_on(on);
                    // Back on its own clock, the song takes its own tempo
                    // again, as when a map arrives.
                    if !on {
                        self.tempo_map_fresh = true;
                    }
                }
            }
            MixerCommand::FollowDelay(delay_us) => self.follow.set_delay(delay_us),
            // Sent once, before any MIDI goes out: a second would free the
            // first ring here, on the audio thread.
            MixerCommand::SetMidiOut(out) => self.midi_out = Some(out),
            MixerCommand::MidiPanic => midi_out::panic(self.midi_out.as_mut()),
            MixerCommand::SetSetTap(tap) => {
                if let Some(gone) = self.set_tap.replace(tap) {
                    self.retire(Retired::Tap(gone));
                }
            }
            MixerCommand::SetScopeTap(tap) => {
                if let Some(gone) = std::mem::replace(&mut self.scope_tap, tap) {
                    self.retire(Retired::Tap(gone));
                }
            }
            MixerCommand::SetFxTap { at, tap } => self.set_fx_tap(at, tap),
            MixerCommand::SetMonoCheck(on) => self.mono_check = on,
            MixerCommand::RecordSet(on) => {
                if let Some(tap) = self.set_tap.as_mut().filter(|_| on != self.recording_set) {
                    let frame = tap.frame();
                    tap.mark(if on {
                        crate::record_tap::TakeMark::Start { frame, tick: 0, channels: 2, computer: false }
                    } else {
                        crate::record_tap::TakeMark::Stop { frame }
                    });
                    self.recording_set = on;
                }
            }
            MixerCommand::Playground(command) => self.playground.apply(command),
            MixerCommand::LoopFx(command) => self.playground.apply_fx(command),
            MixerCommand::SetKeyListen { listen } => {
                self.key_listen =
                    listen.filter(|l| self.tracks.iter().any(|t| t.id == l.track && !is_bus(t.kind)));
            }
            MixerCommand::SetKeySource { track_id, slot, source } => {
                if let Some(key) = self.slot_key(track_id, slot) {
                    // A slot keyed to its own track is keyed to nothing: the
                    // tap it would read is its own pre-insert signal, which
                    // is the internal key by another name.
                    key.source = source.filter(|id| *id != track_id);
                    // The whole track, until a pad is named after it — and a
                    // spare the old pad key brought is no longer wanted.
                    key.pad = None;
                    if let Some(spare) = key.spare.take() {
                        retire_to(self.retire.as_ref(), Retired::PadTaps(spare));
                    }
                }
            }
            MixerCommand::SetKeyPad { track_id, slot, pad, taps } => {
                let gone = match self.slot_key(track_id, slot) {
                    Some(key) => {
                        key.pad = pad;
                        match taps {
                            Some(taps) => key.spare.replace(taps),
                            None => None,
                        }
                    }
                    None => taps,
                };
                if let Some(gone) = gone {
                    self.retire(Retired::PadTaps(gone));
                }
            }
            MixerCommand::SetFrozen { track_id, region, ring_from } => {
                // Swapped, and the region it replaces sent home, events and
                // audio with it. The playhead starts afresh, so the change
                // fades in.
                let gone = match self.tracks.iter_mut().find(|t| t.id == track_id) {
                    Some(track) => {
                        track.frozen_ring_from = ring_from;
                        track.playhead.reset();
                        std::mem::replace(&mut track.frozen, region)
                    }
                    None => region,
                };
                if let Some(gone) = gone {
                    self.retire(Retired::Clip(gone));
                }
            }
            MixerCommand::SetGroup { track_id, group } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.group = group.filter(|id| *id != track_id);
                }
                self.resolve_groups();
            }
        }
    }
}
