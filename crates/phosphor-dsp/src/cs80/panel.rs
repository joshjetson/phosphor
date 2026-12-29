//! The CS-80's front panel: which lever is where, how its switches step and
//! read, and the performance controls a patch does not carry.
//!
//! The panel is the instrument's: the global levers left of the channels,
//! then Channel I's and Channel II's identical blocks. A channel's lever is
//! `ch(channel, offset)`, so every per-channel read in the engine is written
//! once for both.
//!
//! **Every lever turns so that 0 is none and up is more.** The front panel's
//! own levers mostly already do: the envelope times are printed SHORT at the
//! bottom and LONG at the top (the preset chart's own legends; the control
//! voltage behind them runs the other way, higher volts a shorter time, which
//! `curves.rs` turns round). The sub oscillator's depth levers read "up =
//! none" on the hardware [OM pp.13-14]; here they are turned the one way, so
//! a knob means the same on every page.

use crate::switch::{self, selector};

use super::bank::{patch_panel, PATCH_COUNT, PATCH_LABELS, PATCH_PANELS};
use super::curves;

// ── Global levers ──

pub const P_PATCH: usize = 0;
pub const P_MIX: usize = 1;
pub const P_DETUNE: usize = 2;
pub const P_BRILLIANCE: usize = 3;
pub const P_RESONANCE: usize = 4;
pub const P_TUNE: usize = 5;
pub const P_VOLUME: usize = 6;
// PLAY
pub const P_PORTA: usize = 7;
pub const P_GLIDE_MODE: usize = 8;
pub const P_SUSTAIN: usize = 9;
pub const P_SUSTAIN_MODE: usize = 10;
pub const P_BEND: usize = 11;
pub const P_DRIFT: usize = 12;
// SUB OSC
pub const P_SUB_FUNCTION: usize = 13;
pub const P_SUB_SPEED: usize = 14;
pub const P_SUB_VCO: usize = 15;
pub const P_SUB_VCF: usize = 16;
pub const P_SUB_VCA: usize = 17;
// TOUCH RESPONSE
pub const P_INITIAL_BEND: usize = 18;
pub const P_AFTER_SPEED: usize = 19;
pub const P_AFTER_VCO: usize = 20;
pub const P_AFTER_VCF: usize = 21;
// KEYBOARD CONTROL
pub const P_SCALE_BR_LOW: usize = 22;
pub const P_SCALE_BR_HIGH: usize = 23;
pub const P_SCALE_LV_LOW: usize = 24;
pub const P_SCALE_LV_HIGH: usize = 25;
// RING MODULATOR
pub const P_RING_MOD: usize = 26;
pub const P_RING_SPEED: usize = 27;
pub const P_RING_DEPTH: usize = 28;
pub const P_RING_ATTACK: usize = 29;
pub const P_RING_DECAY: usize = 30;
// CHORUS / TREMOLO
pub const P_CHORUS: usize = 31;
pub const P_CHORUS_SPEED: usize = 32;
pub const P_CHORUS_DEPTH: usize = 33;

/// How many global levers come before the channels.
pub const GLOBAL_COUNT: usize = 34;

// ── One channel's levers, as offsets into its block ──

pub const C_FEET: usize = 0;
pub const C_PWM_SPEED: usize = 1;
pub const C_PWM: usize = 2;
pub const C_PW: usize = 3;
pub const C_SQUARE: usize = 4;
pub const C_SAW: usize = 5;
pub const C_NOISE: usize = 6;
pub const C_HPF: usize = 7;
pub const C_RES_H: usize = 8;
pub const C_LPF: usize = 9;
pub const C_RES_L: usize = 10;
pub const C_IL: usize = 11;
pub const C_AL: usize = 12;
pub const C_F_ATTACK: usize = 13;
pub const C_F_DECAY: usize = 14;
pub const C_F_RELEASE: usize = 15;
pub const C_VCF_LEVEL: usize = 16;
pub const C_SINE: usize = 17;
pub const C_ATTACK: usize = 18;
pub const C_DECAY: usize = 19;
pub const C_SUSTAIN: usize = 20;
pub const C_RELEASE: usize = 21;
pub const C_LEVEL: usize = 22;
pub const C_INITIAL_BR: usize = 23;
pub const C_INITIAL_LV: usize = 24;
pub const C_AFTER_BR: usize = 25;
pub const C_AFTER_LV: usize = 26;

/// Levers in one channel's block.
pub const CH_STRIDE: usize = 27;

/// The two channels.
pub const CHANNELS: usize = 2;

pub const PARAM_COUNT: usize = GLOBAL_COUNT + CHANNELS * CH_STRIDE;

/// Channel `channel`'s (0 = I, 1 = II) lever at `offset`.
#[must_use]
pub const fn ch(channel: usize, offset: usize) -> usize {
    GLOBAL_COUNT + channel * CH_STRIDE + offset
}

/// Which channel and offset a parameter index is, or `None` for a global.
#[must_use]
pub const fn channel_of(index: usize) -> Option<(usize, usize)> {
    if index < GLOBAL_COUNT || index >= PARAM_COUNT {
        return None;
    }
    let at = index - GLOBAL_COUNT;
    Some((at / CH_STRIDE, at % CH_STRIDE))
}

// ── Names ──

const GLOBAL_NAMES: [&str; GLOBAL_COUNT] = [
    "patch", "mix", "detune", "brill", "reso", "tune", "volume",
    "porta", "p / g", "sustain", "sus mode", "bend", "drift",
    "function", "speed", "sub vco", "sub vcf", "sub vca",
    "init bnd", "at speed", "at vco", "at vcf",
    "br low", "br high", "lv low", "lv high",
    "ring mod", "ring spd", "ring dep", "ring atk", "ring dec",
    "chorus", "cho spd", "cho dep",
];

/// Both channels' names from one list of suffixes, so `I hpf` and `II hpf`
/// cannot drift apart and every name a lane, an LFO or MIDI learn shows is
/// unique.
macro_rules! channel_names {
    ($($suffix:literal),* $(,)?) => {
        [[$(concat!("I ", $suffix)),*], [$(concat!("II ", $suffix)),*]]
    };
}

/// Five letters at most, so `II ` and the suffix fit the panel's eight
/// columns.
const CHANNEL_NAMES: [[&str; CH_STRIDE]; CHANNELS] = channel_names![
    "feet", "spd", "pwm", "pw", "sqr", "saw", "noise",
    "hpf", "res h", "lpf", "res l",
    "il", "al", "f.atk", "f.dec", "f.rel",
    "vcf", "sine", "atk", "dec", "sus", "rel", "level",
    "i.br", "i.lv", "a.br", "a.lv",
];

const fn all_names() -> [&'static str; PARAM_COUNT] {
    let mut names = [""; PARAM_COUNT];
    let mut i = 0;
    while i < GLOBAL_COUNT {
        names[i] = GLOBAL_NAMES[i];
        i += 1;
    }
    let mut c = 0;
    while c < CHANNELS {
        let mut o = 0;
        while o < CH_STRIDE {
            names[ch(c, o)] = CHANNEL_NAMES[c][o];
            o += 1;
        }
        c += 1;
    }
    names
}

pub const PARAM_NAMES: [&str; PARAM_COUNT] = all_names();

// ── Patches and the performance controls ──

/// The controls a patch does not carry: TUNE, VOLUME, what the bend lever
/// is (the ribbon or a wheel's range) and DRIFT — the player's and the
/// room's, not the sound's. Loading a patch leaves them where the player
/// put them. Portamento and sustain are part of a patch: a glide bass
/// glides.
pub const PERFORM: [usize; 4] = [P_TUNE, P_VOLUME, P_BEND, P_DRIFT];

/// Patch A03, BRASS 1 / BRASS 2: the instrument's best-known sound, as the
/// patch a new track opens with.
pub const DEFAULT_PATCH: usize = 2;

pub const PARAM_DEFAULTS: [f32; PARAM_COUNT] = PATCH_PANELS[DEFAULT_PATCH];

/// The knob position that selects patch `index`.
#[must_use]
pub fn patch_knob(index: usize) -> f32 {
    switch::knob_at(index, PATCH_COUNT)
}

/// Which patch a knob position selects. Total: every float lands on one.
#[must_use]
pub fn patch_index(value: f32) -> usize {
    selector(value, PATCH_COUNT)
}

/// The whole panel for the patch `patch_value` selects, the [`PERFORM`]
/// controls carried over from `current` — which may be shorter than this
/// panel if it was saved before a lever was added, the defaults filling the
/// gap.
#[must_use]
pub fn params_for_patch_keeping(patch_value: f32, current: &[f32]) -> [f32; PARAM_COUNT] {
    let mut params = patch_panel(patch_index(patch_value));
    params[P_PATCH] = patch_value;
    for index in PERFORM {
        params[index] = current.get(index).copied().unwrap_or(PARAM_DEFAULTS[index]);
    }
    params
}

// ── Switches ──

/// The sub oscillator's functions, in the switch's order (V [OM pp.13-14];
/// EXT, the external input, is left out: a track has no second input to
/// give it).
pub const SUB_FUNCTIONS: [&str; 5] = ["SINE", "SAW DN", "SAW UP", "SQUARE", "NOISE"];

/// How many positions a switch has, or `None` for a lever.
pub(super) fn discrete_steps(index: usize) -> Option<usize> {
    if let Some((_, offset)) = channel_of(index) {
        return match offset {
            C_FEET => Some(curves::FEET_RATIOS.len()),
            C_SQUARE | C_SAW => Some(2),
            _ => None,
        };
    }
    match index {
        P_PATCH => Some(PATCH_COUNT),
        P_GLIDE_MODE | P_SUSTAIN_MODE => Some(2),
        P_BEND | P_CHORUS => Some(3),
        P_SUB_FUNCTION => Some(SUB_FUNCTIONS.len()),
        _ => None,
    }
}

/// Which parameter indices are switches (drawn as words, not bars).
#[must_use]
pub fn is_discrete(index: usize) -> bool {
    discrete_steps(index).is_some()
}

/// The knob position one step up or down from `value`. Levers are unchanged.
#[must_use]
pub fn step_discrete(index: usize, value: f32, up: bool) -> f32 {
    switch::step(value, discrete_steps(index), up)
}

/// The word a switch shows, or `None` for a lever.
#[must_use]
pub fn discrete_label(index: usize, value: f32) -> Option<&'static str> {
    let count = discrete_steps(index)?;
    let step = selector(value, count);
    if let Some((_, offset)) = channel_of(index) {
        return Some(match offset {
            C_FEET => ["16'", "8'", "5 1/3'", "4'", "2 2/3'", "2'"][step],
            _ => ["OFF", "ON"][step],
        });
    }
    Some(match index {
        P_PATCH => PATCH_LABELS[step],
        P_GLIDE_MODE => ["PORTA", "GLISS"][step],
        P_SUSTAIN_MODE => ["I", "II"][step],
        P_BEND => ["RIBBON", "2 st", "12 st"][step],
        P_SUB_FUNCTION => SUB_FUNCTIONS[step],
        P_CHORUS => ["OFF", "CHORUS", "TREMOLO"][step],
        _ => return None,
    })
}

/// The levers whose centre is zero: a knob at 0.5 does nothing, and either
/// side of it is a direction.
#[must_use]
pub fn is_bipolar(index: usize) -> bool {
    matches!(
        index,
        P_DETUNE | P_BRILLIANCE | P_RESONANCE | P_TUNE | P_SCALE_BR_LOW | P_SCALE_BR_HIGH | P_SCALE_LV_LOW | P_SCALE_LV_HIGH
    )
}

// ── Readouts ──
//
// Through the same laws the voices play, so the number on the panel is the
// one heard.

/// A lever's value in seconds: the envelope times, the ring modulator's
/// envelope, the sustain lever's ring and portamento's time a semitone.
/// `None` for every other control.
#[must_use]
pub fn param_seconds(index: usize, value: f32) -> Option<f64> {
    let k = f64::from(value);
    if let Some((_, offset)) = channel_of(index) {
        return match offset {
            C_F_ATTACK => Some(curves::filter_attack_seconds(k)),
            C_ATTACK => Some(curves::attack_seconds(k)),
            C_F_DECAY | C_F_RELEASE | C_DECAY | C_RELEASE => Some(curves::fall_seconds(k)),
            _ => None,
        };
    }
    match index {
        P_PORTA => Some(curves::porta_seconds_per_semitone(k)),
        P_SUSTAIN => Some(curves::sustain_seconds(k)),
        P_RING_ATTACK => Some(curves::ring_attack_seconds(k)),
        P_RING_DECAY => Some(curves::fall_seconds(k)),
        _ => None,
    }
}

/// A lever's value in hertz: the speeds, and where a filter lever alone
/// puts its corner at middle C.
#[must_use]
pub fn param_hz(index: usize, value: f32) -> Option<f64> {
    let k = f64::from(value);
    if let Some((_, offset)) = channel_of(index) {
        return match offset {
            C_PWM_SPEED => Some(curves::speed_hz(k, curves::FAST_TOP_HZ)),
            C_HPF | C_LPF => Some(curves::cutoff_hz(k)),
            _ => None,
        };
    }
    match index {
        P_SUB_SPEED => Some(curves::speed_hz(k, curves::SUB_TOP_HZ)),
        P_RING_SPEED => Some(curves::speed_hz(k, curves::FAST_TOP_HZ)),
        _ => None,
    }
}
