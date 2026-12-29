//! The controls, in the units a session stores: decibels, milliseconds,
//! hertz, and positions in a list for the switches.

use super::super::tape::NaturalParam;

// In the front panel's reading order — the sound, then the gate, the
// times and the key's filter, each box's knobs before its switches.
pub const PARAM_SOUND: usize = 0;
pub const PARAM_THRESHOLD: usize = 1;
pub const PARAM_RETURN: usize = 2;
pub const PARAM_RANGE: usize = 3;
pub const PARAM_FLIP: usize = 4;
pub const PARAM_ATTACK: usize = 5;
pub const PARAM_HOLD: usize = 6;
pub const PARAM_RELEASE: usize = 7;
pub const PARAM_LOOKAHEAD: usize = 8;
pub const PARAM_HIGH_PASS: usize = 9;
pub const PARAM_LOW_PASS: usize = 10;

/// How many controls the gate has.
pub const PARAM_COUNT: usize = 11;

/// The range at the bottom of its travel: shut, not merely quieter.
pub const RANGE_SHUT_DB: f32 = -80.0;
/// The key filter's two ends, each out of the way there.
pub const HIGH_PASS_OFF_HZ: f32 = 20.0;
pub const LOW_PASS_OFF_HZ: f32 = 20_000.0;

/// The lookaheads the switch offers, in milliseconds: none for a player
/// playing through it, a few for a drum that must keep its front.
pub const LOOKAHEADS_MS: [f32; 5] = [0.0, 1.0, 2.0, 5.0, 10.0];
const LOOKAHEAD_LABELS: [&str; 5] = ["off", "1 ms", "2 ms", "5 ms", "10 ms"];

/// The table every other view of the parameters is generated from.
///
/// **The defaults are a drum gate that clicks nothing**: −40 dB, 3 dB of
/// return so a decaying note does not chatter, half a millisecond to open,
/// 20 ms held, 100 ms to close, all the way shut, no lookahead (no delay
/// for a player playing through it).
const PARAMS: [NaturalParam; PARAM_COUNT] = [
    NaturalParam { name: "sound", unit: "", min: 0.0, max: (super::sounds::SOUNDS.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "thresh", unit: "dB", min: -80.0, max: 0.0, default: -40.0 },
    NaturalParam { name: "return", unit: "dB", min: 0.0, max: 24.0, default: 3.0 },
    NaturalParam { name: "range", unit: "dB", min: RANGE_SHUT_DB, max: 0.0, default: RANGE_SHUT_DB },
    NaturalParam { name: "flip", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    NaturalParam { name: "attack", unit: "ms", min: 0.02, max: 100.0, default: 0.5 },
    NaturalParam { name: "hold", unit: "ms", min: 0.0, max: 500.0, default: 20.0 },
    NaturalParam { name: "releas", unit: "ms", min: 1.0, max: 2_000.0, default: 100.0 },
    NaturalParam { name: "ahead", unit: "", min: 0.0, max: (LOOKAHEADS_MS.len() - 1) as f32, default: 0.0 },
    NaturalParam { name: "hp", unit: "Hz", min: HIGH_PASS_OFF_HZ, max: LOW_PASS_OFF_HZ, default: HIGH_PASS_OFF_HZ },
    NaturalParam { name: "lp", unit: "Hz", min: HIGH_PASS_OFF_HZ, max: LOW_PASS_OFF_HZ, default: LOW_PASS_OFF_HZ },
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

pub(super) fn at(params: &[f32], index: usize) -> f32 {
    params.get(index).copied().or_else(|| natural_param(index).map(|p| p.default)).unwrap_or(0.0)
}

/// Whether the gate is flipped: a ducker, quieter while its key sounds.
#[must_use]
pub fn is_flipped(params: &[f32]) -> bool {
    at(params, PARAM_FLIP) >= 0.5
}

/// The lookahead the switch is on, in milliseconds.
#[must_use]
pub fn lookahead_ms(params: &[f32]) -> f32 {
    LOOKAHEADS_MS[(at(params, PARAM_LOOKAHEAD).round().max(0.0) as usize).min(LOOKAHEADS_MS.len() - 1)]
}

/// The samples of delay the gate at `params` adds at `sample_rate`: its
/// lookahead, which the mix holds every other path back by.
#[must_use]
pub fn latency(params: &[f32], sample_rate: f64) -> usize {
    (f64::from(lookahead_ms(params)) * sample_rate / 1000.0).round() as usize
}

/// The most delay the gate can add at `sample_rate`.
#[must_use]
pub fn most_latency(sample_rate: f64) -> usize {
    (f64::from(LOOKAHEADS_MS[LOOKAHEADS_MS.len() - 1]) * sample_rate / 1000.0).round() as usize
}

/// What a switch or list reads at `value`, or `None` for a control that is
/// a number.
#[must_use]
pub fn label(index: usize, value: f32) -> Option<&'static str> {
    let at = |count: usize| (value.round().max(0.0) as usize).min(count - 1);
    Some(match index {
        PARAM_SOUND => super::sounds::SOUNDS[at(super::sounds::SOUNDS.len())].name,
        PARAM_FLIP => ["gate", "duck"][at(2)],
        PARAM_LOOKAHEAD => LOOKAHEAD_LABELS[at(LOOKAHEADS_MS.len())],
        _ => return None,
    })
}
