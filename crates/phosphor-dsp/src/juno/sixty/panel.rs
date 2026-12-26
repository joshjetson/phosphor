//! The Juno-60's front panel: which control is where, what it starts at, and
//! how its switches step and read.

use super::super::selector::{knob_for, selector};
use super::bank::{PATCH_COUNT, PATCH_LABELS};
use super::curves::{attack_seconds, decay_seconds};

// ── Parameter indices ──
//
// Front-panel order, left to right, because that is the order a player reaches
// for them. `patch` is first because the panel selector on the instrument is
// the patch bank, and because index 0 is where the editor looks for a preset
// selector.

pub const P_PATCH: usize = 0;
// LFO
pub const P_LFO_RATE: usize = 1;
pub const P_LFO_DELAY: usize = 2;
// DCO
pub const P_DCO_LFO: usize = 3;
pub const P_PWM: usize = 4;
pub const P_PWM_MODE: usize = 5;
pub const P_PULSE: usize = 6;
pub const P_SAW: usize = 7;
pub const P_SUB: usize = 8;
pub const P_NOISE: usize = 9;
pub const P_RANGE: usize = 10;
// HPF
pub const P_HPF: usize = 11;
// VCF
pub const P_CUTOFF: usize = 12;
pub const P_RESO: usize = 13;
pub const P_ENV_POLARITY: usize = 14;
pub const P_ENV_MOD: usize = 15;
pub const P_VCF_LFO: usize = 16;
pub const P_KEY_FOLLOW: usize = 17;
// VCA
pub const P_VCA_MODE: usize = 18;
pub const P_LEVEL: usize = 19;
// ENV
pub const P_ATTACK: usize = 20;
pub const P_DECAY: usize = 21;
pub const P_SUSTAIN: usize = 22;
pub const P_RELEASE: usize = 23;
// CHORUS
pub const P_CHORUS: usize = 24;
pub const PARAM_COUNT: usize = 25;

pub const PARAM_NAMES: [&str; PARAM_COUNT] = [
    "patch",
    "lfo rate", "lfo dly",
    "dco lfo", "pwm", "pwm mode", "pulse", "saw", "sub", "noise", "range",
    "hpf",
    "freq", "res", "env pol", "env mod", "vcf lfo", "kybd",
    "vca", "level",
    "attack", "decay", "sustain", "release",
    "chorus",
];

/// Patch 0, factory patch 11 "STRINGS 1", the preset the instrument loads
/// with, in panel units. `patch_zero_is_the_default_parameter_block` holds
/// these and the first row of `BANK` together.
pub const PARAM_DEFAULTS: [f32; PARAM_COUNT] = [
    0.0,      // patch: 11 STRINGS 1
    0.608,    // lfo rate: 6.9 Hz
    0.0,      // lfo delay: none
    0.0,      // dco lfo: no vibrato
    0.0,      // pwm: none
    0.16667,  // pwm mode: LFO
    0.25,     // pulse: off
    0.75,     // saw: on
    0.0,      // sub: the button is out
    0.0,      // noise: off
    0.5,      // range: 8'
    0.125,    // hpf: 0, no filtering
    0.714,    // freq
    0.014,    // res
    0.25,     // env polarity: normal
    0.028,    // env mod
    0.014,    // vcf lfo
    1.0,      // kybd follow
    0.25,     // vca: env
    0.511,    // level
    0.412,    // attack: 0.15 s
    0.008,    // decay: 2 ms
    0.992,    // sustain
    0.44,     // release: 0.69 s
    0.375,    // chorus: I
];

// ── Discrete controls ──
//
// Eight of the panel's controls are switches rather than sliders, and the
// patch selector makes nine indices that step. They are stored in the same
// 0..1 parameter block as everything else, so a switch is a knob divided into
// `n` equal steps.

/// How many positions a switch has, or `None` for a slider.
pub(super) fn discrete_steps(index: usize) -> Option<usize> {
    match index {
        P_PATCH => Some(PATCH_COUNT),
        P_PULSE | P_SAW | P_ENV_POLARITY | P_VCA_MODE => Some(2),
        P_PWM_MODE | P_RANGE => Some(3),
        P_HPF | P_CHORUS => Some(4),
        _ => None,
    }
}

/// Which parameter indices are switches (rendered as labels, not bars).
pub fn is_discrete(index: usize) -> bool {
    discrete_steps(index).is_some()
}

/// The knob position one step up or down from `value`. Sliders are unchanged.
///
/// Steps by *index* rather than by adding a fraction of the travel. Adding
/// 1/56 of the range 56 times does not arrive at 1.0 — the error is a few ulps
/// either way, and a step boundary missed by one ulp is a keypress that
/// visibly does nothing. The DX7's bank knob stalled that way.
pub fn step_discrete(index: usize, value: f32, up: bool) -> f32 {
    let Some(count) = discrete_steps(index) else { return value };
    let current = selector(value, count);
    knob_for(
        if up { (current + 1).min(count - 1) } else { current.saturating_sub(1) },
        count,
    )
}

/// Label for a switch position, or `None` for a slider.
pub fn discrete_label(index: usize, value: f32) -> Option<&'static str> {
    let count = discrete_steps(index)?;
    let step = selector(value, count);
    Some(match index {
        P_PATCH => PATCH_LABELS[step],
        P_PWM_MODE => ["LFO", "MAN", "ENV"][step],
        P_PULSE | P_SAW => ["off", "on"][step],
        P_RANGE => ["16'", "8'", "4'"][step],
        P_HPF => ["0", "1", "2", "3"][step],
        P_ENV_POLARITY => ["norm", "inv"][step],
        P_VCA_MODE => ["ENV", "GATE"][step],
        P_CHORUS => ["off", "I", "II", "I+II"][step],
        _ => return None,
    })
}

/// A slider's value in seconds, for the three that measure time. `None` for
/// the ones that read as a percentage.
pub fn param_seconds(index: usize, value: f32) -> Option<f64> {
    match index {
        P_ATTACK => Some(attack_seconds(f64::from(value))),
        P_DECAY | P_RELEASE => Some(decay_seconds(f64::from(value))),
        _ => None,
    }
}
