//! The Juno-106's front panel: which control is where, how its switches step
//! and read, and the performance controls the instrument does not keep in a
//! patch.

use crate::switch::{self, knob_for, selector};

use super::super::switches;
use super::curves;
use super::patch::{patch_panel, PATCH_COUNT, PATCH_LABELS, PATCH_PANELS};

// ── Parameter indices ──
//
// Front-panel order, left to right, as on the instrument: LFO, DCO, HPF,
// VCF, VCA, ENV, CHORUS, then the performance controls to the left of the
// keys. `patch` is first because index 0 is where the editor looks for a
// preset selector.

pub const P_PATCH: usize = 0;
// LFO
pub const P_LFO_RATE: usize = 1;
pub const P_LFO_DELAY: usize = 2;
// DCO
pub const P_RANGE: usize = 3;
pub const P_DCO_LFO: usize = 4;
pub const P_PWM: usize = 5;
pub const P_PWM_MODE: usize = 6;
pub const P_PULSE: usize = 7;
pub const P_SAW: usize = 8;
pub const P_SUB: usize = 9;
pub const P_NOISE: usize = 10;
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
// PERFORM
pub const P_ASSIGN: usize = 25;
pub const P_PORTA: usize = 26;
pub const P_PORTA_TIME: usize = 27;
pub const P_BEND_DCO: usize = 28;
pub const P_BEND_VCF: usize = 29;
pub const P_LFO_MOD: usize = 30;
pub const PARAM_COUNT: usize = 31;

pub const PARAM_NAMES: [&str; PARAM_COUNT] = [
    "patch",
    "lfo rate", "lfo dly",
    "range", "dco lfo", "pwm", "pwm mode", "pulse", "saw", "sub", "noise",
    "hpf",
    "freq", "res", "env pol", "env mod", "vcf lfo", "kybd",
    "vca", "level",
    "attack", "decay", "sustain", "release",
    "chorus",
    "assign", "porta", "porta tm", "bend dco", "bend vcf", "lfo mod",
];

/// The controls the instrument does not keep in a patch: the voice assign
/// buttons, portamento and the bender's three sensitivities. Loading a
/// patch leaves them where the player put them, as on the instrument.
pub const PERFORM: std::ops::RangeInclusive<usize> = P_ASSIGN..=P_LFO_MOD;

/// The voice assign modes, in the order of the switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assign {
    /// Each new note takes the lowest-numbered free voice.
    Poly1,
    /// Each new note takes the next voice round, 1 to 6.
    Poly2,
    /// All six voices on the newest key. On the instrument it is pressing
    /// POLY 1 and POLY 2 together; here it is the switch's third position.
    Unison,
}

impl Assign {
    /// Total: the switch is a public parameter, so anything can arrive here.
    #[must_use]
    pub fn from_knob(value: f32) -> Self {
        match selector(value, 3) {
            0 => Self::Poly1,
            1 => Self::Poly2,
            _ => Self::Unison,
        }
    }
}

/// The widest the bender's DCO sensitivity reaches, in semitones either way.
/// An estimate: no measurement of the lever at full sensitivity was found,
/// and an octave is what the emulations that were tuned against the
/// instrument give it.
pub const BEND_DCO_MAX_SEMITONES: usize = 12;

/// Where the performance controls start on a new track: POLY 1, portamento
/// off at about a third of its time, the bender a whole tone either way on
/// pitch (what a keyboard's pitch wheel is expected to do) and none on the
/// filter, and the lever's vibrato half way.
const PERFORM_DEFAULTS: [f32; 6] = [
    knob_for(0, 3),
    knob_for(0, 2),
    38.0 / 127.0,
    knob_for(2, BEND_DCO_MAX_SEMITONES + 1),
    0.0,
    64.0 / 127.0,
];

/// Patch A11 "Brass", the patch the instrument loads with, and the
/// performance controls at their defaults.
pub const PARAM_DEFAULTS: [f32; PARAM_COUNT] = with_perform(PATCH_PANELS[0], &PERFORM_DEFAULTS);

/// A patch's panel with the performance controls set to `perform`.
const fn with_perform(mut panel: [f32; PARAM_COUNT], perform: &[f32; 6]) -> [f32; PARAM_COUNT] {
    let mut i = 0;
    while i < perform.len() {
        panel[P_ASSIGN + i] = perform[i];
        i += 1;
    }
    panel
}

// ── Patches ──

/// The knob position that selects patch `index`, A11 = 0 to B88 = 127.
#[must_use]
pub fn patch_knob(index: usize) -> f32 {
    switch::knob_at(index, PATCH_COUNT)
}

/// Which patch a knob position selects. Total: every float lands on a patch.
#[must_use]
pub fn patch_index(value: f32) -> usize {
    selector(value, PATCH_COUNT)
}

/// The whole panel for the patch `patch_value` selects, the performance
/// controls carried over from `current` — the panel being left, which may
/// be shorter than this one if it was saved before a control was added, in
/// which case the defaults fill the gap.
#[must_use]
pub fn params_for_patch_keeping(patch_value: f32, current: &[f32]) -> [f32; PARAM_COUNT] {
    let mut params = patch_panel(patch_index(patch_value));
    params[P_PATCH] = patch_value;
    for index in PERFORM {
        params[index] = current.get(index).copied().unwrap_or(PARAM_DEFAULTS[index]);
    }
    params
}

// ── Discrete controls ──

/// How many positions a switch has, or `None` for a slider.
pub(super) fn discrete_steps(index: usize) -> Option<usize> {
    match index {
        P_PATCH => Some(PATCH_COUNT),
        P_PWM_MODE | P_PULSE | P_SAW | P_ENV_POLARITY | P_VCA_MODE | P_PORTA => Some(2),
        P_RANGE | P_ASSIGN => Some(3),
        P_HPF | P_CHORUS => Some(4),
        P_BEND_DCO => Some(BEND_DCO_MAX_SEMITONES + 1),
        _ => None,
    }
}

/// Which parameter indices are switches (rendered as labels, not bars).
#[must_use]
pub fn is_discrete(index: usize) -> bool {
    discrete_steps(index).is_some()
}

/// How far the range switch moves every key, in semitones: 16' an octave
/// down, 4' an octave up. What the firmware plays and what a screen that
/// shows the keys as heard reads.
#[must_use]
pub fn key_shift(params: &[f32]) -> i32 {
    [-12, 0, 12][selector(params.get(P_RANGE).copied().unwrap_or(0.5), 3)]
}

/// The knob position one step up or down from `value`. Sliders are unchanged.
#[must_use]
pub fn step_discrete(index: usize, value: f32, up: bool) -> f32 {
    switch::step(value, discrete_steps(index), up)
}

/// The bender's DCO sensitivity reads as the semitones it bends.
const BEND_DCO_LABELS: [&str; BEND_DCO_MAX_SEMITONES + 1] =
    ["0 st", "1 st", "2 st", "3 st", "4 st", "5 st", "6 st", "7 st", "8 st", "9 st", "10 st", "11 st", "12 st"];

/// Label for a switch position, or `None` for a slider.
#[must_use]
pub fn discrete_label(index: usize, value: f32) -> Option<&'static str> {
    let count = discrete_steps(index)?;
    let step = selector(value, count);
    Some(match index {
        P_PATCH => PATCH_LABELS[step],
        P_RANGE => switches::RANGE[step],
        P_PWM_MODE => ["LFO", "MAN"][step],
        P_PULSE | P_SAW | P_PORTA => switches::OFF_ON[step],
        // Position 0 is a bass boost, not a bypass: the `+` says so.
        P_HPF => ["0+", "1", "2", "3"][step],
        P_ENV_POLARITY => switches::ENV_POLARITY[step],
        P_VCA_MODE => switches::VCA[step],
        P_CHORUS => switches::CHORUS[step],
        P_ASSIGN => ["POLY 1", "POLY 2", "UNISON"][step],
        P_BEND_DCO => BEND_DCO_LABELS[step],
        _ => return None,
    })
}

// ── Readouts ──
//
// Through the same laws the engine runs, so the number on the panel is the
// one the voice plays.

/// A slider's value in seconds, for the three envelope times: an attack's
/// whole climb, and a decay's or release's fall of 60 dB. `None` for every
/// other control. A fall is timed by running the CPU's multiply — bounded,
/// a few thousand integer steps, and only ever for the panel's readout.
#[must_use]
pub fn param_seconds(index: usize, value: f32) -> Option<f64> {
    match index {
        P_ATTACK => Some(curves::attack_seconds(byte(value))),
        P_DECAY | P_RELEASE => Some(curves::fall_seconds(byte(value))),
        _ => None,
    }
}

/// A slider's value in hertz: the LFO's rate, and where the cutoff slider
/// alone puts the corner (at middle C, with nothing else moving it).
#[must_use]
pub fn param_hz(index: usize, value: f32) -> Option<f64> {
    match index {
        P_LFO_RATE => Some(curves::lfo_hz(byte(value))),
        P_CUTOFF => Some(curves::cutoff_hz(i32::from(byte(value)) * 128)),
        _ => None,
    }
}

/// A slider's position as the instrument's 7-bit converter reads it, 0-127.
/// Every law starts from this byte, so a slider steps as it does on the
/// hardware.
#[must_use]
pub(super) fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 127.0).round() as u8
}
