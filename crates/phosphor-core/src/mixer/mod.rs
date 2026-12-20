//! Per-track audio mixer with MIDI recording and clip playback.
//!
//! The mixer owns all audio tracks and processes the track graph:
//! routing MIDI to the active track, recording armed tracks,
//! playing back clips, applying mute/solo/volume, and mixing to master.

use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use phosphor_midi::message::MidiMessage;
use phosphor_plugin::{MidiEvent, Plugin};

use crate::clip::{ClipEvent, ClipSnapshot, MidiClip, RecordBuffer};
use crate::engine::VuLevels;
use crate::fx::{
    pan_gains, Effect, FxChain, FxContext, FxScratch, FxTarget, GrBallistics, GrMeter, SendSlot,
};
use crate::metronome::Metronome;
use crate::parallel::{EachMut, Workers};
use crate::pattern::{EventSink, PatternBlock, PatternEvent, PatternPlayer, PlaybackWindow};
use crate::project::{TrackHandle, TrackKind};
use crate::tempo_map::TempoMap;
use crate::transport::Transport;

// ── Commands ──

// Clippy would have `SetPattern` box its block, and boxing it is exactly the
// thing this design exists to avoid: a `Box` arriving on the audio thread is a
// `free` on the audio thread when the command is dropped. The command queue is
// short and the memory is nothing; the deadline is not.
#[allow(clippy::large_enum_variant)]
pub enum MixerCommand {
    AddTrack {
        kind: TrackKind,
        handle: Arc<TrackHandle>,
    },
    SetInstrument {
        track_id: usize,
        instrument: Box<dyn Plugin + Send>,
    },
    RemoveTrack {
        track_id: usize,
    },
    SetParameter {
        track_id: usize,
        param_index: usize,
        value: f32,
    },
    /// Create a new empty clip on a track.
    CreateClip {
        track_id: usize,
        start_tick: i64,
        length_ticks: i64,
    },
    /// Replace a clip's events with edited data from the UI.
    UpdateClip {
        track_id: usize,
        clip_index: usize,
        events: Vec<ClipEvent>,
    },
    /// Update a clip's timeline position and length on the audio thread.
    UpdateClipPosition {
        track_id: usize,
        clip_index: usize,
        start_tick: i64,
        length_ticks: i64,
    },
    /// Remove a clip from a track on the audio thread.
    RemoveClip {
        track_id: usize,
        clip_index: usize,
    },
    /// Give a clip the recording it plays, or take it away. Audio tracks
    /// only read it; see [`audio_clips`].
    ///
    /// The `Arc` inside is a refcount handle under the ownership contract
    /// of [`phosphor_plugin::sample`], so replacing one here is a pointer
    /// move and a decrement — nothing for the allocator.
    SetClipAudio {
        track_id: usize,
        clip_index: usize,
        audio: Option<crate::clip::ClipAudio>,
    },
    /// Throw away whatever the recorder is holding, but keep recording.
    ///
    /// This is undo's reach into the pass that has not committed yet: the
    /// player is still recording, dislikes what they just played, and wants
    /// it gone *without* the transport stopping. The buffer empties and
    /// restarts — at the loop start when looping, at the playhead when not —
    /// so the next thing played lands exactly as if the pass had just begun.
    /// Committed takes are not touched; those live in clips and are undone
    /// from the UI side.
    DiscardRecording,
    /// Give one of a sequencer track's eight pattern slots new contents, and
    /// with it the UI's current word on the track-level settings that ride on
    /// a block — see [`PatternBlock`].
    ///
    /// The block travels by value. It is [`Copy`] and about two and a half
    /// kilobytes, so receiving one is a memcpy into memory that already
    /// exists: no `Vec` to free, no `Box` to drop, nothing for the audio
    /// thread to hand back to the allocator. The first pattern a track is
    /// given allocates its player, exactly as `SetInstrument` allocates a
    /// voice array; every one after it does not.
    SetPattern {
        track_id: usize,
        slot: u8,
        block: PatternBlock,
    },

    // ── Inserts ──
    //
    // Every one of these addresses a chain by [`FxTarget`] rather than by
    // track id, because three of the four chains are not on tracks: the two
    // send buses and the master are strips of their own, and a `usize` that
    // sometimes means a track and sometimes means the master is an addressing
    // bug waiting for its first bus effect.
    /// Put an effect into a slot, sliding the ones after it along.
    ///
    /// The box travels like `SetInstrument`'s does, and for the same reason:
    /// the effect has to be built somewhere, the UI thread is the only place
    /// that can allocate, and the audio thread's cost is a pointer move plus
    /// the `init` this command charges [`commands::HEAVY_COMMAND`] for. A chain that is
    /// already full drops the effect rather than growing — the cap is
    /// enforced where the memory is.
    AddFx {
        target: FxTarget,
        slot: usize,
        effect: Box<dyn Effect>,
    },
    /// Put a MIDI effect in a track's pre-instrument slot. Tracks only —
    /// buses and the master have no MIDI, so the address is a track id
    /// rather than an [`FxTarget`] with two impossible variants.
    AddMidiFx {
        track_id: usize,
        slot: usize,
        fx: Box<dyn crate::midi_fx::MidiEffect>,
    },
    /// Take a MIDI effect out. The slot flushes its note-offs first, so a
    /// generated chord does not hang under the instrument.
    RemoveMidiFx {
        track_id: usize,
        slot: usize,
    },
    SetMidiFxParam {
        track_id: usize,
        slot: usize,
        param_index: usize,
        value: f32,
    },
    SetMidiFxBypass {
        track_id: usize,
        slot: usize,
        bypassed: bool,
    },
    /// The practice room's click: a free metronome at `bpm`, transport
    /// ignored. `bpm` 0.0 turns it off. `pattern` 0 = every beat with a
    /// downbeat accent, 1 = beats 2 and 4 only.
    SetPracticeClick { bpm: f64, pattern: u8 },
    /// The song's tempo and signature map, whole and already worked out.
    ///
    /// Built on the UI thread — every table in it allocated there — and
    /// handed over behind an `Arc`, so taking it is a pointer swap. The map
    /// it replaces is let go here: the UI keeps its own reference to the map
    /// it is showing, so that is usually a count going down, and at worst
    /// the free `RemoveFx` already pays, which is what this is charged.
    SetTempoMap(Arc<TempoMap>),
    /// The song's chord track, whole and already worked out — the same
    /// road as [`MixerCommand::SetTempoMap`], for the same reasons: built
    /// on the UI thread, taken here as a pointer swap, the old one let go
    /// while the UI still holds it.
    SetChordMap(Arc<crate::chord_map::ChordMap>),
    /// Hand a MIDI effect a user progression. The Vec travels in and is
    /// copied into the effect's own storage; dropping it here frees it,
    /// the same road `UpdateClip` events already take.
    SetMidiFxProgression {
        track_id: usize,
        slot: usize,
        chords: Vec<crate::midi_fx::UserChord>,
    },
    /// Hand the sampler one pad, whole: config plus layers.
    ///
    /// The `Arc`s inside the layers are refcount handles — the UI side
    /// keeps a reference to every buffer it has ever sent, so the clones
    /// and drops here never touch the allocator's free path. The `Vec`
    /// itself is copied into slots the engine already owns and freed on
    /// this thread, the road `UpdateClip` events already take.
    SetSamplerPad {
        track_id: usize,
        pad: u8,
        config: phosphor_plugin::sample::PadConfig,
        layers: Vec<phosphor_plugin::sample::PadLayer>,
    },
    /// Hand the sampler a stretch of pads at once — each one's config, its
    /// layers and its phrases together.
    ///
    /// One command instead of two per key, because in keys mode a *single*
    /// keypress can change every key on the bed: one nudge of a trim marker
    /// under a bed-wide zone used to queue 88 `SetSamplerPad` and 88
    /// `SetSamplerPhrases`, 176 allocating commands against a drain of four
    /// per callback. Held at a terminal's auto-repeat that is a queue that
    /// grows faster than it empties, and the player hears a trim they set
    /// seconds ago.
    ///
    /// Measured, release, on a full bed (88 pads × 8 layers × 4 phrases):
    /// applying the whole range is **8.6 µs**, or 18 µs counting the `Vec`s
    /// being built and freed. One callback's own rendering with 32 voices on
    /// it is 48 µs, and the shortest deadline the budget is sized against is
    /// 726 µs. So the range is charged by its length — see [`commands::command_cost`] —
    /// rather than being made the one heavy item a callback may take, which
    /// would have spread a single keypress over three callbacks for no
    /// measurable gain.
    ///
    /// Entries past [`phosphor_plugin::sample::NUM_PADS`] are ignored: a
    /// range can never honestly name more keys than the bed has, and the
    /// work one command can ask for has to be bounded by something the audio
    /// thread can see.
    ///
    /// The `Arc`s travel exactly as `SetSamplerPad`'s do.
    SetSamplerRange {
        track_id: usize,
        pads: Vec<(
            u8,
            phosphor_plugin::sample::PadConfig,
            Vec<phosphor_plugin::sample::PadLayer>,
            Vec<phosphor_plugin::sample::PadPhrase>,
        )>,
    },
    /// Audition one sampler layer, or `None` to stop auditioning.
    ///
    /// The layer travels whole for the reason
    /// [`PreviewLayer`](phosphor_plugin::sample::PreviewLayer) gives: an
    /// index into the pad table would name the wrong sound the moment a file
    /// above it went missing. The `Arc` is a refcount handle like every other
    /// one on this road.
    SetSamplerPreview {
        track_id: usize,
        preview: Option<phosphor_plugin::sample::PreviewLayer>,
    },
    /// Give the sampler the one child instrument its phrase layers play
    /// through, or `None` to take it away.
    ///
    /// The box travels exactly as `SetInstrument`'s does, and the note there
    /// applies whole: the UI thread builds it because it is the only thread
    /// allowed to allocate, the audio thread calls `init` on it, and the
    /// child it replaces is freed here. That free is what this command is
    /// charged [`commands::HEAVY_COMMAND`] for.
    SetSamplerChild {
        track_id: usize,
        child: Option<Box<dyn Plugin + Send>>,
    },
    /// One control on the sampler's child instrument.
    ///
    /// A child arrives at its own defaults, and a phrase has to sound like
    /// the thing it was played on, so the panel follows it across one of
    /// these per control — `SetInstrument` and its parameter block, in
    /// miniature. There is no panel for the child on the screen yet; this
    /// is what the landing of a phrase sends.
    SetSamplerChildParam {
        track_id: usize,
        param_index: usize,
        value: f32,
    },
    /// Hand the sampler one pad's phrase layers, whole.
    ///
    /// The `Arc` inside each phrase is a refcount handle on the road
    /// `SetSamplerPad`'s buffers already take: the UI keeps a reference to
    /// every event list it has sent, so the clones and drops on the far side
    /// never reach the allocator's free path. The `Vec` itself is copied into
    /// slots the engine already owns and freed on this thread.
    SetSamplerPhrases {
        track_id: usize,
        pad: u8,
        phrases: Vec<phosphor_plugin::sample::PadPhrase>,
    },
    /// Take the effect out of a slot. Frees on the audio thread, as
    /// `RemoveTrack` and `UpdateClip` already do.
    RemoveFx {
        target: FxTarget,
        slot: usize,
    },
    /// Reorder one slot. Chain order is the chain's meaning, so this is an
    /// explicit move rather than anything that could be mistaken for a sort.
    MoveFx {
        target: FxTarget,
        from: usize,
        to: usize,
    },
    /// One control on one effect, in the control's own unit.
    SetFxParam {
        target: FxTarget,
        slot: usize,
        param: usize,
        value: f32,
    },
    /// Throw a slot's bypass switch. The audio thread crossfades it.
    SetFxBypass {
        target: FxTarget,
        slot: usize,
        bypass: bool,
    },

    // ── Sends and pan ──
    /// How much of this track goes to a send bus, as a linear gain. Zero is
    /// off, which is where every send starts.
    SetSendLevel {
        track_id: usize,
        send: SendSlot,
        gain: f32,
    },
    /// Where this track sits in the image, −1 hard left to +1 hard right.
    SetPan {
        track_id: usize,
        pan: f32,
    },
    /// Which track's signal this track's chain keys off, by track identity —
    /// not by position, which changes whenever a track is added or removed.
    /// `None` is the internal key.
    SetKeySource {
        track_id: usize,
        source: Option<usize>,
    },
    /// Put one track's output on the monitor path in place of its own signal
    /// — what a compressor's sidechain is keyed off, heard on its own.
    ///
    /// Transient by construction. One track at a time, because it is an
    /// `Option` and not a flag per track; never written to a session; and
    /// cleared by the audio thread itself the moment the transport stops, so
    /// a front end that forgets cannot leave a mix with a hole in it.
    SetKeyListen {
        track: Option<usize>,
    },
    /// Put a track in a group — by the group's identity, like a key source
    /// — or take it out with `None`. It then plays into the group rather
    /// than the master; its sends still go straight to the buses.
    SetGroup {
        track_id: usize,
        group: Option<usize>,
    },
    /// Play this region in place of the track's instrument and inserts —
    /// its own sound, frozen, one audio clip from the top of the song — or
    /// `None` to play them live again. The front end keeps its own
    /// reference to the audio, so the one this side lets go of is never
    /// the last.
    ///
    /// `ring_from` is where the track's music ends: a stop at or after it
    /// lets the region play on to its end, the ring the instrument and
    /// inserts would make live; a stop before it fades, as a recording's
    /// does. `i64::MAX` never rings (a track whose patterns run on).
    SetFrozen {
        track_id: usize,
        region: Option<crate::clip::MidiClip>,
        ring_from: i64,
    },
    /// The audio setup card's test tone, on or off.
    SetTestTone {
        on: bool,
    },
    /// Give the master the ring a recorded set leaves by — see
    /// [`crate::record_tap`]. Sent once, before the first set is recorded;
    /// it stays for the mixer's life, so starting and stopping a recording
    /// never moves a ring in or out of the audio thread.
    SetSetTap(crate::record_tap::RecordTap),
    /// Start (marking where) or stop recording the set: every frame the
    /// device is given, after the limiter — what the room hears.
    RecordSet(bool),
    /// Give an audio track the ring its recordings leave by — see
    /// [`crate::record_tap`]. Sent once, when the track is made. The tap
    /// travels by value, a few handles onto rings the screen also keeps,
    /// so moving it in — or dropping one it replaces, or the track's with
    /// it — is refcounts and nothing for the allocator.
    SetRecordTap {
        track_id: usize,
        tap: crate::record_tap::RecordTap,
    },
    /// Plugin delay compensation: the delay lines that hold every path back
    /// to the latest, made off the audio thread. The mixer swaps them in and
    /// retires the plan with the lines it replaced. See [`compensation`].
    SetCompensation(Box<Compensation>),
    /// Put an LFO in one of a track's eight LFO slots, or take it away with
    /// `None`. The spec travels by value — a few dozen bytes into a slot
    /// the track already has. See [`lfo`].
    SetLfo {
        track_id: usize,
        slot: usize,
        spec: Option<crate::modulation::LfoSpec>,
    },
    /// The playground's decks, crossfader and cue — see [`playground`].
    /// A sound travels by value, an `Arc` onto a buffer the screen keeps.
    Playground(playground::PlaygroundCommand),
}


/// How many tracks a mixer has room for before its track list has to grow.
///
/// Growing it is a reallocation on the audio thread, so the list is built with
/// room for more tracks than a session is going to hold. It is not a limit:
/// `AddTrack` past this still works, at the cost of one reallocation, and the
/// next 64 are free again. 64 `AudioTrack` headers are a few kilobytes, which
/// is nothing next to the two audio buffers each one already owns.
pub const TRACK_CAPACITY: usize = 64;

// ── Master limiter ──

/// Peak ceiling the limiter holds the master bus to, −1 dBFS.
///
/// Not 1.0: the samples we write are points on a waveform the converter
/// reconstructs between, and that reconstruction can overshoot the samples
/// themselves. A dB of margin is the usual allowance for it.
const LIMITER_CEILING: f32 = 0.891;

/// Release time constant, 50 ms.
///
/// Long enough not to modulate the waveform of a low note — a 40 Hz cycle is
/// 25 ms, and a release near that period distorts the fundamental instead of
/// riding it. Short enough that a single loud transient does not duck the
/// following bar. Attack is not a time constant at all: see [`MasterLimiter`].
const LIMITER_RELEASE_SECONDS: f32 = 0.050;

/// Stereo-linked peak limiter on the master bus.
///
/// The last stage before the audio device, and the only hard guarantee that
/// nothing leaves at more than full scale. Gain staging in the instruments
/// and the soft saturator on their outputs are what keep this idle; this is
/// what catches everything they cannot — many loud tracks at once, a plugin
/// with no output bound, a NaN out of a diverging filter.
///
/// Design notes:
///
/// * **Stereo-linked.** One gain, computed from `max(|L|, |R|)` and applied
///   to both channels, so a peak in one channel does not pull the image
///   across to the other.
/// * **Instant attack.** The gain that a sample needs is applied to that
///   same sample, not `n` samples later, so there is no overshoot to clean
///   up afterwards and no lookahead buffer to pay for. The alternative — a
///   millisecond attack — would let a millisecond of overshoot through, and
///   the only thing left to catch it would be a hard clip.
/// * **Smooth release.** One-pole, so the gain walks back to unity rather
///   than stepping.
///
/// Real-time safe: three floats of state, no allocation, no locks, no
/// branches that can panic.
struct MasterLimiter {
    /// Current gain, 0..=1. Never above unity: this only ever attenuates.
    gain: f32,
    /// One-pole coefficient for the release ramp.
    release_coeff: f32,
    /// The lowest gain reached anywhere in the block just processed — what
    /// the meter is drawn from. The worst moment rather than the average,
    /// because a limiter's whole job is the worst moment.
    block_min_gain: f32,
}

impl MasterLimiter {
    fn new(sample_rate: u32) -> Self {
        let sr = (sample_rate as f32).max(1.0);
        Self {
            gain: 1.0,
            release_coeff: 1.0 - (-1.0 / (LIMITER_RELEASE_SECONDS * sr)).exp(),
            block_min_gain: 1.0,
        }
    }

    fn reset(&mut self) {
        self.gain = 1.0;
        self.block_min_gain = 1.0;
    }

    /// Limit an interleaved stereo buffer in place.
    ///
    /// On return every sample is finite and within ±1.0. Any frame that was
    /// not finite on the way in leaves as silence.
    fn process(&mut self, output: &mut [f32]) {
        self.block_min_gain = 1.0;
        let mut frames = output.chunks_exact_mut(2);
        for frame in frames.by_ref() {
            // A NaN or infinity reaching the device is a full-scale noise
            // burst, so it is turned into silence here — and, just as
            // important, before it can be fed into the detector below, where
            // it would poison the gain state for every sample after it.
            let l = if frame[0].is_finite() { frame[0] } else { 0.0 };
            let r = if frame[1].is_finite() { frame[1] } else { 0.0 };

            let peak = l.abs().max(r.abs());
            // The backoff is not a fudge factor. `CEILING / peak` rounds to
            // nearest, and so does the multiply that applies it, so the
            // product can land up to three rounding steps above the ceiling.
            // Two epsilons of headroom covers that with margin and makes "at
            // or below the ceiling" exact rather than approximate.
            let target = if peak > LIMITER_CEILING {
                (LIMITER_CEILING / peak) * (1.0 - 2.0 * f32::EPSILON)
            } else {
                1.0
            };

            if target < self.gain {
                self.gain = target;
            } else {
                self.gain += (target - self.gain) * self.release_coeff;
            }
            if self.gain < self.block_min_gain {
                self.block_min_gain = self.gain;
            }

            // Belt and braces. `gain <= CEILING / peak` holds by
            // construction, so the product cannot exceed the ceiling and this
            // clamp cannot fire — it is here because it is the last line
            // before the audio device and the cost of being wrong is a
            // speaker.
            frame[0] = (l * self.gain).clamp(-1.0, 1.0);
            frame[1] = (r * self.gain).clamp(-1.0, 1.0);
        }

        // An interleaved stereo buffer with an odd sample count is malformed
        // and no device produces one, but the guarantee is unconditional: a
        // trailing sample gets the same treatment rather than going out
        // unchecked.
        for tail in frames.into_remainder() {
            let s = if tail.is_finite() { *tail } else { 0.0 };
            *tail = (s * self.gain).clamp(-LIMITER_CEILING, LIMITER_CEILING);
        }
    }
}

// ── AudioTrack ──

/// How many events one track's plugin queue holds before it would have to
/// grow.
///
/// It never grows: the pattern player is handed the queue's remaining room as
/// its budget and stops when it runs out, and clip playback has always fitted
/// inside it. Sized for the densest thing the sequencer can ask for — eight
/// lanes of five-note chords, each with the note-off of whatever it replaced,
/// across the two or three steps a callback can span — plus room for live
/// MIDI on top.
const PLUGIN_EVENT_CAPACITY: usize = 512;

pub struct AudioTrack {
    pub id: usize,
    pub kind: TrackKind,
    pub handle: Arc<TrackHandle>,
    pub instrument: Option<Box<dyn Plugin>>,
    /// The six insert slots, run between the instrument and the fader.
    pub chain: FxChain,
    /// Where the track sits in the image, −1..=1. See [`pan_gains`].
    pan: f32,
    /// Post-fader send levels, as linear gains. Zero — off — is where both
    /// start, so a session that has never opened a send mixes exactly as it
    /// did before sends existed.
    send: [f32; 2],
    /// Which track's pre-insert signal this track's chain keys off, by track
    /// id. Resolved to a position once per block; `None` is the internal key.
    key_source: Option<usize>,
    /// Recorded clips on this track's timeline.
    pub clips: Vec<MidiClip>,
    /// The step sequencer on this track, when it has one.
    ///
    /// Boxed because it carries all eight pattern slots — around 19 kB — and
    /// a track without a sequencer should not pay for them, least of all
    /// inside the `Vec<AudioTrack>` that is memcpy'd when a track is added.
    pattern: Option<Box<PatternPlayer>>,
    /// Where this track is reading its audio clips, on an audio track.
    playhead: audio_clips::AudioPlayhead,
    /// Where an audio track's recordings leave the audio thread.
    tap: Option<crate::record_tap::RecordTap>,
    /// Where an audio track's recorder is.
    recorder: track_record::AudioRecorder,
    /// Active recording buffer (when armed + transport recording).
    record_buf: RecordBuffer,
    /// Whether we were recording last buffer (to detect stop).
    was_recording: bool,
    /// Last tick position seen during recording (to detect loop wraps).
    last_record_tick: i64,
    /// Pass one's output: the instrument's sound, and the sidechain tap
    /// every keyed chain reads. Left as the instrument made it.
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    /// Pass two's working copy: the inserts, then the fader, run here so
    /// that `buf_l`/`buf_r` stay a clean tap. See [`inserts`].
    work_l: Vec<f32>,
    work_r: Vec<f32>,
    /// The dry copy a bypass crossfade in this track's chain needs.
    fx_scratch: FxScratch,
    /// Where this block's key comes from: a position in the track list,
    /// resolved from `key_source` before the inserts run.
    key_from: Option<usize>,
    /// The group this track plays into, by identity, as the front end set
    /// it; and where that group is in the track list, worked out whenever
    /// the list or a membership changes — never in the block. See
    /// [`groups`].
    group: Option<usize>,
    group_at: Option<usize>,
    /// The track's own sound, rendered, playing in place of its instrument
    /// and inserts: one audio region, read by the track's `playhead`. See
    /// [`frozen`].
    frozen: Option<MidiClip>,
    /// Where the frozen track's music ends: a stop from here on lets its
    /// region ring out. See [`MixerCommand::SetFrozen`].
    frozen_ring_from: i64,
    /// Kept audible under solo by its family: a child whose group is
    /// soloed, a group with a soloed child. Set each block while anything
    /// is soloed in a song with groups.
    solo_kin: bool,
    plugin_events: Vec<MidiEvent>,
    /// The clip notes chance left out, whose note-offs are left out with
    /// them. See [`crate::chance::Skipped`].
    skipped: crate::chance::Skipped,
    /// The clip notes sounding, so an edit never leaves one hanging. See
    /// [`sounding`].
    sounding: sounding::Sounding,
    /// Pre-instrument MIDI effects, run over the assembled event list.
    midi_fx: Vec<crate::midi_fx::MidiFxSlot>,
    /// Note-offs owed by a slot that was just bypassed or removed, played
    /// into the instrument on the next block so nothing hangs.
    midi_fx_owed: Vec<MidiEvent>,
    /// The chord-follow stage's book of held keys. See
    /// [`crate::midi_fx::Follower`].
    follower: crate::midi_fx::Follower,
    /// How far the track is held back, after its inserts, to meet the
    /// latest track. See [`compensation`].
    pdc: Option<compensation::DelayLine>,
    /// The LFOs on the track's controls. See [`lfo`].
    lfos: lfo::TrackLfos,
}

impl AudioTrack {
    /// Pass one's expensive half: this track's sound — its audio clips on
    /// an audio track, its instrument playing the events assembled for it
    /// on any other — into its own buffers. Touches nothing but this track,
    /// so every track's can run at once.
    fn render_source(&mut self, frames: usize, audio: &audio_clips::AudioBlock, input: &[f32], context: &FxContext<'_>) {
        if let Some(region) = &self.frozen {
            let region = std::slice::from_ref(region);
            let ring = Some(self.frozen_ring_from);
            self.playhead.render(region, audio, ring, &mut self.buf_l[..frames], &mut self.buf_r[..frames]);
            return;
        }
        if self.kind == TrackKind::Audio {
            self.playhead.render(&self.clips, audio, None, &mut self.buf_l[..frames], &mut self.buf_r[..frames]);
            self.take_input(input, frames, crate::engine::vu_release(frames, context.sample_rate));
        }
        if self.lfos.steps_instrument() {
            self.play_stepped(frames, context);
        } else if let Some(ref mut instrument) = self.instrument {
            let out_l = &mut self.buf_l[..frames];
            let out_r = &mut self.buf_r[..frames];
            let mut out_slices: [&mut [f32]; 2] = [out_l, out_r];
            instrument.transport(&context.transport);
            instrument.process(&[], &mut out_slices, &self.plugin_events);
        }
    }

    /// This track's inserts, when nothing keys them: they read only this
    /// track, so they can follow its instrument in the same job. A keyed
    /// strip waits for every instrument instead (see [`inserts`]).
    fn render_unkeyed_strip(&mut self, frames: usize, key_listen: Option<usize>, context: &FxContext<'_>) {
        debug_assert!(self.key_from.is_none());
        inserts::run_strip(
            (&mut self.chain, &self.lfos),
            (&self.buf_l[..frames], &self.buf_r[..frames]),
            None,
            (&mut self.work_l[..frames], &mut self.work_r[..frames]),
            &mut self.fx_scratch,
            key_listen == Some(self.id),
            context,
        );
    }

    pub fn new(handle: Arc<TrackHandle>, sample_rate: u32, max_buffer_size: usize) -> Self {
        Self {
            id: handle.id,
            kind: handle.kind,
            handle,
            instrument: None,
            chain: FxChain::new(sample_rate),
            pan: 0.0,
            send: [0.0; 2],
            key_source: None,
            clips: Vec::new(),
            pattern: None,
            playhead: audio_clips::AudioPlayhead::default(),
            tap: None,
            recorder: track_record::AudioRecorder::default(),
            record_buf: RecordBuffer::new(),
            was_recording: false,
            last_record_tick: -1,
            buf_l: vec![0.0; max_buffer_size],
            buf_r: vec![0.0; max_buffer_size],
            work_l: vec![0.0; max_buffer_size],
            work_r: vec![0.0; max_buffer_size],
            fx_scratch: FxScratch::new(max_buffer_size),
            key_from: None,
            group: None,
            group_at: None,
            frozen: None,
            frozen_ring_from: i64::MAX,
            solo_kin: false,
            plugin_events: Vec::with_capacity(PLUGIN_EVENT_CAPACITY),
            skipped: crate::chance::Skipped::default(),
            sounding: sounding::Sounding::default(),
            midi_fx: Vec::with_capacity(crate::midi_fx::MAX_MIDI_FX_SLOTS),
            // Room for every key's off: the follow stage can owe one per
            // pitch when the transport stops.
            midi_fx_owed: Vec::with_capacity(128),
            follower: crate::midi_fx::Follower::new(),
            pdc: None,
            lfos: lfo::TrackLfos::default(),
        }
    }
}

/// Writes pattern events straight into a track's plugin queue.
///
/// The conversion from song time to buffer position happens here, through
/// [`PlaybackWindow::sample_offset`] — the same call clip playback makes a few
/// lines further down, which is what "a pattern step and a clip note on the
/// same beat land on the same sample" rests on.
///
/// The queue is never grown. When it is full the sink refuses, and the
/// generator stops rather than dropping events out of the middle of a step.
struct TrackEventSink<'a> {
    events: &'a mut Vec<MidiEvent>,
    window: &'a PlaybackWindow,
}

impl EventSink for TrackEventSink<'_> {
    fn accept(&mut self, event: PatternEvent) -> bool {
        if self.events.len() >= self.events.capacity() {
            return false;
        }
        self.events.push(MidiEvent {
            sample_offset: self.window.sample_offset(event.tick),
            status: event.status,
            data1: event.data1,
            data2: event.data2,
        });
        true
    }
}

/// Put a track's events in the order the instrument will read them.
///
/// A hand-written insertion sort, and not for speed: `slice::sort_by_key` is
/// a merge sort that allocates a scratch buffer past twenty elements, which
/// on the audio thread is exactly the thing this whole crate is arranged to
/// avoid. These lists are short and arrive nearly sorted — clips are stored
/// in tick order and a pattern generates step by step — so the insertion sort
/// is linear in practice as well as allocation-free.
///
/// Stable, which is load-bearing: a note-off written before a note-on at the
/// same offset has to stay before it, or a pattern switch kills the voice it
/// just started.
fn sort_events_by_offset(events: &mut [MidiEvent]) {
    for i in 1..events.len() {
        let mut j = i;
        while j > 0 && events[j - 1].sample_offset > events[j].sample_offset {
            events.swap(j - 1, j);
            j -= 1;
        }
    }
}

// ── Send buses ──

/// One of the two send buses: what the tracks feed, what it runs, and what it
/// returns to the master.
///
/// Not an [`AudioTrack`]. A bus has no instrument, no clips, no pattern, no
/// recording and no sends of its own — modelling it as a track would mean six
/// fields that are permanently `None` on two of the three strips in every
/// session, and an `audible` rule that has to remember to exempt it from
/// solo. Being a different type means the solo exemption is structural: the
/// bus is not in the list solo is computed over.
struct BusStrip {
    /// The UI's handle: mute, return level and the bus meter. `None` until
    /// the front end attaches one, which is what an `AddTrack` carrying a bus
    /// kind does.
    handle: Option<Arc<TrackHandle>>,
    /// The bus's own six inserts — the reverb, the delay.
    chain: FxChain,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    /// The dry copy a bypass crossfade in the bus's chain needs.
    fx_scratch: FxScratch,
    /// Whether any track sent to the bus this block. A bus with nothing in it
    /// and nothing fed to it is skipped entirely, which is what keeps a
    /// session with no sends bit-identical to one from before they existed.
    fed: bool,
    /// How far the bus is held back to meet a later bus. See
    /// [`compensation`].
    pdc: Option<compensation::DelayLine>,
}

impl BusStrip {
    fn new(sample_rate: u32, max_buffer_size: usize) -> Self {
        Self {
            handle: None,
            chain: FxChain::new(sample_rate),
            buf_l: vec![0.0; max_buffer_size],
            buf_r: vec![0.0; max_buffer_size],
            fx_scratch: FxScratch::new(max_buffer_size),
            fed: false,
            pdc: None,
        }
    }

    /// The bus's return level into the master, and whether it is muted.
    ///
    /// Both come from the same [`TrackHandle`] a track's fader does, so the
    /// return is the strip's fader rather than a control of its own. A bus
    /// with no handle attached returns at unity: the audio has to go
    /// somewhere, and silence would be a worse default than loud.
    fn return_gain(&self) -> f32 {
        strip_gain(self.handle.as_deref())
    }
}

// ── Mixer ──

pub struct Mixer {
    tracks: Vec<AudioTrack>,
    master_vu: Arc<VuLevels>,
    command_rx: Receiver<MixerCommand>,
    clip_tx: Sender<ClipSnapshot>,
    metronome: Metronome,
    /// The practice click, when the practice room asked for one:
    /// (bpm, pattern), plus its own beat phase.
    practice_click: Option<(f64, u8)>,
    practice_beat_phase: f64,
    sample_rate: u32,
    max_buffer_size: usize,
    /// Pre-allocated scratch buffers for mix — avoids allocation in process().
    scratch_l: Vec<f32>,
    scratch_r: Vec<f32>,
    /// Pre-allocated buffer for live MIDI conversion.
    live_events: Vec<(MidiEvent, i64)>,
    /// This block of the interface's input, inputs 1 and 2 interleaved —
    /// see [`crate::audio_input`]. Filled through [`Mixer::input_block`]
    /// before `process`, and only good for the block it was filled for.
    input: Vec<f32>,
    /// How many frames of `input` this block has; none when the engine
    /// has no input.
    input_frames: usize,
    /// The setup card's test tone, while it is on.
    test_tone: Option<test_tone::TestTone>,
    /// Where a set being recorded leaves — the master as it leaves for the
    /// device — and whether one is: see [`MixerCommand::RecordSet`].
    set_tap: Option<crate::record_tap::RecordTap>,
    recording_set: bool,
    /// One scratch buffer for the whole MIDI-FX layer. Pass 1 is
    /// sequential, so one is enough for every track's chain.
    midi_fx_scratch: Vec<MidiEvent>,
    /// The window the previous callback rendered, when playback was running.
    ///
    /// One per mixer rather than one per track: the window is a fact about
    /// the transport and the block, so every track's is the same window, and
    /// two tracks that computed it separately could disagree. `None` whenever
    /// the transport is not rolling, which is what makes the first block
    /// after a start discontinuous — see [`PlaybackWindow::is_continuous`].
    last_window: Option<PlaybackWindow>,
    /// How many times the loop has gone round since play began — the pass
    /// chance's dice are thrown for. See [`crate::chance::Dice::pass`].
    loop_pass: u32,
    /// Final stage before the audio device — see [`MasterLimiter`].
    limiter: MasterLimiter,
    /// The limiter's gain reduction, as the UI reads it. The ballistics are
    /// here rather than in the UI because only this side sees every sample:
    /// see [`crate::fx::GrBallistics`].
    limiter_gr: GrBallistics,
    /// Whether the limiter is in: always, but for an offline render of one
    /// track on its own (a freeze), which has to be that track exactly and
    /// gets a fader after it to tame it.
    limiting: bool,
    /// Whether someone may be playing along live: the live engine, not an
    /// offline render. A track being played live is then not held back by
    /// the delay compensation. See [`compensation::is_monitored`].
    live_input: bool,
    limiter_gr_meter: Arc<GrMeter>,
    /// The two send buses, A and B.
    bus_a: BusStrip,
    bus_b: BusStrip,
    /// The master's own six inserts, between the mix and the limiter.
    master_chain: FxChain,
    /// The master row's handle, for its meter. See the `AddTrack` arm.
    master_handle: Option<Arc<TrackHandle>>,
    /// The dry copy a bypass crossfade in the master's chain needs. Tracks
    /// and buses carry their own, so that their chains share nothing.
    fx_scratch: FxScratch,
    /// The track whose sidechain key is being monitored in place of its own
    /// output, if any.
    ///
    /// **One, and it is the type that says so.** An `Option<usize>` cannot
    /// hold two, so "only one key listen at a time" is not a rule anybody has
    /// to remember — setting a second one puts the first back by itself.
    key_listen: Option<usize>,
    /// Whether the transport was rolling on the previous block, so that a
    /// stop can clear the key listen without the front end having to.
    was_playing: bool,
    /// A [`MixerCommand::DiscardRecording`] waiting for the recording pass.
    ///
    /// A flag rather than work done in `apply_command`, because emptying a
    /// record buffer needs the transport — loop start or playhead — and the
    /// transport arrives with `process`, not with the command.
    discard_recording: bool,
    /// Whether the previous block was inside a count-in, so the metronome's
    /// beat tracker can be reset on the way in rather than swallowing the
    /// countdown's first click.
    was_counting: bool,
    /// The threads the tracks' instruments and inserts are shared out to.
    /// See [`crate::parallel`].
    workers: Workers,
    /// Where instruments and effects taken out of the mix are sent to be
    /// dropped, when the front end gave somewhere — see [`Retired`].
    retire: Option<Sender<Retired>>,
    /// How far the tracks' direct sum to the master is held back, to meet
    /// the latest bus's return. See [`compensation`].
    direct_pdc: Option<compensation::DelayLine>,
    /// How late the mix is heard because of the compensation: what the
    /// metronome is held back by.
    pdc_total: usize,
    /// The song's tempo and signature map. See [`MixerCommand::SetTempoMap`].
    tempo_map: Arc<TempoMap>,
    /// A map arrived since the last block. When it is one of a single
    /// tempo, the transport's own tempo is set from it once — see `process`.
    tempo_map_fresh: bool,
    /// The song's chord track. See [`MixerCommand::SetChordMap`].
    chord_map: Arc<crate::chord_map::ChordMap>,
    /// Whether any track is a group, so a song without one takes exactly
    /// the path it always did. Kept with the groups' positions.
    has_groups: bool,
    /// Frames rendered with the transport stopped: what the LFOs free-run
    /// on until the song plays. See [`lfo`].
    lfo_free_frames: u64,
    /// The playground's decks and preview. See [`playground`].
    playground: playground::Playground,
    /// The cue the last block made, beside the main mix — see
    /// [`crate::cue`] — and how many frames of it there are; none when
    /// nothing was cued.
    cue_l: Vec<f32>,
    cue_r: Vec<f32>,
    cue_frames: usize,
}

/// An instrument or effect the mix is done with, on its way back to the
/// thread that built it.
///
/// Freeing one is not the audio thread's work: a built-in's buffers are a
/// free the callback should not pay for, and a hosted plugin must be
/// deactivated and destroyed on the thread it lives on. So a replaced
/// instrument, a removed track's instrument and inserts, and a removed or
/// refused effect are posted on a channel the front end drains — allocation
/// free, lock free — and dropped there. With no channel, or a full one, they
/// are dropped where they are, as they always were.
pub enum Retired {
    Instrument(Box<dyn Plugin + Send>),
    Effect(Box<dyn crate::fx::Effect>),
    /// A compensation plan, holding the delay lines it replaced.
    Compensation(Box<Compensation>),
    /// A removed track's delay line.
    DelayLine(compensation::DelayLine),
}

impl Mixer {
    /// The mixer the audio callback runs: its worker threads ask to be
    /// scheduled as real-time audio. Starts threads, so it is built before
    /// the mixer moves to the audio thread, never on it.
    pub fn new(
        command_rx: Receiver<MixerCommand>,
        master_vu: Arc<VuLevels>,
        clip_tx: Sender<ClipSnapshot>,
        sample_rate: u32,
        max_buffer_size: usize,
    ) -> Self {
        let workers = Workers::new(
            crate::parallel::audio_threads(),
            Some((max_buffer_size as u32, sample_rate)),
        );
        Self::with_workers(command_rx, master_vu, clip_tx, sample_rate, max_buffer_size, workers)
    }

    /// A mixer for rendering a song to a file rather than to a device.
    ///
    /// The same mixer in every respect but one: its worker threads are
    /// ordinary threads. An export runs as fast as the machine allows while
    /// the screen keeps drawing, and real-time priority on a job with no
    /// deadline would only take cores from everything else.
    ///
    /// `threads` counts the calling thread, as [`Mixer::set_threads`] does;
    /// [`crate::parallel::audio_threads`] is what the live engine uses.
    pub fn offline(
        command_rx: Receiver<MixerCommand>,
        master_vu: Arc<VuLevels>,
        clip_tx: Sender<ClipSnapshot>,
        sample_rate: u32,
        max_buffer_size: usize,
        threads: usize,
    ) -> Self {
        let workers = Workers::new(threads, None);
        let mut mixer = Self::with_workers(command_rx, master_vu, clip_tx, sample_rate, max_buffer_size, workers);
        // Nobody plays along with a render: every track is held back.
        mixer.live_input = false;
        mixer
    }

    fn with_workers(
        command_rx: Receiver<MixerCommand>,
        master_vu: Arc<VuLevels>,
        clip_tx: Sender<ClipSnapshot>,
        sample_rate: u32,
        max_buffer_size: usize,
        workers: Workers,
    ) -> Self {
        Self {
            tracks: Vec::with_capacity(TRACK_CAPACITY),
            master_vu,
            command_rx,
            clip_tx,
            metronome: Metronome::new(sample_rate as f64),
            practice_click: None,
            practice_beat_phase: 0.0,
            sample_rate,
            max_buffer_size,
            scratch_l: vec![0.0; max_buffer_size],
            scratch_r: vec![0.0; max_buffer_size],
            live_events: Vec::with_capacity(256),
            input: vec![0.0; max_buffer_size * crate::audio_input::CHANNELS],
            input_frames: 0,
            test_tone: None,
            set_tap: None,
            recording_set: false,
            midi_fx_scratch: Vec::with_capacity(crate::midi_fx::MIDI_FX_EVENT_CAPACITY),
            last_window: None,
            loop_pass: 0,
            limiter: MasterLimiter::new(sample_rate),
            limiter_gr: GrBallistics::new(),
            limiting: true,
            live_input: true,
            limiter_gr_meter: Arc::new(GrMeter::new()),
            bus_a: BusStrip::new(sample_rate, max_buffer_size),
            bus_b: BusStrip::new(sample_rate, max_buffer_size),
            master_chain: FxChain::new(sample_rate),
            master_handle: None,
            fx_scratch: FxScratch::new(max_buffer_size),
            key_listen: None,
            was_playing: false,
            discard_recording: false,
            was_counting: false,
            workers,
            retire: None,
            direct_pdc: None,
            pdc_total: 0,
            tempo_map: Arc::new(TempoMap::default()),
            tempo_map_fresh: false,
            chord_map: Arc::new(crate::chord_map::ChordMap::default()),
            has_groups: false,
            lfo_free_frames: 0,
            playground: playground::Playground::new(sample_rate, max_buffer_size),
            cue_l: vec![0.0; max_buffer_size],
            cue_r: vec![0.0; max_buffer_size],
            cue_frames: 0,
        }
    }

    /// What the playground's players are doing, as the screen reads it.
    /// Handed out before the mixer moves to the audio thread, like the
    /// limiter's meter.
    #[must_use]
    pub fn playground_meter(&self) -> Arc<playground::PlaygroundMeter> {
        self.playground.meter()
    }

    /// Point the playground's meter at one the front end already holds.
    /// Called once, before the mixer reaches the audio thread.
    pub fn set_playground_meter(&mut self, meter: Arc<playground::PlaygroundMeter>) {
        self.playground.set_meter(meter);
    }

    /// The last block's cue into `out`, interleaved stereo of the block's
    /// length: what the playground put on the cue, or silence.
    pub fn cue_into(&self, out: &mut [f32]) {
        let frames = (out.len() / 2).min(self.cue_frames);
        for i in 0..frames {
            out[i * 2] = self.cue_l[i];
            out[i * 2 + 1] = self.cue_r[i];
        }
        out[frames * 2..].fill(0.0);
    }

    /// Send what the mix is done with to `to` rather than dropping it on
    /// the audio thread. Called once, before the mixer moves there; see
    /// [`Retired`]. The channel should be bounded and made in advance.
    pub fn retire_into(&mut self, to: Sender<Retired>) {
        self.retire = Some(to);
    }

    /// Hand `item` back, or drop it here when there is nowhere to send it.
    /// It is told it is done with first, here on the audio thread, where a
    /// hosted plugin's processing has to stop.
    fn retire(&self, mut item: Retired) {
        match &mut item {
            Retired::Instrument(instrument) => instrument.release(),
            Retired::Effect(effect) => effect.release(),
            Retired::Compensation(_) | Retired::DelayLine(_) => {}
        }
        if let Some(to) = &self.retire {
            // A full channel hands the item back, and it drops here — the
            // old behaviour, kept as the fallback rather than a block.
            let _ = to.try_send(item);
        }
    }

    /// Take the master limiter out, for an offline render of one track on
    /// its own — see `limiting`. Never on the live engine: the limiter is
    /// the one guarantee about what reaches the device.
    pub fn without_limiter(&mut self) {
        self.limiting = false;
    }

    /// The song's tempo and signature map, as the last
    /// [`MixerCommand::SetTempoMap`] left it. The engine advances the
    /// transport through it after each block.
    #[must_use]
    pub fn tempo_map(&self) -> &TempoMap {
        &self.tempo_map
    }

    /// Spread the audio over `threads` threads in all, the audio thread
    /// included; one runs everything on the audio thread. Starts threads,
    /// so never call it on the audio thread.
    pub fn set_threads(&mut self, threads: usize) {
        self.workers = Workers::new(threads, Some((self.max_buffer_size as u32, self.sample_rate)));
    }

    /// How many threads the audio is spread over, the audio thread included.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.workers.threads()
    }

    /// The track whose key is being monitored, if any.
    #[must_use]
    pub fn key_listen(&self) -> Option<usize> {
        self.key_listen
    }

    /// The meter the master limiter publishes its gain reduction to.
    ///
    /// Handed out before the mixer moves to the audio thread; the UI holds
    /// the other end of the `Arc` and reads two atomics to draw it.
    #[must_use]
    pub fn limiter_gr_meter(&self) -> Arc<GrMeter> {
        self.limiter_gr_meter.clone()
    }

    /// Point the master limiter's meter at one the front end already holds.
    ///
    /// Called once, before the mixer reaches the audio thread. The engine
    /// creates the meter early — before it knows whether there is a device to
    /// build a mixer for at all — so this is how the two are joined.
    pub fn set_limiter_gr_meter(&mut self, meter: Arc<GrMeter>) {
        self.limiter_gr_meter = meter;
    }

    /// Where the next block's input goes: `frames` frames of inputs 1 and
    /// 2, interleaved. The engine fills it from the interface just before
    /// `process`; a block nobody filled has no input at all.
    pub fn input_block(&mut self, frames: usize) -> &mut [f32] {
        let len = frames * crate::audio_input::CHANNELS;
        // A driver past its own stated maximum, as for every other buffer
        // here: one allocation is a glitch, the alternative is a panic.
        if self.input.len() < len {
            self.input.resize(len, 0.0);
        }
        self.input_frames = frames;
        &mut self.input[..len]
    }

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
    fn block_tempo(&mut self, transport: &Transport, tick: i64, frames: usize) -> (f64, f64) {
        let map = &*self.tempo_map;
        let fresh = std::mem::take(&mut self.tempo_map_fresh);
        if map.is_constant() {
            // A map of one tempo arriving is the song's tempo being set — or
            // the last change being taken away, after the block before this
            // one wrote the old map's tempo into the transport.
            if fresh {
                transport.set_tempo_centi(map.base_centibpm());
            }
            let bpm = transport.tempo_bpm();
            return (bpm, (bpm * Transport::PPQ as f64) / (60.0 * self.sample_rate as f64));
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

    /// The insert chain a command is addressed to, if it exists.
    fn chain_mut(&mut self, target: FxTarget) -> Option<&mut FxChain> {
        match target {
            FxTarget::Track(id) => self
                .tracks
                .iter_mut()
                .find(|t| t.id == id)
                .map(|t| &mut t.chain),
            FxTarget::BusA => Some(&mut self.bus_a.chain),
            FxTarget::BusB => Some(&mut self.bus_b.chain),
            FxTarget::Master => Some(&mut self.master_chain),
        }
    }

    /// Process one buffer cycle.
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
    pub fn process(&mut self, output: &mut [f32], midi_messages: &[MidiMessage], transport: &Transport) {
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
        let playing = transport.is_playing();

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
        let looping = transport.is_looping();
        let current_tick = transport.position_ticks();
        let (bpm, ticks_per_sample) = self.block_tempo(transport, current_tick, num_frames);
        let loop_end = transport.loop_end();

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
        let clock_map: &crate::tempo_map::TempoMap = &self.tempo_map;
        let audio_block = audio_clips::AudioBlock {
            frames: num_frames,
            playing,
            position: current_tick,
            residual: transport.residual(),
            clock: if clock_map.is_constant() {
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
        };
        // The playground's block: at the song's tempo — the playhead's
        // while it rolls, the song's own while it is stopped — and on the
        // song's grid while it rolls.
        self.playground.begin_block(&playground::Block {
            frames: num_frames,
            sample_rate: self.sample_rate,
            centibpm: if playing || clock_map.is_constant() { transport.tempo_centi() } else { clock_map.base_centibpm() },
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
        let input_len =
            if self.input_frames == num_frames { num_frames * crate::audio_input::CHANNELS } else { 0 };

        // Convert live MIDI to plugin events (reuse pre-allocated buffer).
        // Each event carries its age in ticks: how far into the past, in
        // song time, the note was actually struck. Messages arrive between
        // callbacks and are drained at the top of the next one, so with no
        // correction every note lands on a block edge — a 10ms-plus grid at
        // large buffers. The age puts it back where the player put it.
        self.live_events.clear();
        let drain_micros = phosphor_midi::clock::now_micros();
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
            &self.tempo_map,
            (num_frames, self.lfo_free_frames, self.sample_rate),
        );
        if !playing {
            self.lfo_free_frames = self.lfo_free_frames.wrapping_add(num_frames as u64);
        }

        let live_events = std::mem::take(&mut self.live_events);
        let clip_tx = &self.clip_tx;
        let tempo_map = &*self.tempo_map;
        // Taken, not read: a discard applies to exactly one block, whether or
        // not anything was recording when it landed.
        let discard = std::mem::take(&mut self.discard_recording);
        let loop_pass = self.loop_pass;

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

            // An audio track records here, before anything is heard: the
            // input raw, the edges as marks. See `track_record`.
            if track.kind == TrackKind::Audio {
                track.record_audio(&self.input[..input_len], &audio_block, recording, discard);
            }

            let is_midi_active = track.kind == TrackKind::Instrument
                && track.handle.config.is_midi_active();
            let is_armed = track.handle.config.is_armed();
            let should_record = playing && recording && is_armed && is_midi_active;

            // ── Recording ──
            if should_record && !track.was_recording {
                // Start recording at the loop start, not the current position,
                // so the clip spans the full loop region
                let rec_start = if looping { transport.loop_start() } else { current_tick };
                track.record_buf.start(rec_start);
                tracing::debug!("rec start track={} tick={}", track.id, current_tick);
            }

            // Detect loop wrap: current tick jumped backward means transport looped.
            if should_record && track.was_recording && looping
                && track.record_buf.is_active() && track.last_record_tick >= 0
                && current_tick < track.last_record_tick
            {
                // A downbeat played a hair early belongs to the pass it was
                // aimed at. Notes still held within a 32nd of the wrap come
                // out of this take and re-strike at the top of the next —
                // without this they commit as a stray sliver at the far
                // right of the previous bar.
                let window = RecordBuffer::ANTICIPATION;
                let end_rel = loop_end - track.record_buf.start_tick();
                let (anticipated, carried) = track.record_buf.take_anticipated(end_rel, window);
                commit_recording(track, loop_end, clip_tx, tempo_map);
                // Start new recording at loop start, not current_tick
                // (current_tick may be a few ticks past 0 due to buffer boundaries)
                track.record_buf.start(transport.loop_start());
                for &(note, velocity) in anticipated.iter().take(carried) {
                    track.record_buf.record(transport.loop_start(), 0x90, note, velocity);
                }
            }
            if should_record {
                track.last_record_tick = current_tick;
            }

            // ── A scrapped pass ──
            //
            // Undo, while the recorder is holding uncommitted notes. The
            // buffer restarts where a fresh pass would — loop start, or the
            // playhead when not looping — and stays active, so the player
            // replays the part without the transport so much as flinching.
            //
            // Before the stop-commit below on purpose: a discard racing a
            // stop must not have the stop commit the very notes the discard
            // was sent to remove. Emptied first, the stop then commits
            // nothing at all.
            if discard && track.was_recording && track.record_buf.is_active() {
                let rec_start = if looping { transport.loop_start() } else { current_tick };
                track.record_buf.start(rec_start);
                tracing::debug!("rec discard track={} restart at tick={}", track.id, rec_start);
            }

            // Commit when recording stops (user pressed stop)
            if !should_record && track.was_recording {
                commit_recording(track, current_tick, clip_tx, tempo_map);
            }
            track.was_recording = should_record;

            // Record live MIDI events (and pass through for monitoring).
            // Monitoring renders at the block edge — an already-played note
            // should sound as soon as possible. The recorded tick walks back
            // by the event's age, clamped to the take's start so a note
            // struck just before the loop wrapped lands on the downbeat
            // instead of before the take exists.
            //
            // And back by the plugins' delay too: the player kept time with
            // a mix heard that much late. See [`compensation`].
            if is_midi_active {
                let heard_late = delay_ticks(self.pdc_total, ticks_per_sample);
                for (ev, age_ticks) in &live_events {
                    track.plugin_events.push(*ev);
                    if should_record {
                        let played_tick =
                            (current_tick - age_ticks - heard_late).max(track.record_buf.start_tick());
                        track.record_buf.record(played_tick, ev.status, ev.data1, ev.data2);
                    }
                }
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
            let ctx = crate::midi_fx::MidiFxContext {
                sample_rate: self.sample_rate as f32,
                tempo_bpm: bpm,
                playing,
                num_frames: num_frames as u32,
                block_start_tick: current_tick,
                ticks_per_sample,
                chords: &self.chord_map,
                first_tick: window.from(),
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
        // Resolved from the stored identity to a position every block,
        // never cached: a track that has been deleted must fall back to
        // the internal key *this* block rather than reading whatever now
        // sits where it used to. A key that names this same track is no
        // key at all. Monitoring the key needs it resolved whether or not
        // anything in the chain asked for one — the point of the switch
        // is to hear what a compressor *would* be keying off, including
        // on a track that has not got one yet.
        //
        // Settled before any sound is made, because it decides which
        // strips can run alongside their own instrument.
        let key_listen = self.key_listen;
        for index in 0..self.tracks.len() {
            let track = &self.tracks[index];
            let listening = key_listen == Some(track.id);
            // A frozen track's inserts are in its frozen audio: there is
            // nothing left on it to key.
            let from = track
                .key_source
                .filter(|_| !track.is_frozen() && (track.chain.wants_key() || listening))
                // A group is never a key: what a key reads is a track's own
                // sound before its inserts, and a group's is its tracks' sum,
                // which is not made until after every keyed strip has run —
                // a key on one would read silence. The chain keys off its
                // own track instead, as with a key whose track is gone.
                //
                // Nor is a frozen track: its sound before its inserts is
                // gone, rendered into audio that is after them — keying off
                // that would duck differently from the song as it was. The
                // chain keys off its own track, and the front end says so.
                .and_then(|id| {
                    self.tracks.iter().position(|t| t.id == id && t.kind != TrackKind::Group && !t.is_frozen())
                })
                .filter(|&position| position != index);
            let track = &mut self.tracks[index];
            track.key_from = from;
            if track.work_l.len() < num_frames {
                track.work_l.resize(num_frames, 0.0);
                track.work_r.resize(num_frames, 0.0);
            }
        }

        // Where the song is, for whatever syncs to it: a few binary searches
        // of the map, once a block. A song of one tempo is the transport's
        // own tempo, which the map need not know about yet.
        let context = FxContext {
            sample_rate: self.sample_rate as f32,
            tempo_bpm: bpm as f32,
            playing,
            transport: self.tempo_map.transport_at(current_tick, bpm, playing),
            key: None,
        };

        // ── Every instrument, and every unkeyed strip, spread over the cores ──
        //
        // The events are assembled; what is left is the sound, and each
        // track's touches only that track — its inserts too, unless another
        // track keys them, so they run straight after its instrument in the
        // same job.
        {
            let input = &self.input[..input_len];
            let each = EachMut::new(&mut self.tracks);
            self.workers.for_each(each.len(), &|index| {
                // SAFETY: the job's own index.
                let track = unsafe { each.get(index) };
                track.render_source(num_frames, &audio_block, input, &context);
                // A frozen track's inserts are in its frozen audio; a
                // group's wait for its children's sum.
                if track.is_frozen() {
                    track.frozen_strip(num_frames);
                } else if track.key_from.is_none() && track.kind != TrackKind::Group {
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
            let Self { tracks, bus_a, bus_b, workers, has_groups, direct_pdc, live_input, playground, cue_l, cue_r, cue_frames, .. } =
                self;
            // Someone can be playing along only while the song is not just
            // playing back: stopped, or recording. See `mix::Pass`.
            let (has_groups, live_input) = (*has_groups, *live_input && (!playing || recording));

            for bus in [&mut *bus_a, &mut *bus_b] {
                if bus.buf_l.len() < num_frames {
                    bus.buf_l.resize(num_frames, 0.0);
                    bus.buf_r.resize(num_frames, 0.0);
                }
                bus.buf_l[..num_frames].fill(0.0);
                bus.buf_r[..num_frames].fill(0.0);
                bus.fed = false;
            }

            // ── The keyed strips, spread over the cores ──
            //
            // Every other strip ran beside its instrument. These read
            // another track's instrument as well, so they wait until every
            // instrument is done — and when nothing is keyed, which is most
            // sessions, there is no second batch at all.
            if tracks.iter().any(|t| t.key_from.is_some()) {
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
                [&mut *bus_a, &mut *bus_b],
                workers,
                (&mut master_l[..num_frames], &mut master_r[..num_frames]),
                playground,
                &mix::Pass { frames: num_frames, any_solo, has_groups, key_listen, context: &context, live_input, vu_release },
            );

            // ── The buses ──
            //
            // Their own inserts, then their returns into the mix: A before
            // B, as always.
            {
                let mut buses = [&mut *bus_a, &mut *bus_b];
                let each = EachMut::new(&mut buses);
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
            for bus in [&mut *bus_a, &mut *bus_b] {
                return_bus(bus, &mut master_l[..num_frames], &mut master_r[..num_frames], vu_release);
            }
            // The decks through the crossfader, ahead of the master's
            // inserts so they play through them; the cue beside.
            if cue_l.len() < num_frames {
                cue_l.resize(num_frames, 0.0);
                cue_r.resize(num_frames, 0.0);
            }
            let cued = playground.finish(
                (&mut master_l[..num_frames], &mut master_r[..num_frames]),
                (&mut cue_l[..num_frames], &mut cue_r[..num_frames]),
                num_frames,
            );
            *cue_frames = if cued { num_frames } else { 0 };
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
        self.input_frames = 0;

        // Return scratch buffers to self (no allocation, just moves)
        self.scratch_l = master_l;
        self.scratch_r = master_r;

        // Mix metronome click into output (after tracks, so it's always audible)
        //
        // The count-in owns this spot while it runs: the transport is still
        // stopped — no clips, no recording — and only the countdown's click
        // sounds. The countdown is consumed here on the audio thread, and
        // the block it reaches zero on is the block that fires the
        // transport, which is what lands the take's first downbeat exactly
        // on the bar rather than a UI frame late.
        if transport.is_counting_in() {
            if !self.was_counting {
                self.metronome.reset();
            }
            let elapsed = transport.count_in_total_ticks() - transport.count_in_remaining();
            let sig = self.tempo_map.signature_at(current_tick);
            self.metronome.count_in(output, elapsed, sig, ticks_per_sample, self.pdc_total);
            let fired = transport.consume_count_in(num_frames as u32, self.sample_rate);
            self.was_counting = !fired;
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
            for i in 0..num_frames {
                tap.push(output[i * 2], output[i * 2 + 1]);
            }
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
    }

    /// Test-only: read a MIDI effect's parameter as the audio thread holds
    /// it, so a test can prove a command landed rather than assume it.
    #[cfg(any(test, feature = "test-introspection"))]
    pub fn midi_fx_param(&self, track_id: usize, slot: usize, index: usize) -> Option<f32> {
        let track = self.tracks.iter().find(|t| t.id == track_id)?;
        Some(track.midi_fx.get(slot)?.fx.get_parameter(index))
    }

    pub fn reset_all(&mut self) {
        self.reset(false);
    }

    /// The engine's panic flag, which the song's stop raises as well as
    /// the panic key. The queue is taken first, so a playground stop sent
    /// with a panic lands before it. With the playground still playing,
    /// this is the song stopping: the decks, the tracks they hold, and the
    /// buses and master they play through are spared, and the block is
    /// rendered as usual — the design has the decks play on while the song
    /// is stopped. Otherwise everything is reset. Answers whether it was
    /// spared.
    pub fn panic(&mut self) -> bool {
        let _ = self.drain_commands();
        let spare = self.playground.playing();
        self.reset(spare);
        spare
    }

    fn reset(&mut self, spare_playground: bool) {
        // The panic stops the playground's decks too: a loop still running
        // after the panic key is the sound it exists to stop.
        if !spare_playground {
            self.playground.reset();
            self.cue_frames = 0;
        }
        let clip_tx = &self.clip_tx;
        let tempo_map = &*self.tempo_map;
        for track in &mut self.tracks {
            if spare_playground && self.playground.holds_arrangement(track.id) {
                continue;
            }
            if let Some(ref mut inst) = track.instrument {
                inst.reset();
            }
            // A panic kills the tails too. A reverb still ringing after the
            // instruments have been silenced is exactly the sound the panic
            // key exists to stop.
            track.chain.reset();
            // And the MIDI effects drop their state silently — a latched arp
            // still firing note-ons a millisecond after the panic is the
            // worst possible version of a panic that does not panic.
            for slot in &mut track.midi_fx {
                slot.fx.reset();
            }
            track.midi_fx_owed.clear();
            track.follower.reset();
            // A panic is a hard cut, and an audio clip's is no exception:
            // the engine sends silence for the block the panic lands on —
            // the instruments' tails and the reverb's are cut the same
            // way — so a 5 ms fade owed after it would be sound coming
            // back out of that silence, a second click rather than none.
            // A stop that is not a panic (an export's end, a pause from a
            // controller) still fades; see `audio_clips`.
            track.playhead.reset();
            track.stop_recording_audio(f64::from(self.sample_rate));
            track.handle.vu.set(0.0, 0.0);
            // Commit any active recording before resetting (don't lose overdubs)
            if track.record_buf.is_active() && track.was_recording {
                let end_tick = track.last_record_tick.max(0);
                commit_recording(track, end_tick, clip_tx, tempo_map);
            } else if track.record_buf.is_active() {
                track.record_buf.discard();
            }
            track.was_recording = false;
            // A panic resets the instruments underneath the sequencer, so the
            // notes it is holding are already gone: the table is dropped
            // rather than sounded, which would only send offs to voices that
            // no longer exist.
            if let Some(ref mut player) = track.pattern {
                player.silence();
            }
        }
        self.last_window = None;
        self.key_listen = None;
        self.metronome.reset();
        if spare_playground {
            return;
        }
        for bus in [&mut self.bus_a, &mut self.bus_b] {
            bus.chain.reset();
            bus.buf_l.fill(0.0);
            bus.buf_r.fill(0.0);
            if let Some(handle) = &bus.handle {
                handle.vu.set(0.0, 0.0);
            }
        }
        self.master_chain.reset();
        if let Some(handle) = &self.master_handle {
            handle.vu.set(0.0, 0.0);
        }
        self.limiter.reset();
        self.limiter_gr.reset();
        self.limiter_gr_meter.reset();
    }
}

/// Whether a track kind is one of the strips the mix returns *into*, rather
/// than one that feeds it.
fn is_bus(kind: TrackKind) -> bool {
    matches!(kind, TrackKind::SendA | TrackKind::SendB | TrackKind::Master)
}

/// A bus's or the master's gain this block: its fader, or nothing when it
/// is muted. A strip with no handle attached passes at unity: the audio has
/// to go somewhere, and silence would be a worse default than loud.
///
/// Read once a block and applied flat, the way a track's fader is.
fn strip_gain(handle: Option<&TrackHandle>) -> f32 {
    match handle {
        Some(h) if h.config.is_muted() => 0.0,
        Some(h) => h.config.get_volume(),
        None => 1.0,
    }
}

/// Whether a strip's fader passes signal this block.
///
/// Solo is a statement about the tracks, not about the mix bus: a soloed
/// track still wants its reverb, and a master that solo could silence would
/// make the whole feature a mute button. So the buses and the master answer
/// to mute alone.
fn is_audible(kind: TrackKind, muted: bool, soloed: bool, any_solo: bool) -> bool {
    if muted {
        return false;
    }
    is_bus(kind) || !any_solo || soloed
}


/// Return a send bus into the master: its return level, its meter, and the
/// sum. Its inserts have already run — see [`inserts::run_bus`].
///
/// Skipped whole when nothing was sent to it and it has no effects in it. An
/// empty bus that still ran would add `+0.0` to every sample of the master —
/// harmless arithmetically, but it is the difference between "a session with
/// no sends renders exactly as it did before sends existed" being a
/// guarantee and being a claim about floating-point zero.
fn return_bus(bus: &mut BusStrip, master_l: &mut [f32], master_r: &mut [f32], vu_release: f32) {
    if !bus.fed && bus.chain.is_empty() {
        if let Some(handle) = &bus.handle {
            handle.vu.publish(0.0, 0.0, vu_release);
        }
        return;
    }

    let frames = master_l.len();

    let gain = bus.return_gain();
    let mut peak_l = 0.0f32;
    let mut peak_r = 0.0f32;
    for i in 0..frames {
        let l = bus.buf_l[i] * gain;
        let r = bus.buf_r[i] * gain;
        peak_l = peak_l.max(l.abs());
        peak_r = peak_r.max(r.abs());
        master_l[i] += l;
        master_r[i] += r;
    }

    // The bus meter reads after its own chain and its return level, which is
    // the level it actually contributes to the mix.
    if let Some(handle) = &bus.handle {
        handle.vu.publish(peak_l, peak_r, vu_release);
    }
}

/// Commit a recording buffer into a clip and send snapshot to UI.
fn commit_recording(track: &mut AudioTrack, end_tick: i64, clip_tx: &Sender<ClipSnapshot>, bars: &TempoMap) {
    if let Some(clip) = track.record_buf.commit(end_tick, bars) {
        let idx = track.clips.len();
        tracing::debug!(
            "rec commit track={}: {} events, ticks {}..{}",
            track.id, clip.events.len(), clip.start_tick, clip.end_tick()
        );
        let snapshot = ClipSnapshot::from_clip(track.id, idx, &clip);
        track.clips.push(clip);
        let _ = clip_tx.send(snapshot);
    }
}

/// Which live MIDI messages reach a plugin.
///
/// Channel pressure is here because instruments route it: the Prophet-6 has
/// an aftertouch section with six destinations and an amount that reads as
/// bipolar, and every one of its 500 factory programs stores a setting for
/// it. It is a two-byte message, so `raw[2]` is whatever the parser left
/// there and a plugin reads the pressure from `data1`, as the MIDI
/// specification puts it.
///
/// The oldest arrival stamp the recorder will believe, in microseconds.
/// Two blocks at the largest common buffer size (2048 frames at 44.1k is
/// about 46ms) plus headroom. A stamp older than this is not a note that
/// waited — it is a clock from another domain, a stale ring, or a hand-built
/// message, and the honest fallback is the block edge, exactly as before.
const MAX_EVENT_AGE_MICROS: u64 = 120_000;

/// How many ticks into the past an event actually happened, from its
/// arrival stamp. Zero whenever the stamp is missing or unbelievable, which
/// makes the correction strictly opt-in: only messages stamped by the
/// receipt site move off the block edge.
fn event_age_ticks(
    received_micros: Option<u64>,
    drain_micros: u64,
    ticks_per_sample: f64,
    sample_rate: u32,
) -> i64 {
    let Some(stamp) = received_micros else { return 0 };
    let age_micros = drain_micros.saturating_sub(stamp);
    if age_micros > MAX_EVENT_AGE_MICROS {
        return 0;
    }
    ticks_in_micros(age_micros, ticks_per_sample, sample_rate)
}

/// How many song ticks go by in `micros` of real time — the recorder's
/// arithmetic for walking an arrival stamp back to where it was played,
/// shared with the app's capture of what was played while not recording
/// (`phosphor_app::capture`) so the two place a note the same way.
#[must_use]
pub fn ticks_in_micros(micros: u64, ticks_per_sample: f64, sample_rate: u32) -> i64 {
    let frames = micros as f64 * sample_rate as f64 / 1_000_000.0;
    (frames * ticks_per_sample) as i64
}

/// The plugins' delay in song ticks: how far behind the song the player
/// heard the mix they kept time with. See [`compensation`].
#[must_use]
pub fn delay_ticks(frames: usize, ticks_per_sample: f64) -> i64 {
    (frames as f64 * ticks_per_sample).round() as i64
}

/// Polyphonic key pressure is *not* here, and that is the instruments rather
/// than an oversight — the Prophet-6 provides "monophonic (or 'channel')
/// aftertouch" and nothing in the rack has a per-key pressure destination.
/// `phosphor-midi` does not parse it into a variant of its own either.
pub fn midi_to_plugin_event(msg: &MidiMessage) -> Option<MidiEvent> {
    use phosphor_midi::message::MidiMessageType;
    match msg.message_type {
        MidiMessageType::NoteOn { .. }
        | MidiMessageType::NoteOff { .. }
        | MidiMessageType::ControlChange { .. }
        | MidiMessageType::PitchBend { .. }
        | MidiMessageType::ChannelPressure { .. } => Some(MidiEvent {
            sample_offset: 0,
            status: msg.raw[0],
            data1: msg.raw[1],
            data2: msg.raw[2],
        }),
        _ => None,
    }
}

pub fn mixer_command_channel() -> (Sender<MixerCommand>, Receiver<MixerCommand>) {
    crossbeam_channel::unbounded()
}

/// Create a channel for clip snapshots (audio → UI).
pub fn clip_snapshot_channel() -> (Sender<ClipSnapshot>, Receiver<ClipSnapshot>) {
    crossbeam_channel::unbounded()
}

mod audio_clips;
mod commands;
mod frozen;
mod groups;
mod mix;
mod inserts;
mod lfo;
pub mod playground;
mod sounding;
mod test_tone;
mod track_input;
mod track_record;
pub mod compensation;
pub use compensation::{Compensation, Latencies, TrackLatency};

#[cfg(test)]
use commands::{command_cost, COMMAND_BUDGET, HEAVY_COMMAND, MAX_RANGE_PADS, PADS_PER_HEAVY};

mod midi_stage;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod retire_tests;
#[cfg(test)]
mod tests_jump;
#[cfg(test)]
mod tests_audio;
#[cfg(test)]
mod compensation_tests;
#[cfg(test)]
mod tests_follow;
#[cfg(test)]
mod tests_chordulator;
#[cfg(test)]
mod tests_chance;
#[cfg(test)]
mod tests_sounding;
#[cfg(test)]
mod tests_lfo;
