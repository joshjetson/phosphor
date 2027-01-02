//! What each command costs, and how much of the queue one callback drains.
//! What each command does is `commands`.

use super::*;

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
        // A run's two indices and two ticks stored on a clip.
        | MixerCommand::SetClipRun { .. }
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
        // A route is three fields and at most one push onto a ring; the
        // clock is two flags; the ring arrives built.
        | MixerCommand::SetMidiRoute { .. }
        | MixerCommand::SetClockOut { .. }
        // Following a clock is a handful of fields set or cleared.
        | MixerCommand::FollowClock(_)
        | MixerCommand::FollowDelay(_)
        | MixerCommand::SetMidiOut(_)
        | MixerCommand::MidiPanic
        // A tap moves in by value, as a track's does; a start or a stop is
        // a flag and a mark.
        | MixerCommand::SetSetTap(_)
        | MixerCommand::RecordSet(_)
        | MixerCommand::SetScopeTap(_)
        // An effect's tap is the same, with a look for its track.
        | MixerCommand::SetFxTap { .. }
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
        // So is a control on a Dream layer's own effect, and its bypass a
        // flag the slot's crossfade walks towards.
        | MixerCommand::SetPartEffectParam { .. }
        | MixerCommand::SetPartEffectBypass { .. }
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
        // A track's lanes arrive built: a pointer moved in, a cursor array
        // reset, a link of eight LFOs; the list replaced goes home.
        | MixerCommand::SetEnvelopes { .. }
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
