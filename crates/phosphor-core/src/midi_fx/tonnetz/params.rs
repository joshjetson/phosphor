//! The Tonnetz's knobs: their table, their numbers, and the words the
//! panel reads them in.

use super::colour::Colour;
use super::walk;
use crate::fx::FxParamInfo;

/// Panel words for the mode knob. A device saved before the layers came
/// holds 0 and plays as it always did.
pub const TONNETZ_MODE_LABELS: [&str; 4] = ["simple", "layers", "pads", "grid"];

/// Panel words for the bass knob.
pub const BASS_LABELS: [&str; 3] = ["off", "root", "lowest"];

/// Panel words for the keys knob: the grid's one chord at a time, or
/// every key held sounding its own.
pub const KEYS_LABELS: [&str; 2] = ["one", "stack"];

/// The 24 chords the start knob steps through, each spelled the way its
/// key signature writes it.
pub const TRIAD_LABELS: [&str; 24] = [
    "C", "Cm", "Db", "C#m", "D", "Dm", "Eb", "Ebm", "E", "Em", "F", "Fm", "F#", "F#m", "G", "Gm", "Ab", "G#m",
    "A", "Am", "Bb", "Bbm", "B", "Bm",
];

pub const TONNETZ_MODE_PARAM: usize = 0;
pub const TONNETZ_SPLIT_PARAM: usize = 1;
pub const TONNETZ_START_PARAM: usize = 2;
pub const TONNETZ_LOW_PARAM: usize = 3;
pub const TONNETZ_HIGH_PARAM: usize = 4;
pub const TONNETZ_VOICING_PARAM: usize = 5;
pub const TONNETZ_BASS_PARAM: usize = 6;
/// The chord knob, once the 7ths knob: its positions are
/// [`super::colour::Colour::KNOB`]'s.
pub const TONNETZ_CHORD_PARAM: usize = 7;
pub const TONNETZ_LATCH_PARAM: usize = 8;
pub const TONNETZ_TRAIL_PARAM: usize = 9;
pub const TONNETZ_PADS_PARAM: usize = 10;
pub const TONNETZ_FIRST_PARAM: usize = 11;
pub const TONNETZ_KEYS_PARAM: usize = 12;

/// The Tonnetz's parameter table, exported for the panel. New knobs go on
/// the end, so a session saved with fewer opens with the rest at their
/// defaults.
pub const TONNETZ_PARAMS: [FxParamInfo; 13] = [
    // New devices play the layers; 0 is the simple layout older sessions
    // saved.
    FxParamInfo { name: "mode", unit: "", min: 0.0, max: 3.0, default: 1.0 },
    // The chordulator's split, range and default alike.
    FxParamInfo { name: "split", unit: "", min: 24.0, max: 96.0, default: 60.0 },
    // A triad index: root × 2, plus one for minor.
    FxParamInfo { name: "start", unit: "", min: 0.0, max: 23.0, default: 0.0 },
    // F3 to F5: low triads below F3 turn to mud, and two octaves leave the
    // voices room to move.
    FxParamInfo { name: "low", unit: "", min: 24.0, max: 96.0, default: 53.0 },
    FxParamInfo { name: "high", unit: "", min: 36.0, max: 108.0, default: 77.0 },
    // The chord device's words: 0 = close, 1 = drop2.
    FxParamInfo { name: "voicing", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    FxParamInfo { name: "bass", unit: "", min: 0.0, max: 2.0, default: 0.0 },
    // The colour every chord sounds in. Its first two positions are the
    // old 7ths knob's off and on, so a session that saved one plays as it
    // did.
    FxParamInfo { name: "chord", unit: "", min: 0.0, max: (Colour::KNOB.len() - 1) as f32, default: 0.0 },
    FxParamInfo { name: "latch", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    FxParamInfo { name: "trail", unit: "", min: 0.0, max: walk::MAX_TRAIL as f32, default: 4.0 },
    // The pad layout, the Launchpad's by default.
    FxParamInfo { name: "pads", unit: "", min: 0.0, max: 3.0, default: 3.0 },
    // The bottom-left pad's note: C2, where pad controllers start.
    FxParamInfo { name: "first", unit: "", min: 0.0, max: 127.0, default: 36.0 },
    // The grid's keys: one chord at a time, as most chord-trigger players
    // play, or stack.
    FxParamInfo { name: "keys", unit: "", min: 0.0, max: 1.0, default: 0.0 },
];

/// The narrowest range every voicing fits in: a drop2 seventh spans
/// nineteen semitones.
pub const MIN_RANGE: u8 = 19;
