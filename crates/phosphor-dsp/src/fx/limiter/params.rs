//! The controls, in the units a session stores, and the delay the limiter
//! adds — worked out from the rate alone, because no control moves it.

use super::super::tape::NaturalParam;
use super::styles::STYLES;

// In the front panel's reading order: the style in the title, then the
// drive, the line, how it lets go, and the clipper.
pub const PARAM_STYLE: usize = 0;
pub const PARAM_GAIN: usize = 1;
pub const PARAM_CEILING: usize = 2;
pub const PARAM_RELEASE: usize = 3;
pub const PARAM_CLIP: usize = 4;

/// How many controls the limiter has.
pub const PARAM_COUNT: usize = 5;

/// The most drive the gain knob gives: 24 dB, as far as any mastering
/// limiter's input gain goes before it is a distortion box.
pub const GAIN_MAX_DB: f32 = 24.0;
/// The lowest ceiling: −30 dBTP, low enough for a quiet send or a stem.
pub const CEILING_MIN_DB: f32 = -30.0;
/// The ceiling a new limiter holds: −1 dBTP, the line EBU R 128 and every
/// streaming service ask a master to keep under, and the master's own
/// safety line, so the two never both act (see [`super::Limiter`]).
pub const CEILING_DEFAULT_DB: f32 = -1.0;
/// The most of a peak the clipper may shave before the limiter takes the
/// rest.
pub const CLIP_MAX_DB: f32 = 6.0;

/// The table every other view of the parameters is generated from. Every
/// name fits the six columns a panel row gives it.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "style", unit: "", min: 0.0, max: (STYLES.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "gain", unit: "dB", min: 0.0, max: GAIN_MAX_DB, default: 0.0 },
    NaturalParam { name: "ceil", unit: "dBTP", min: CEILING_MIN_DB, max: 0.0, default: CEILING_DEFAULT_DB },
    NaturalParam { name: "releas", unit: "ms", min: 10.0, max: 1000.0, default: STYLES[0].release_ms },
    NaturalParam { name: "clip", unit: "dB", min: 0.0, max: CLIP_MAX_DB, default: 0.0 },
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

/// What a switch reads at `value`, or `None` for a control that is a
/// number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    (index == PARAM_STYLE).then(|| STYLES[style_index(value)].name)
}

/// The style a stored value names.
#[must_use]
pub fn style_index(value: f32) -> usize {
    (value.round().max(0.0) as usize).min(STYLES.len() - 1)
}

// ── The delay ──

/// Samples the detector reads behind the newest: half its long filter, the
/// sample its interval starts on (see `detect`).
pub(super) const DETECT_DELAY: usize = 64;
/// Samples either side of a peak's interval the gain is held down across.
/// The house meter's filter reaches six, so with the gain flat over all of
/// them the meter reading the output can never read over the line (see
/// `reduction`); sixteen also covers where the long filter's taps still
/// weigh, which measured, quarters the fastest style's worst overshoot on
/// an ideal reading (0.066 → 0.017 dB) for a fifth of a millisecond more
/// delay. Wider buys nothing more.
pub(super) const REACH: usize = 16;
/// The clip stage's way through, oversampled or not: half of each of its
/// linear-phase filters, up and down, at the base rate. Always in the path,
/// so turning the clipper on or off never moves the sound in time.
pub(super) const CLIP_DELAY: usize = crate::oversample::LINEAR_PAIR_DELAY;
/// The longest a style looks ahead, in seconds: the attack's whole ramp.
pub(super) const LOOK_MAX_SECONDS: f64 = 0.004;

/// Samples of look-ahead the slowest style takes at `sample_rate`.
#[must_use]
pub(super) fn look_max(sample_rate: f64) -> usize {
    seconds_to_samples(LOOK_MAX_SECONDS, sample_rate)
}

/// A time in whole samples at `sample_rate`, never under one.
#[must_use]
pub(super) fn seconds_to_samples(seconds: f64, sample_rate: f64) -> usize {
    ((seconds * sample_rate).round() as usize).max(1)
}

/// Session samples the limiter delays its sound at `sample_rate`, whatever
/// its controls say: the detector, the gain's reach either side of a peak,
/// the slowest style's look-ahead and the clip stage. A style that looks
/// ahead less waits out the rest, so no control ever moves the sound in time
/// and the mix never re-plans for one. About 6 ms at 44.1, 48 and 96 kHz.
#[must_use]
pub fn latency(sample_rate: f64) -> usize {
    DETECT_DELAY + REACH + look_max(valid_rate(sample_rate)) + CLIP_DELAY
}

/// A rate to build at: the one asked for, or 48 kHz for one that is not a
/// rate at all.
pub(super) fn valid_rate(sample_rate: f64) -> f64 {
    if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 }
}
