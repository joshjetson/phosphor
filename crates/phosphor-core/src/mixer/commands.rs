//! The mixer's command queue: what each command costs, how much of the
//! queue one callback drains, and what each command does when it is applied.
//!
//! Moved out of the mixer's own file whole; the audio path that calls
//! [`Mixer::drain_commands`] once a block is in `process.rs`.

use super::*;
use crate::modulation::{ChainEdit, Target};

// ── Command budget ──
//
// The audio callback has a hard deadline — 1.45 ms at the default 64 frames,
// 0.73 ms if the device asks for 32 — and applying commands is the one thing
// in it whose size the audio thread does not control. Loading a preset queues
// one command per control, 59 of them on the Odyssey; opening a session
// queues a built track, a started instrument and a full parameter block per
// track, plus two commands per clip. Draining all of that in one callback is
// an unbounded amount of work behind a fixed deadline, which is a dropout.
//
// So each callback spends a fixed budget and stops. Nothing is dropped and
// nothing is reordered: what is left stays queued, in order, and the next
// callback continues from there. A burst that does not fit is spread over
// consecutive callbacks — for a session load that is a few milliseconds with
// the transport stopped, and for a preset it is at worst one buffer rendered
// with part of the old panel, which is 1.45 ms.

/// The cost of a command that goes to the allocator. See [`command_cost`].
pub(super) const HEAVY_COMMAND: u32 = 16;

/// How many sampler pads one [`HEAVY_COMMAND`]'s worth of budget buys.
///
/// Measured, release, on a full bed: delivering one pad — a config copy,
/// eight `Arc`s re-pointed, four phrase slots filled — is **0.10 µs**, and
/// `SetInstrument` started where it lands, which is what `HEAVY_COMMAND` is
/// priced against, is **7.5 µs**. So thirty-two pads (3.2 µs, or about
/// 6 µs once the two `Vec`s per pad are freed) sit comfortably inside one
/// heavy command's bill, with margin for the allocator having a bad day. A
/// whole bed is three of these: 48 of the 64 units, so the worst range a
/// player can produce still lands inside a single callback.
pub(super) const PADS_PER_HEAVY: usize = 32;

/// The most pads one [`MixerCommand::SetSamplerRange`] will apply.
///
/// A range can never honestly name more keys than the bed has, and the work
/// one command can ask of the audio thread has to be bounded by something
/// that thread can check for itself.
pub(super) const MAX_RANGE_PADS: usize = phosphor_plugin::sample::NUM_PADS;

/// What one command costs, in the units [`COMMAND_BUDGET`] is denominated in.
///
/// Two tiers, and the line between them is the allocator:
///
/// * **1** — writes into memory that already exists. Setting a parameter is a
///   clamp and a store; moving a clip writes two integers.
/// * **[`HEAVY_COMMAND`]** — allocates, frees, or does work that grows with
///   what it touches. The tools' and the tests' roads — `AddTrack`,
///   `SetInstrument`, `AddFx`, `AddMidiFx`, `SetSamplerChild` — build or
///   start where they are applied: a whole track, a voice array and, on
///   the Juno, a chorus delay line, an effect's delay lines. `RemoveTrack`
///   and `UpdateClip` walk and hand back what they replace.
///
/// The live engine and every render send those five built instead, made
/// by [`TrackShape::built`] at the engine's rate and largest block:
/// `InstallTrack`, `InstallInstrument`, `InstallFx`, `InstallMidiFx`,
/// `InstallSamplerChild`.
/// Installing one is a move into room made in advance, and whatever it
/// replaces goes home down the retire channel: they cost **1**. A track
/// is the better part of a megabyte, and an allocation that size is a
/// system call the callback must never make.
///
/// Measured in release on a 64-frame callback, on the tools' road: four
/// instrument loads take 30 µs against 1.4 µs for four `AddTrack` and
/// 6.8 µs for sixty-four parameter changes, and the callback's own
/// rendering with one instrument on it is 15 µs. So a flat count would be
/// wrong in both directions: sixty-four parameter changes belong in one
/// callback, and sixty-four instrument loads would be half a millisecond
/// of it.
pub(super) fn command_cost(cmd: &MixerCommand) -> u32 {
    match cmd {
        // The one command whose bill depends on what is inside it: a range
        // is between one pad and a whole bed, and charging a bed the same as
        // a pad would let one keypress do eighty-eight pads' work under a
        // one-pad budget. Charged in whole heavy units so the currency stays
        // the same one everything else is denominated in.
        MixerCommand::SetSamplerRange { pads, .. } => {
            HEAVY_COMMAND * (pads.len().min(MAX_RANGE_PADS).div_ceil(PADS_PER_HEAVY).max(1)) as u32
        }
        MixerCommand::SetParameter { .. }
        | MixerCommand::UpdateClipPosition { .. }
        // A recording handed to a clip is an `Arc` moved in, and the one it
        // replaces goes home down the retire channel.
        | MixerCommand::SetClipAudio { .. }
        // A block copied into a player that already exists — the first one
        // wakes the player built with the track. 2.4 kB of copy, a fraction
        // of a microsecond.
        | MixerCommand::SetPattern { .. }
        // A tap moves in by value, and one it replaces goes home.
        | MixerCommand::SetRecordTap { .. }
        // The insert layer's cheap half: a parameter is a store inside an
        // effect, a bypass is a bool, and a send level, a pan position and a
        // key source are one field each on a track that already exists.
        | MixerCommand::SetFxParam { .. }
        | MixerCommand::SetFxBypass { .. }
        | MixerCommand::SetSendLevel { .. }
        // Eight such fields, on one track found once; a return's two.
        | MixerCommand::SetSends { .. }
        | MixerCommand::SetReturn { .. }
        // A store inside the strip's channel processing; an EQ's filters
        // are designed later, a control block at a time, as its smoother
        // moves.
        | MixerCommand::SetChannelParam { .. }
        | MixerCommand::SetPan { .. }
        | MixerCommand::SetKeySource { .. }
        // A pad key arrives with its buffers built: a field and a pointer,
        // and the spare it replaces goes home.
        | MixerCommand::SetKeyPad { .. }
        | MixerCommand::SetKeyListen { .. }
        // A membership is one field; finding every group's position after
        // it is a walk of the list per track — n² comparisons, a few
        // thousand for the few dozen tracks a song has, a few microseconds.
        | MixerCommand::SetGroup { .. }
        // A frozen track's audio arrives built; this stores one pointer.
        | MixerCommand::SetFrozen { .. }
        | MixerCommand::SetTestTone { .. }
        // A tap moves in by value, as a track's does; a start or a stop is
        // a flag and a mark.
        | MixerCommand::SetSetTap(_)
        | MixerCommand::RecordSet(_)
        | MixerCommand::SetScopeTap(_)
        | MixerCommand::SetMonoCheck(_)
        // A MIDI-FX parameter is a store; a bypass flips a bool and pushes
        // a handful of note-offs into a buffer that already exists, and a
        // cue does no more.
        | MixerCommand::SetMidiFxParam { .. }
        | MixerCommand::SetMidiFxBypass { .. }
        | MixerCommand::CueMidiFx { .. }
        // A control on the sampler's child is a clamp and a store inside an
        // instrument that is already built — the same bill a track's own
        // parameter pays, under a different name.
        | MixerCommand::SetSamplerChildParam { .. }
        // A table arrives built: a pointer moved in, and the one handed
        // back goes home down the retire channel.
        | MixerCommand::SetWavetable { .. }
        // So do a modulation tap and a set of LFO curves.
        | MixerCommand::SetModTap { .. }
        | MixerCommand::SetLfoCurves { .. }
        | MixerCommand::SetPracticeClick { .. }
        // An LFO is a copy into a slot the track already has, and a store
        // into the control it lets go of.
        | MixerCommand::SetLfo { .. }
        // Clearing a record buffer keeps its capacity: a store and a length
        // reset, nothing for the allocator.
        | MixerCommand::DiscardRecording
        // A launch moves a sound in by value and drops the one it replaces:
        // refcounts onto buffers the screen keeps, never a free.
        | MixerCommand::Playground(_)
        // A circle's chain moves in built, and what it replaces goes back
        // down the retire channel: pointers moved, nothing allocated or
        // freed; a knob is a store, as a track's is.
        | MixerCommand::LoopFx(_)
        // Built and started off this thread; a move into room made in
        // advance, and what each replaces goes home down the retire channel.
        | MixerCommand::InstallTrack(_)
        | MixerCommand::InstallInstrument { .. }
        | MixerCommand::InstallFx { .. }
        | MixerCommand::InstallChannel { .. }
        | MixerCommand::InstallMidiFx { .. }
        | MixerCommand::InstallSamplerChild { .. } => 1,
        // The tools' and the tests' roads: each builds or starts here what
        // the live engine is sent built — a track's buffers, an
        // instrument's voices, an effect's delay lines.
        MixerCommand::AddTrack { .. }
        | MixerCommand::SetInstrument { .. }
        | MixerCommand::AddFx { .. }
        | MixerCommand::AddChannel { .. }
        | MixerCommand::AddMidiFx { .. }
        | MixerCommand::SetSamplerChild { .. }
        | MixerCommand::RemoveTrack { .. }
        | MixerCommand::CreateClip { .. }
        | MixerCommand::UpdateClip { .. }
        | MixerCommand::RemoveClip { .. }
        // `RemoveFx` walks the chain and sends one home; `MoveFx` shifts
        // the slot list.
        | MixerCommand::RemoveFx { .. }
        // A return's effects and handle go home, and every track's send
        // into it closes: a walk of the tracks.
        | MixerCommand::RemoveReturn { .. }
        // Swaps, and a walk of the tracks per track it names; its old lines
        // are freed here only when there is no channel to send them home by.
        | MixerCommand::SetCompensation(..)
        // The same, after one parameter's store.
        | MixerCommand::SetFxParamRetimed { .. }
        // Flushes the device's notes, and those of every device after it.
        | MixerCommand::RemoveMidiFx { .. }
        // The rest free nothing here any more — what each delivery came in,
        // and what each swap replaces, goes home down the retire channel —
        // and stay at the heavy rate for the spreading it buys, which is
        // the price they were measured and tuned at. A progression and a
        // pad are copies into an effect's or a sampler's own slots; an
        // audition is the same copy and starts a voice with it, and the UI
        // sends one per press of a trim key, which is exactly the burst the
        // budget exists to spread. Phrases are the pad road exactly.
        | MixerCommand::SetMidiFxProgression { .. }
        | MixerCommand::SetSamplerPad { .. }
        | MixerCommand::SetSamplerPreview { .. }
        | MixerCommand::SetSamplerPhrases { .. }
        | MixerCommand::MoveFx { .. }
        // A pointer swap, the map it replaces sent home.
        | MixerCommand::SetTempoMap(_)
        // The same pointer swap, for the chord track.
        | MixerCommand::SetChordMap(_) => HEAVY_COMMAND,
    }
}

/// How much command work one callback will do.
///
/// 64 units: a whole parameter block in one callback — the widest panel in the
/// project is the Odyssey's 59 controls — or four allocating commands.
///
/// A panel wider than this is not a fault, only a preset load spread over two
/// callbacks, which shows up as one buffer rendered with part of the old panel
/// and is 1.45 ms long.
///
/// Sized against the shortest callback the application can be given, 32 frames
/// at 44.1 kHz, which is 726 µs: a full budget of the expensive kind measures
/// 30 µs, or four percent of that deadline, and the cheap kind 7 µs.
///
/// The bound this buys is `COMMAND_BUDGET - 1 + HEAVY_COMMAND` units of work
/// per callback, not `COMMAND_BUDGET`: the budget is checked before a command
/// is taken and its cost is known only after. Tightening that would need a
/// `peek` the channel does not offer, and the overshoot is one command.
pub(super) const COMMAND_BUDGET: u32 = 64;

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
                match self.tracks.iter_mut().find(|t| t.id == track_id) {
                    Some(track) => {
                        track.forget_instrument_lfos();
                        if let Some(old) = track.instrument.replace(instrument) {
                            self.retire(Retired::Instrument(old));
                        }
                    }
                    // A track removed while this was on its way.
                    None => self.retire(Retired::Instrument(instrument)),
                }
            }
            MixerCommand::RemoveTrack { track_id } => {
                if let Some(at) = self.tracks.iter().position(|t| t.id == track_id) {
                    let track = self.tracks.remove(at);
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
                    self.retire(Retired::Compensation(overtaken));
                }
                if compensation::apply(self, &mut plan) {
                    self.growing = Some(plan);
                } else {
                    self.retire(Retired::Compensation(plan));
                }
            }
            MixerCommand::SetFxParamRetimed { target, slot, param, value, plan } => {
                self.apply_one(MixerCommand::SetFxParam { target, slot, param, value });
                self.apply_one(MixerCommand::SetCompensation(plan));
            }
            MixerCommand::SetTestTone { on } => {
                self.test_tone = on.then(test_tone::TestTone::default);
            }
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
            MixerCommand::SetMonoCheck(on) => self.mono_check = on,
            MixerCommand::RecordSet(on) => {
                if let Some(tap) = self.set_tap.as_mut().filter(|_| on != self.recording_set) {
                    let frame = tap.frame();
                    tap.mark(if on {
                        crate::record_tap::TakeMark::Start { frame, tick: 0, channels: 2 }
                    } else {
                        crate::record_tap::TakeMark::Stop { frame }
                    });
                    self.recording_set = on;
                }
            }
            MixerCommand::Playground(command) => self.playground.apply(command),
            MixerCommand::LoopFx(command) => self.playground.apply_fx(command),
            MixerCommand::SetKeyListen { track } => {
                self.key_listen =
                    track.filter(|id| self.tracks.iter().any(|t| t.id == *id && !is_bus(t.kind)));
            }
            MixerCommand::SetKeySource { track_id, source } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    // A track keyed to itself is keyed to nothing: the tap it
                    // would read is its own pre-insert signal, which is the
                    // internal key by another name.
                    track.key_source = source.filter(|id| *id != track_id);
                    // The whole track, until a pad is named after it — and a
                    // spare the old pad key brought is no longer wanted.
                    track.key_pad = None;
                    if let Some(spare) = track.spare_taps.take() {
                        retire_to(self.retire.as_ref(), Retired::PadTaps(spare));
                    }
                }
            }
            MixerCommand::SetKeyPad { track_id, pad, taps } => {
                let gone = match self.tracks.iter_mut().find(|t| t.id == track_id) {
                    Some(track) => {
                        track.key_pad = pad;
                        match taps {
                            Some(taps) => track.spare_taps.replace(taps),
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
