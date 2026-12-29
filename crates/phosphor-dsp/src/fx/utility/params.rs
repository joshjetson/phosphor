//! The controls, in the units a session stores: decibels, percent, hertz,
//! and positions in a list for the switches.

use super::super::tape::NaturalParam;

// In the front panel's reading order — the gain, the stereo image and the
// phase, each box's knobs before its switches.
pub const PARAM_GAIN: usize = 0;
pub const PARAM_PAN: usize = 1;
pub const PARAM_LAW: usize = 2;
pub const PARAM_WIDTH: usize = 3;
pub const PARAM_BASS_HZ: usize = 4;
pub const PARAM_BASS_MONO: usize = 5;
pub const PARAM_CHANNELS: usize = 6;
pub const PARAM_INVERT_LEFT: usize = 7;
pub const PARAM_INVERT_RIGHT: usize = 8;
pub const PARAM_DC: usize = 9;

/// How many controls the utility has.
pub const PARAM_COUNT: usize = 10;

/// How a pan moves the two channels: every law leaves the centre exactly
/// where it was, so an unpanned utility is a wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Law {
    /// The far side turned down, the near one left alone: Live's Utility.
    Balance,
    /// Equal power, centre 0 dB and the ends +3 dB: the track's own pan.
    EqualPower,
    /// Linear, centre 0 dB and the ends +6 dB: the law of the older desks.
    Linear,
}

impl Law {
    pub const ALL: [Self; 3] = [Self::Balance, Self::EqualPower, Self::Linear];
    pub const LABELS: [&'static str; 3] = ["balance", "-3 dB", "-6 dB"];
}

/// Which input reaches which output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channels {
    Stereo,
    /// The left channel on both sides.
    Left,
    /// The right channel on both sides.
    Right,
    /// Left and right traded.
    Swap,
}

impl Channels {
    pub const ALL: [Self; 4] = [Self::Stereo, Self::Left, Self::Right, Self::Swap];
    pub const LABELS: [&'static str; 4] = ["stereo", "left", "right", "swap"];
}

/// The table every other view of the parameters is generated from. Every
/// default is its stage's identity, so a new utility changes not one bit.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "gain", unit: "dB", min: -36.0, max: 36.0, default: 0.0 },
    NaturalParam { name: "pan", unit: "%", min: -100.0, max: 100.0, default: 0.0 },
    NaturalParam { name: "law", unit: "", min: 0.0, max: (Law::ALL.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "width", unit: "%", min: 0.0, max: 200.0, default: 100.0 },
    NaturalParam { name: "bass", unit: "Hz", min: 50.0, max: 500.0, default: 120.0 },
    NaturalParam { name: "mono", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "chans", unit: "", min: 0.0, max: (Channels::ALL.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "inv l", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "inv r", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "dc", unit: "", min: 0.0, max: 1.0, default: 0.0 },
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

fn position(params: &[f32], index: usize, count: usize) -> usize {
    let value = params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0);
    (value.round().max(0.0) as usize).min(count - 1)
}

#[must_use]
pub fn law_of(params: &[f32]) -> Law {
    Law::ALL[position(params, PARAM_LAW, Law::ALL.len())]
}

#[must_use]
pub fn channels_of(params: &[f32]) -> Channels {
    Channels::ALL[position(params, PARAM_CHANNELS, Channels::ALL.len())]
}

/// Whether a two-way switch is on.
#[must_use]
pub fn is_on(params: &[f32], index: usize) -> bool {
    position(params, index, 2) == 1
}

/// What a switch or list reads at `value`, or `None` for a control that is
/// a number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    let at = |count: usize| (value.round().max(0.0) as usize).min(count - 1);
    Some(match index {
        PARAM_LAW => Law::LABELS[at(Law::ALL.len())],
        PARAM_CHANNELS => Channels::LABELS[at(Channels::ALL.len())],
        PARAM_BASS_MONO | PARAM_DC => ["off", "on"][at(2)],
        PARAM_INVERT_LEFT | PARAM_INVERT_RIGHT => ["normal", "invert"][at(2)],
        _ => return None,
    })
}

/// Whether a control does anything at these settings: the bass corner
/// only with bass mono on. (The law can be chosen with the pan centred,
/// ready for the pan to move.)
#[must_use]
pub fn uses(params: &[f32], index: usize) -> bool {
    match index {
        PARAM_BASS_HZ => is_on(params, PARAM_BASS_MONO),
        _ => index < PARAM_COUNT,
    }
}

/// The two channels' gains a pan of `pan` (−1 to 1) asks under `law`:
/// exactly one each at the centre, whatever the law. The equal-power law
/// is the track pan's own (`phosphor_core::fx::pan_gains`, out of this
/// crate's reach); a test where both are in reach holds them together.
#[must_use]
pub fn pan_gains(pan: f64, law: Law) -> (f64, f64) {
    let pan = pan.clamp(-1.0, 1.0);
    if pan == 0.0 {
        return (1.0, 1.0);
    }
    match law {
        Law::Balance => ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0)),
        Law::EqualPower => {
            let theta = (pan + 1.0) * std::f64::consts::FRAC_PI_4;
            (std::f64::consts::SQRT_2 * theta.cos(), std::f64::consts::SQRT_2 * theta.sin())
        }
        Law::Linear => (1.0 - pan, 1.0 + pan),
    }
}
