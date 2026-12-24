//! The MIDI-effect layer: what transforms notes before an instrument hears
//! them.
//!
//! Nothing in here makes a sound and nothing in here touches audio. A MIDI
//! effect is handed the track's assembled event list for one block — live
//! playing, pattern steps and clip playback alike — and writes a new list.
//! A chord device turns one key into five; an arpeggiator turns a held
//! chord into a run of short notes. The instrument renders whatever comes
//! out, and the recorder taps the stream *upstream* of this layer, so what
//! lands in a clip is always what the player actually played. Change the
//! device tomorrow and yesterday's take plays through the new sound — the
//! whole reason this is a playback transform and not a capture one.
//!
//! The rules match the audio insert layer's, because they are the same
//! rules: nothing allocates while audio is running (output buffers are
//! pre-sized and never grow), parameters live in natural units, and a
//! bypassed slot passes events through untouched by control flow, not by
//! transforming them into themselves.

use phosphor_plugin::MidiEvent;

use crate::fx::FxParamInfo;

mod arp;
mod book;
mod chord;
mod chordulator;
mod follow;
mod hand_keys;
pub mod tonnetz;

pub use hand_keys::{HandKeys, HandKeysCell};
pub use tonnetz::Tonnetz;
pub use arp::{Arpeggiator, ARP_PARAMS, RATE_LABELS, STYLE_LABELS};
pub use chordulator::{
    Chordulator, Heard, CATCH_MS, CHORDULATOR_FIT_PARAM, CHORDULATOR_PARAMS, CHORDULATOR_SPLIT_PARAM, FIT_LABELS, HOLD_LABELS, LEFT_LABELS,
};
pub use follow::{Follow, Follower};
pub use chord::{factory_progression, ChordDevice, UserChord, CHORD_KEY_PARAM, CHORD_PARAMS, KEY_LABELS, LEARNED_QUALITY, COLOR_LABELS, MAX_USER_CHORDS, MODE_LABELS, NOTE_NAMES, PROG_LABELS, QUALITIES, SCALE_LABELS, VOICING_LABELS};

/// How many MIDI effects one track holds: one of each, in the canonical
/// chain — a chord device feeding the chordulator, the Tonnetz, then an
/// arpeggiator.
pub const MAX_MIDI_FX_SLOTS: usize = 4;

/// A one-off instruction from a MIDI effect's panel: play state, not a
/// setting, so nothing is saved and nothing is undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiFxCue {
    /// Stop what is sounding — a latched chord.
    Silence,
    /// Back to where the device starts: the Tonnetz's start chord.
    Home,
}

/// How many events the layer's scratch buffer holds. An arpeggiator over a
/// ten-finger chord at a fast rate multiplies the input; this is far past
/// anything musical, and the chain truncates honestly rather than growing
/// on the audio thread.
pub const MIDI_FX_EVENT_CAPACITY: usize = 1024;

/// The most events one block can hold, as a bitset in words: which ones a
/// look-ahead took before their turn.
const SEEN_WORDS: usize = MIDI_FX_EVENT_CAPACITY / 64;

/// [`CATCH_MS`] in samples: how far apart keys meant together may land.
fn catch_samples(sample_rate: f64) -> u64 {
    (CATCH_MS / 1000.0 * sample_rate).round() as u64
}

/// What a MIDI effect is told about the block it is about to transform.
#[derive(Clone, Copy)]
pub struct MidiFxContext<'a> {
    /// Samples per second.
    pub sample_rate: f32,
    /// The transport's tempo, read once for this block.
    pub tempo_bpm: f64,
    /// Whether the transport is rolling.
    pub playing: bool,
    /// Frames in this block.
    pub num_frames: u32,
    /// The tick the block starts on when the transport is rolling. An
    /// arpeggiator locks its grid to this; stopped, it free-runs on its own
    /// sample clock and this is meaningless.
    pub block_start_tick: i64,
    /// Ticks per sample at this block's tempo.
    pub ticks_per_sample: f64,
    /// The song's chord track. A chord device set to take its key from it
    /// reads the chord under each note it plays; nothing else does.
    pub chords: &'a crate::chord_map::ChordMap,
    /// The song tick the block's first sample stands for — the playback
    /// window's start, which after a loop wrap is the loop's start.
    pub first_tick: i64,
    /// Where in this block one of the track's clips begins, if one does: a
    /// device whose state carries from note to note — the Tonnetz's walk —
    /// starts again there, so a clip sounds the same wherever it is heard
    /// from and however it is printed.
    pub clip_start: Option<u32>,
}

impl MidiFxContext<'_> {
    /// The chord-track chord in force at sample `offset` of this block.
    #[must_use]
    pub fn chord_at(&self, offset: u32) -> Option<crate::chord_map::ChordTones> {
        if self.chords.nothing_to_follow() {
            return None;
        }
        let tick = crate::pattern::tick_at_offset(self.first_tick, self.ticks_per_sample, offset);
        self.chords.at(tick).copied()
    }
}

impl MidiFxContext<'static> {
    /// A stopped-transport context, for tests and offline rendering.
    #[must_use]
    pub fn bare(sample_rate: f32, num_frames: u32) -> Self {
        Self {
            sample_rate,
            tempo_bpm: 120.0,
            playing: false,
            num_frames,
            block_start_tick: 0,
            ticks_per_sample: 0.0,
            chords: &crate::chord_map::NO_CHORDS,
            first_tick: 0,
            clip_start: None,
        }
    }
}

/// A MIDI effect in a pre-instrument slot.
///
/// Deliberately not [`crate::fx::Effect`]: an audio effect rewrites sample
/// buffers in place and has no notion of a note; this one reads an event
/// list and writes another, and its whole job is notes. Sharing a trait
/// would give every equalizer a note-off book it does not keep.
///
/// **Real-time contract.** `process`, `reset` and `flush` run on the audio
/// thread: no allocation, no locks, no logging. `out` arrives with
/// capacity; push past it and the push is the allocation this layer
/// forbids, so effects check [`Vec::capacity`] and drop late events instead.
pub trait MidiEffect: Send {
    /// The stable name this effect is stored under in a session file.
    fn name(&self) -> &'static str;

    /// Build everything. Called once, off the audio thread, before the
    /// effect reaches a slot.
    fn init(&mut self, sample_rate: f64, max_block: usize);

    /// Transform one block. `input` is the track's assembled, sorted event
    /// list; the effect pushes its whole output — including anything it
    /// passes through unchanged — into `out`, which arrives empty.
    fn process(&mut self, input: &[MidiEvent], out: &mut Vec<MidiEvent>, ctx: &MidiFxContext);

    /// Note-offs for everything this effect is currently sounding, pushed
    /// into `out`. Called when the slot is bypassed or removed, so a
    /// generated chord does not hang under an instrument that never gets
    /// the off. Real-time.
    fn flush(&mut self, out: &mut Vec<MidiEvent>);

    /// Drop all state silently: held keys, latch, pattern position. The
    /// panic path — the instruments are being silenced anyway, so no offs
    /// are owed. Real-time.
    fn reset(&mut self);

    fn parameter_count(&self) -> usize;

    /// What parameter `index` is, or `None` if there is no such parameter.
    fn parameter_info(&self, index: usize) -> Option<FxParamInfo>;

    /// The current value of a parameter, in its natural unit.
    fn get_parameter(&self, index: usize) -> f32;

    /// Set a parameter, in its natural unit. Out-of-range values are the
    /// effect's to clamp; an unknown index is ignored.
    fn set_parameter(&mut self, index: usize, value: f32);

    /// Hand the effect a user progression, for effects that hold one. A
    /// default no-op, because most effects have no notion of a chord list.
    /// Real-time: the effect copies into storage it already owns.
    fn set_progression(&mut self, _chords: &[chord::UserChord]) {}

    /// The chord a left-hand device hears the player holding, packed for
    /// the panel (see [`Heard::to_bits`]); zero for no chord, and from
    /// every effect that listens to no left hand. Real-time.
    fn left_hand(&self) -> u32 {
        0
    }

    /// The keys around that chord, for the panel's keyboard (see
    /// [`HandKeys`]); empty from every effect that listens to no left hand.
    /// Real-time.
    fn hand_keys(&self) -> HandKeys {
        HandKeys::default()
    }

    /// Where a walking device's chord is and has been, packed for the
    /// panel (see [`tonnetz::walk::Walk::to_bits`]); zero from every effect
    /// that does not walk. Real-time.
    fn walk_word(&self) -> u64 {
        0
    }

    /// Take a cue from the panel, to act on at the start of the next
    /// block: the offs it owes then go out through the chain, so a device
    /// after this one — an arp holding these notes in its pool — hears
    /// them. A default no-op: most effects have nothing to stop or go back
    /// to. Real-time.
    fn cue(&mut self, _cue: MidiFxCue) {}
}

/// One slot: an effect and its bypass.
pub struct MidiFxSlot {
    pub fx: Box<dyn MidiEffect>,
    pub bypassed: bool,
}

/// Build a MIDI effect by its stable session name.
#[must_use]
pub fn build_midi_fx(name: &str) -> Option<Box<dyn MidiEffect>> {
    match name {
        "arp" => Some(Box::new(Arpeggiator::new())),
        "chord" => Some(Box::new(ChordDevice::new())),
        "chordulator" => Some(Box::new(Chordulator::new())),
        "tonnetz" => Some(Box::new(Tonnetz::new())),
        _ => None,
    }
}
