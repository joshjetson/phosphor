//! The controls, in the units a session stores: decibels, percent, bits,
//! hertz, and positions in a list for the switches.

use super::super::tape::NaturalParam;
use super::shapes::Mode;

// In the front panel's reading order — the sound, then the drive, the
// crush and the output, each box's knobs before its switches.
pub const PARAM_SOUND: usize = 0;
pub const PARAM_DRIVE: usize = 1;
pub const PARAM_BIAS: usize = 2;
pub const PARAM_TONE: usize = 3;
pub const PARAM_MODE: usize = 4;
pub const PARAM_AUTO: usize = 5;
pub const PARAM_BITS: usize = 6;
pub const PARAM_RATE: usize = 7;
pub const PARAM_MIX: usize = 8;
pub const PARAM_OUTPUT: usize = 9;

/// How many controls the saturator has.
pub const PARAM_COUNT: usize = 10;

/// The crush's two ends: at the top of each travel it is out of the way.
pub const BITS_OFF: f32 = 24.0;
pub const RATE_OFF_HZ: f32 = 48_000.0;

/// The table every other view of the parameters is generated from.
///
/// **The defaults are a tube, 6 dB in, at the loudness it went in at** —
/// heard at once, never louder for it, and the first sound in the list.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "sound", unit: "", min: 0.0, max: (super::sounds::SOUNDS.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "drive", unit: "dB", min: 0.0, max: 36.0, default: 6.0 },
    NaturalParam { name: "bias", unit: "%", min: 0.0, max: 100.0, default: 0.0 },
    NaturalParam { name: "tone", unit: "dB", min: -6.0, max: 6.0, default: 0.0 },
    NaturalParam { name: "mode", unit: "", min: 0.0, max: (Mode::ALL.len() - 1) as f32, default: 1.0 },
    NaturalParam { name: "auto", unit: "", min: 0.0, max: 1.0, default: 1.0 },
    NaturalParam { name: "bits", unit: "bit", min: 1.0, max: BITS_OFF, default: BITS_OFF },
    NaturalParam { name: "rate", unit: "Hz", min: 200.0, max: RATE_OFF_HZ, default: RATE_OFF_HZ },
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

fn at(params: &[f32], index: usize) -> f32 {
    params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0)
}

#[must_use]
pub fn mode_of(params: &[f32]) -> Mode {
    Mode::ALL[(at(params, PARAM_MODE).round().max(0.0) as usize).min(Mode::ALL.len() - 1)]
}

/// Whether the output follows the drive down, so louder is never what the
/// drive does.
#[must_use]
pub fn auto_on(params: &[f32]) -> bool {
    at(params, PARAM_AUTO) >= 0.5
}

/// The crush's word length, or `None` with it at the top of its travel.
#[must_use]
pub fn bits_of(params: &[f32]) -> Option<f32> {
    Some(at(params, PARAM_BITS)).filter(|&b| b < BITS_OFF)
}

/// The crush's sample rate, or `None` with it at the top of its travel.
#[must_use]
pub fn rate_of(params: &[f32]) -> Option<f32> {
    Some(at(params, PARAM_RATE)).filter(|&r| r < RATE_OFF_HZ)
}

/// What a switch or list reads at `value`, or `None` for a control that is
/// a number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    let at = |count: usize| (value.round().max(0.0) as usize).min(count - 1);
    Some(match index {
        PARAM_SOUND => super::sounds::SOUNDS[at(super::sounds::SOUNDS.len())].name,
        PARAM_MODE => Mode::LABELS[at(Mode::ALL.len())],
        PARAM_AUTO => ["off", "on"][at(2)],
        _ => return None,
    })
}

/// Whether a control does anything at these settings: every one always
/// does — the output trims on top of the automatic gain, and the crush's
/// two halves work alone or together.
#[must_use]
pub fn uses(_params: &[f32], index: usize) -> bool {
    index < PARAM_COUNT
}
