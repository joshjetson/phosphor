//! The controls, in the units a session stores: milliseconds, percent,
//! hertz, decibels, and positions in a list for the switches.

use super::super::tape::NaturalParam;
use crate::wavetable::lfo::DIVISIONS;

// In the front panel's reading order — the sound, then line A, line B, the
// sweep, the routing and the output, each section's knobs before its
// switches — so j and k walk the panel the way the eye does.
pub const PARAM_SOUND: usize = 0;
pub const PARAM_DELAY_A: usize = 1;
pub const PARAM_DEPTH_A: usize = 2;
pub const PARAM_PHASE_A: usize = 3;
pub const PARAM_DELAY_B: usize = 4;
pub const PARAM_DEPTH_B: usize = 5;
pub const PARAM_PHASE_B: usize = 6;
pub const PARAM_SWEEP_B: usize = 7;
pub const PARAM_RATE: usize = 8;
pub const PARAM_WAVE: usize = 9;
pub const PARAM_SYNC: usize = 10;
pub const PARAM_DIVISION: usize = 11;
pub const PARAM_FEEDBACK: usize = 12;
pub const PARAM_BALANCE: usize = 13;
pub const PARAM_SPREAD: usize = 14;
pub const PARAM_ROUTE: usize = 15;
pub const PARAM_MIX: usize = 16;
pub const PARAM_INPUT_DB: usize = 17;
pub const PARAM_OUTPUT_DB: usize = 18;

/// How many controls the time processor has.
pub const PARAM_COUNT: usize = 19;

/// The delay range of each line, in milliseconds.
pub const SHORTEST_MS: f32 = 0.5;
pub const LONGEST_MS: f32 = 50.0;

/// The division a synced sweep starts on: a whole bar of 4/4.
const DIVISION_DEFAULT: usize = 3;

/// The table every other view of the parameters is generated from. The
/// defaults are a gentle stereo chorus, what most people reach for first.
/// Every name fits the six columns a panel row gives it before the value.
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "sound", unit: "", min: 0.0, max: (super::sounds::SOUNDS.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "delayA", unit: "ms", min: SHORTEST_MS, max: LONGEST_MS, default: 7.0 },
    NaturalParam { name: "depthA", unit: "%", min: 0.0, max: 100.0, default: 15.0 },
    NaturalParam { name: "phaseA", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "delayB", unit: "ms", min: SHORTEST_MS, max: LONGEST_MS, default: 11.0 },
    NaturalParam { name: "depthB", unit: "%", min: 0.0, max: 100.0, default: 15.0 },
    NaturalParam { name: "phaseB", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "sweepB", unit: "", min: 0.0, max: 1.0, default: 1.0 },
    NaturalParam { name: "rate", unit: "Hz", min: 0.02, max: 20.0, default: 0.35 },
    NaturalParam { name: "wave", unit: "", min: 0.0, max: (Wave::ALL.len() - 1) as f32, default: 1.0 },
    NaturalParam { name: "sync", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "div", unit: "", min: 0.0, max: (DIVISIONS.len() - 1) as f32, default: DIVISION_DEFAULT as f32 },
    NaturalParam { name: "feedbk", unit: "%", min: 0.0, max: 105.0, default: 0.0 },
    NaturalParam { name: "bal", unit: "%", min: -100.0, max: 100.0, default: 0.0 },
    NaturalParam { name: "spread", unit: "%", min: 0.0, max: 100.0, default: 100.0 },
    NaturalParam { name: "route", unit: "", min: 0.0, max: (Route::ALL.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "mix", unit: "%", min: 0.0, max: 100.0, default: 50.0 },
    NaturalParam { name: "input", unit: "dB", min: -18.0, max: 12.0, default: 0.0 },
    NaturalParam { name: "output", unit: "dB", min: -24.0, max: 12.0, default: 0.0 },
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

/// The modulator's shapes, in the order of the panel's selector: the
/// hardware's square, triangle and exponential, a sine, and the two ramps
/// that make a steady pitch shift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Triangle,
    Square,
    /// The triangle with the delay moving evenly in octaves rather than in
    /// milliseconds, so the notches of a flange sweep at an even pace.
    Exp,
    RampUp,
    RampDown,
}

impl Wave {
    pub const ALL: [Self; 6] = [Self::Sine, Self::Triangle, Self::Square, Self::Exp, Self::RampUp, Self::RampDown];
    pub const LABELS: [&'static str; 6] = ["sine", "triangle", "square", "exp", "ramp up", "ramp down"];
}

/// How the two lines are joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Left into A, right into B, each fed back from its own side.
    Parallel,
    /// The two lines one after the other: taps at A and at A + B.
    Series,
    /// Parallel, with each line fed back from the other's side.
    Cross,
}

impl Route {
    pub const ALL: [Self; 3] = [Self::Parallel, Self::Series, Self::Cross];
    pub const LABELS: [&'static str; 3] = ["parallel", "series", "cross"];
}

/// A switch or a list's position, from its stored value.
fn position(params: &[f32], index: usize, count: usize) -> usize {
    let value = params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0);
    (value.round().max(0.0) as usize).min(count - 1)
}

#[must_use]
pub fn wave_of(params: &[f32]) -> Wave {
    Wave::ALL[position(params, PARAM_WAVE, Wave::ALL.len())]
}

#[must_use]
pub fn route_of(params: &[f32]) -> Route {
    Route::ALL[position(params, PARAM_ROUTE, Route::ALL.len())]
}

/// Whether a two-way switch is on (its right-hand position).
#[must_use]
pub fn is_on(params: &[f32], index: usize) -> bool {
    position(params, index, 2) == 1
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
        PARAM_WAVE => Wave::LABELS[at(Wave::ALL.len())],
        PARAM_ROUTE => Route::LABELS[at(Route::ALL.len())],
        PARAM_DIVISION => DIVISIONS[at(DIVISIONS.len())].0,
        PARAM_SYNC => ["off", "on"][at(2)],
        PARAM_SWEEP_B => ["same", "invert"][at(2)],
        PARAM_PHASE_A | PARAM_PHASE_B => ["normal", "invert"][at(2)],
        _ => return None,
    })
}

/// Whether a control does anything at these settings: the free rate while
/// the sweep follows the tempo, and the division while it does not, are
/// the two halves of one clock. The panel greys what this refuses and the
/// keys refuse to move it.
#[must_use]
pub fn uses(params: &[f32], index: usize) -> bool {
    match index {
        PARAM_RATE => !is_on(params, PARAM_SYNC),
        PARAM_DIVISION => is_on(params, PARAM_SYNC),
        _ => true,
    }
}
