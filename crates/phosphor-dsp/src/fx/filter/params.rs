//! The controls, in the units a session stores: hertz, percent, decibels,
//! octaves, milliseconds, degrees, and positions in a list for the
//! switches.

use super::super::tape::NaturalParam;
use crate::synth::Wave;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::DIVISIONS;

// In the front panel's reading order — the sound, then the filter, the LFO,
// the envelope and the output, each box's knobs before its switches — so j
// and k walk the panel the way the eye does.
pub const PARAM_SOUND: usize = 0;
pub const PARAM_CUTOFF: usize = 1;
pub const PARAM_RESONANCE: usize = 2;
pub const PARAM_DRIVE: usize = 3;
pub const PARAM_TYPE: usize = 4;
pub const PARAM_LFO_AMOUNT: usize = 5;
pub const PARAM_RATE: usize = 6;
pub const PARAM_PHASE: usize = 7;
pub const PARAM_WAVE: usize = 8;
pub const PARAM_SYNC: usize = 9;
pub const PARAM_DIVISION: usize = 10;
pub const PARAM_ENV_AMOUNT: usize = 11;
pub const PARAM_ATTACK: usize = 12;
pub const PARAM_RELEASE: usize = 13;
pub const PARAM_MIX: usize = 14;
pub const PARAM_OUTPUT: usize = 15;

/// How many controls the filter has.
pub const PARAM_COUNT: usize = 16;

/// The types, in the order of the panel's selector: the wavetable voice's
/// own, up to its combs and formants, which are an instrument's and not a
/// mix tool's.
pub const TYPES: [Kind; 9] = [
    Kind::Lp12,
    Kind::Lp24,
    Kind::Ladder,
    Kind::Hp12,
    Kind::Hp24,
    Kind::Bp12,
    Kind::Bp24,
    Kind::Notch,
    Kind::Peak,
];

/// The LFO's shapes, in the order of the panel's selector: the house LFO
/// shapes, sample and hold on its golden-ratio walk.
pub const WAVES: [Wave; 6] = [Wave::Sine, Wave::Triangle, Wave::SawUp, Wave::SawDown, Wave::Square, Wave::SampleHold];
pub const WAVE_LABELS: [&str; 6] = ["sine", "triangle", "saw up", "saw down", "square", "s&h"];

/// The cutoff's range: the audible band.
pub const CUTOFF_MIN_HZ: f32 = 20.0;
pub const CUTOFF_MAX_HZ: f32 = 20_000.0;

/// The type a new filter opens on: a 24 dB low-pass, what "a filter" means
/// to most people.
const TYPE_DEFAULT: f32 = 1.0;
/// The division a synced LFO starts on: a quarter note.
const DIVISION_DEFAULT: f32 = crate::wavetable::lfo::DEFAULT_DIVISION as f32;

/// The table every other view of the parameters is generated from.
///
/// **The defaults are an open filter.** A 24 dB low-pass at 20 kHz with no
/// resonance and nothing moving it: putting one on a track must not dull
/// it, and the first thing a player does is pull the cutoff down until
/// they hear it. Every name fits the six columns a ring gives it.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "sound", unit: "", min: 0.0, max: (super::sounds::SOUNDS.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "cutoff", unit: "Hz", min: CUTOFF_MIN_HZ, max: CUTOFF_MAX_HZ, default: CUTOFF_MAX_HZ },
    NaturalParam { name: "res", unit: "%", min: 0.0, max: 100.0, default: 0.0 },
    NaturalParam { name: "drive", unit: "dB", min: 0.0, max: 24.0, default: 0.0 },
    NaturalParam { name: "type", unit: "", min: 0.0, max: (TYPES.len() - 1) as f32, default: TYPE_DEFAULT },
    NaturalParam { name: "lfo", unit: "oct", min: 0.0, max: 4.0, default: 0.0 },
    NaturalParam { name: "rate", unit: "Hz", min: 0.02, max: 20.0, default: 1.0 },
    NaturalParam { name: "phase", unit: "\u{b0}", min: 0.0, max: 180.0, default: 0.0 },
    NaturalParam { name: "wave", unit: "", min: 0.0, max: (WAVES.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "sync", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "div", unit: "", min: 0.0, max: (DIVISIONS.len() - 1) as f32, default: DIVISION_DEFAULT },
    NaturalParam { name: "env", unit: "oct", min: -8.0, max: 8.0, default: 0.0 },
    NaturalParam { name: "attack", unit: "ms", min: 0.1, max: 100.0, default: 5.0 },
    NaturalParam { name: "releas", unit: "ms", min: 10.0, max: 2_000.0, default: 150.0 },
    NaturalParam { name: "mix", unit: "%", min: 0.0, max: 100.0, default: 100.0 },
    NaturalParam { name: "output", unit: "dB", min: -24.0, max: 24.0, default: 0.0 },
];

/// What control `index` is, or `None` past the end of the space.
#[must_use]
pub fn natural_param(index: usize) -> Option<NaturalParam> {
    PARAMS.get(index).copied()
}

/// The factory settings as a flat natural-unit vector.
#[must_use]
pub fn default_natural_params() -> [f32; PARAM_COUNT] {
    PARAMS.map(|p| p.default)
}

/// A switch or a list's position, from its stored value.
fn position(params: &[f32], index: usize, count: usize) -> usize {
    let value = params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0);
    (value.round().max(0.0) as usize).min(count - 1)
}

#[must_use]
pub fn kind_of(params: &[f32]) -> Kind {
    TYPES[position(params, PARAM_TYPE, TYPES.len())]
}

#[must_use]
pub fn wave_of(params: &[f32]) -> Wave {
    WAVES[position(params, PARAM_WAVE, WAVES.len())]
}

/// Whether the LFO follows the song's tempo.
#[must_use]
pub fn is_synced(params: &[f32]) -> bool {
    position(params, PARAM_SYNC, 2) == 1
}

/// The synced division's place in [`DIVISIONS`].
#[must_use]
pub fn division_of(params: &[f32]) -> usize {
    position(params, PARAM_DIVISION, DIVISIONS.len())
}

/// What a switch or list reads at `value`, or `None` for a control that is
/// a number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    let at = |count: usize| (value.round().max(0.0) as usize).min(count - 1);
    Some(match index {
        PARAM_SOUND => super::sounds::SOUNDS[at(super::sounds::SOUNDS.len())].name,
        PARAM_TYPE => Kind::LABELS[at(TYPES.len())],
        PARAM_WAVE => WAVE_LABELS[at(WAVES.len())],
        PARAM_SYNC => ["off", "on"][at(2)],
        PARAM_DIVISION => DIVISIONS[at(DIVISIONS.len())].0,
        _ => return None,
    })
}

/// Whether a control does anything at these settings: the free rate while
/// the LFO follows the tempo, and the division while it does not, are the
/// two halves of one clock. The panel greys what this refuses and the keys
/// refuse to move it.
#[must_use]
pub fn uses(params: &[f32], index: usize) -> bool {
    match index {
        PARAM_RATE => !is_synced(params),
        PARAM_DIVISION => is_synced(params),
        _ => index < PARAM_COUNT,
    }
}
