//! The B-3's console as a panel: which control is where, how its switches
//! step and read, and the performance controls a program leaves alone.
//!
//! The list is final: sessions load a panel by position, so a control added
//! later would shift every one after it. Drawbars are stored as position/8
//! and split points as note/127, continuous, so a bar left part way (a
//! learned controller's fader) is saved where it was; the keys step both in
//! notches ([`notches`]).

use crate::switch::{self, knob_for, selector};

use super::bank::{PATCH_COUNT, PATCH_NAMES, PATCH_PANELS};
use super::curves::{self, DRAWBAR_TOP};
use super::keys::KeysMode;

// ── Parameter indices ──
//
// The order sessions are saved in, and so fixed: the drawbar sets (upper B,
// upper A#, lower B, lower A#, pedals), the tablets, the Leslie, the
// console's own controls, then the routing. `patch` is first because index 0
// is where the editor looks for a preset selector. The console itself has
// the sets left to right as upper A#, upper B, the pedals, lower A#, lower
// B; the face's order is `pictures::Set::ALL`'s.

pub const P_PATCH: usize = 0;
/// The first drawbar of each set; the nine run 16' to 1' from there.
pub const P_UPPER_B: usize = 1;
pub const P_UPPER_A: usize = 10;
pub const P_LOWER_B: usize = 19;
pub const P_LOWER_A: usize = 28;
pub const P_PEDAL_16: usize = 37;
pub const P_PEDAL_8: usize = 38;
// Tablets
pub const P_UPPER_SET: usize = 39;
pub const P_LOWER_SET: usize = 40;
pub const P_PERC: usize = 41;
pub const P_PERC_SOFT: usize = 42;
pub const P_PERC_FAST: usize = 43;
pub const P_PERC_THIRD: usize = 44;
pub const P_VIBRATO: usize = 45;
pub const P_VIB_UPPER: usize = 46;
pub const P_VIB_LOWER: usize = 47;
// Leslie
pub const P_LESLIE: usize = 48;
pub const P_ROTOR: usize = 49;
pub const P_HORN_LEVEL: usize = 50;
pub const P_RAMP: usize = 51;
pub const P_SPREAD: usize = 52;
// Console
pub const P_CLICK: usize = 53;
pub const P_LEAKAGE: usize = 54;
pub const P_DRIVE: usize = 55;
pub const P_EXPRESSION: usize = 56;
pub const P_VOLUME: usize = 57;
pub const P_LEVEL: usize = 58;
// Keys
pub const P_KEYS: usize = 59;
pub const P_SPLIT: usize = 60;
pub const P_PEDAL_SPLIT: usize = 61;
pub const P_TUNE: usize = 62;
pub const P_SUSTAIN: usize = 63;
pub const PARAM_COUNT: usize = 64;

/// Drawbars in a set.
pub const DRAWBARS: usize = 9;

pub const PARAM_NAMES: [&str; PARAM_COUNT] = [
    "patch",
    "UB 16'", "UB 5\u{2153}'", "UB 8'", "UB 4'", "UB 2\u{2154}'", "UB 2'", "UB 1\u{2157}'", "UB 1\u{2153}'", "UB 1'",
    "UA 16'", "UA 5\u{2153}'", "UA 8'", "UA 4'", "UA 2\u{2154}'", "UA 2'", "UA 1\u{2157}'", "UA 1\u{2153}'", "UA 1'",
    "LB 16'", "LB 5\u{2153}'", "LB 8'", "LB 4'", "LB 2\u{2154}'", "LB 2'", "LB 1\u{2157}'", "LB 1\u{2153}'", "LB 1'",
    "LA 16'", "LA 5\u{2153}'", "LA 8'", "LA 4'", "LA 2\u{2154}'", "LA 2'", "LA 1\u{2157}'", "LA 1\u{2153}'", "LA 1'",
    "PD 16'", "PD 8'",
    "up set", "lo set", "perc", "perc vol", "perc dec", "perc hrm",
    "vibrato", "vib up", "vib lo",
    "leslie", "rotor", "horn lvl", "ramp", "spread",
    "click", "leakage", "drive", "expr", "volume", "level",
    "keys", "split", "ped spl", "tune", "sus ped",
];

/// The controls a program leaves where the player put them: the Leslie's
/// speed, the expression pedal, how the keys are routed, the tuning and
/// what the sustain pedal does. A registration is a sound; these are how
/// it is being played.
pub const PERFORM: [usize; 7] = [P_LESLIE, P_EXPRESSION, P_KEYS, P_SPLIT, P_PEDAL_SPLIT, P_TUNE, P_SUSTAIN];

/// The first program, the panel a new organ opens on.
pub const PARAM_DEFAULTS: [f32; PARAM_COUNT] = PATCH_PANELS[0];

// ── Switches ──

/// The drawbar set switches' two keys: the A# (left) and B adjust keys.
pub(crate) const SETS: [&str; 2] = ["A#", "B"];
const OFF_ON: [&str; 2] = ["off", "on"];
pub(crate) const VIBRATOS: [&str; 6] = ["V1", "V2", "V3", "C1", "C2", "C3"];
pub(crate) const LESLIE: [&str; 3] = ["stop", "slow", "fast"];
const ROTOR: [&str; 2] = ["leslie", "bypass"];
const NORMAL_SOFT: [&str; 2] = ["normal", "soft"];
const KEYS: [&str; 3] = ["upper", "channels", "split"];
const SUSTAIN: [&str; 2] = ["none", "leslie"];

/// How many positions a switch has, or `None` for a drawbar or a knob.
pub(super) fn discrete_steps(index: usize) -> Option<usize> {
    Some(match index {
        P_PATCH => PATCH_COUNT,
        P_UPPER_SET | P_LOWER_SET | P_PERC | P_PERC_SOFT | P_PERC_FAST | P_PERC_THIRD | P_VIB_UPPER | P_VIB_LOWER
        | P_ROTOR | P_VOLUME | P_SUSTAIN => 2,
        P_VIBRATO => VIBRATOS.len(),
        P_LESLIE | P_KEYS => 3,
        _ => return None,
    })
}

/// Which parameter indices are switches (rendered as labels, not bars).
#[must_use]
pub fn is_discrete(index: usize) -> bool {
    discrete_steps(index).is_some()
}

/// The knob position one step up or down from `value`. Drawbars and knobs
/// are unchanged: the keys step drawbars by [`notches`].
#[must_use]
pub fn step_discrete(index: usize, value: f32, up: bool) -> f32 {
    switch::step(value, discrete_steps(index), up)
}

/// Label for a switch position, or `None` for a drawbar or a knob.
#[must_use]
pub fn discrete_label(index: usize, value: f32) -> Option<&'static str> {
    let count = discrete_steps(index)?;
    let step = selector(value, count);
    Some(match index {
        P_PATCH => PATCH_NAMES[step],
        P_UPPER_SET | P_LOWER_SET => SETS[step],
        P_PERC | P_VIB_UPPER | P_VIB_LOWER => OFF_ON[step],
        P_PERC_SOFT | P_VOLUME => NORMAL_SOFT[step],
        P_PERC_FAST => ["slow", "fast"][step],
        P_PERC_THIRD => ["2nd", "3rd"][step],
        P_VIBRATO => VIBRATOS[step],
        P_LESLIE => LESLIE[step],
        P_ROTOR => ROTOR[step],
        P_KEYS => KEYS[step],
        P_SUSTAIN => SUSTAIN[step],
        _ => return None,
    })
}

/// Whether `index` is one of the 38 drawbars.
#[must_use]
pub fn is_drawbar(index: usize) -> bool {
    (P_UPPER_B..=P_PEDAL_8).contains(&index)
}

/// How many notches a control that is stored continuously but stepped by
/// the keys has across its travel — eight on a drawbar, a position each;
/// 127 on a split point, a semitone each — so notch `n` is `n / count`.
/// `None` for every other control.
#[must_use]
pub fn notches(index: usize) -> Option<u16> {
    if is_drawbar(index) {
        Some(DRAWBAR_TOP as u16)
    } else if matches!(index, P_SPLIT | P_PEDAL_SPLIT) {
        Some(127)
    } else {
        None
    }
}

/// A drawbar's position, 0-8, from its stored value.
#[must_use]
pub fn drawbar_position(value: f32) -> f64 {
    f64::from(value.clamp(0.0, 1.0)) * DRAWBAR_TOP
}

/// The stored value of drawbar position `position` (0-8).
#[must_use]
pub const fn drawbar_value(position: u8) -> f32 {
    position as f32 / DRAWBAR_TOP as f32
}

/// A split control's note, 0-127.
#[must_use]
pub fn split_note(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 127.0).round() as u8
}

/// How the KEYS control routes notes.
#[must_use]
pub(crate) fn keys_mode(value: f32) -> KeysMode {
    match selector(value, 3) {
        0 => KeysMode::Upper,
        1 => KeysMode::Channels,
        _ => KeysMode::Split,
    }
}

/// Whether a two-position switch is in its second position.
#[must_use]
pub(crate) fn is_on(value: f32) -> bool {
    selector(value, 2) == 1
}

/// The knob position of a two-position switch.
pub(crate) const fn switch_knob(on: bool) -> f32 {
    knob_for(on as usize, 2)
}

/// Whether the percussion sounds: its tablet on and the upper manual on its
/// B set, the only set it works on (V). A switch missing from a short panel
/// reads as off.
#[must_use]
pub(crate) fn percussion_on(params: &[f32]) -> bool {
    let on = |index: usize| params.get(index).is_some_and(|value| is_on(*value));
    on(P_PERC) && on(P_UPPER_SET)
}

// ── Readings ──

/// What a continuous control reads, in its own units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// A drawbar's position, 0-8, part way where it is part way.
    Drawbar(f64),
    Decibels(f64),
    Cents(f64),
    Degrees(f64),
    /// A multiple: the Leslie's ramp times.
    Times(f64),
    /// A MIDI note: a split point.
    Note(u8),
    /// At the bottom of its travel, switched out.
    Off,
}

/// The reading of continuous control `index` at `value`, or `None` where a
/// percentage of its travel is the honest reading (click, expression).
#[must_use]
pub fn reading(index: usize, value: f32) -> Option<Reading> {
    Some(match index {
        _ if is_drawbar(index) => Reading::Drawbar(drawbar_position(value)),
        P_LEAKAGE => curves::leakage_db(value).map_or(Reading::Off, Reading::Decibels),
        P_DRIVE => curves::drive_db(value).map_or(Reading::Off, Reading::Decibels),
        P_HORN_LEVEL => Reading::Decibels(curves::horn_db(value)),
        P_RAMP => Reading::Times(curves::ramp_scale(value)),
        P_SPREAD => Reading::Degrees(curves::spread_degrees(value)),
        P_TUNE => Reading::Cents(curves::tune_cents(value)),
        P_LEVEL => Reading::Decibels(curves::level_db(value)),
        P_SPLIT | P_PEDAL_SPLIT => Reading::Note(split_note(value)),
        _ => return None,
    })
}

// ── Programs ──

/// The knob position that selects program `index`.
#[must_use]
pub fn patch_knob(index: usize) -> f32 {
    switch::knob_at(index, PATCH_COUNT)
}

/// Which program a knob position selects. Total: every float lands on one.
#[must_use]
pub fn patch_index(value: f32) -> usize {
    selector(value, PATCH_COUNT)
}

/// The whole panel for the program `patch_value` selects, the performance
/// controls carried over from `current` — the panel being left, which may
/// be shorter than this one if it was saved before a control was added, in
/// which case the defaults fill the gap.
#[must_use]
pub fn params_for_patch_keeping(patch_value: f32, current: &[f32]) -> [f32; PARAM_COUNT] {
    let mut params = PATCH_PANELS[patch_index(patch_value)];
    params[P_PATCH] = patch_value;
    for index in PERFORM {
        params[index] = current.get(index).copied().unwrap_or(PARAM_DEFAULTS[index]);
    }
    params
}
