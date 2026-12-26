//! What the panel calls every control, what each switch position reads,
//! and what each knob reads in its own units.
//!
//! Names carry their block's prefix — `a pos`, `f1 cut`, `e2 atk`,
//! `m7 amt` — because the matrix's destination list, the status line, the
//! face and the Deck all show a knob without its section.

use super::alloc::VoiceMode;
use super::bank;
use super::curves;
use super::filter::{self, Kind};
use super::formant;
use super::lfo::{Mode, Shape, DIVISIONS};
use super::matrix::{destination, Source};
use super::panel::*;
use super::route::{Mode as FilterMode, Route};
use super::sub_noise::{NoiseKind, SUB_LABELS};
use super::table::factory;
use super::warp::{Hq, Shaping, Warp};
use crate::reading::Reading;
use crate::switch::selector;

macro_rules! osc_names {
    ($($o:literal)*) => {
        [$([
            concat!($o, " on"), concat!($o, " table"), concat!($o, " pos"), concat!($o, " warp"),
            concat!($o, " w amt"), concat!($o, " unison"), concat!($o, " detune"), concat!($o, " level"),
            concat!($o, " blend"), concat!($o, " spread"), concat!($o, " width"), concat!($o, " pan"),
            concat!($o, " phase"), concat!($o, " ph rnd"), concat!($o, " oct"), concat!($o, " semi"),
            concat!($o, " fine"), concat!($o, " frames"), concat!($o, " hq"), concat!($o, " route"),
        ]),*]
    };
}

macro_rules! filter_names {
    ($($f:literal)*) => {
        [$([
            concat!("f", $f, " on"), concat!("f", $f, " type"), concat!("f", $f, " cut"), concat!("f", $f, " res"),
            concat!("f", $f, " drive"), concat!("f", $f, " key"), concat!("f", $f, " mix"), concat!("f", $f, " pan"),
        ]),*]
    };
}

const OSC_NAMES: [[&str; osc::COUNT]; OSCS] = osc_names!("a" "b");
/// The sub's and the noise's controls, from their first.
const SIDE_CONTROLS: usize = 6;
const SUB_NAMES: [&str; SIDE_CONTROLS] = ["s on", "s wave", "s oct", "s level", "s pan", "s route"];
const NOISE_NAMES: [&str; SIDE_CONTROLS] = ["n on", "n type", "n colour", "n level", "n pan", "n route"];
const FILTER_NAMES: [[&str; filt::COUNT]; FILTERS] = filter_names!(1 2);
macro_rules! env_names {
    ($($e:literal)*) => {
        [$([
            concat!("e", $e, " dly"), concat!("e", $e, " atk"), concat!("e", $e, " hold"), concat!("e", $e, " dec"),
            concat!("e", $e, " sus"), concat!("e", $e, " rel"), concat!("e", $e, " a crv"), concat!("e", $e, " drcrv"),
        ]),*]
    };
}

macro_rules! lfo_names {
    ($($l:literal)*) => {
        [$([
            concat!("l", $l, " shape"), concat!("l", $l, " rate"), concat!("l", $l, " sync"), concat!("l", $l, " div"),
            concat!("l", $l, " mode"), concat!("l", $l, " phase"), concat!("l", $l, " rise"), concat!("l", $l, " smth"),
        ]),*]
    };
}

const ENV_NAMES: [[&str; env::COUNT]; ENVS] = env_names!(1 2 3);
const LFO_NAMES: [[&str; lfo::COUNT]; LFOS] = lfo_names!(1 2 3 4);
/// Named for what Init maps them to (see `bank::Patch::init`).
const MACRO_NAMES: [&str; MACROS] = ["m1 tone", "m2 morph", "m3 width", "m4 speed"];
const VOICE_NAMES: [&str; 7] = ["poly", "mode", "glide", "glide md", "bend", "vel amp", "volume"];

macro_rules! slot_names {
    ($($n:literal)*) => {
        [$([
            concat!("m", $n, " src"),
            concat!("m", $n, " dest"),
            concat!("m", $n, " amt"),
            concat!("m", $n, " via"),
            concat!("m", $n, " vamt"),
            concat!("m", $n, " pol"),
            concat!("m", $n, " on"),
        ]),*]
    };
}

const SLOT_NAMES: [[&str; slot::COUNT]; SLOTS] =
    slot_names!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);

/// Every control's name, in panel order.
pub const PARAM_NAMES: [&str; PARAM_COUNT] = names();

const fn names() -> [&'static str; PARAM_COUNT] {
    let mut names = [""; PARAM_COUNT];
    names[P_PATCH] = "patch";
    let mut i = 0;
    while i < OSCS * osc::COUNT {
        names[osc_param(i / osc::COUNT, i % osc::COUNT)] = OSC_NAMES[i / osc::COUNT][i % osc::COUNT];
        i += 1;
    }
    i = 0;
    while i < SIDE_CONTROLS {
        names[P_SUB_ON + i] = SUB_NAMES[i];
        names[P_NOISE_ON + i] = NOISE_NAMES[i];
        i += 1;
    }
    i = 0;
    while i < FILTERS * filt::COUNT {
        names[filter_param(i / filt::COUNT, i % filt::COUNT)] = FILTER_NAMES[i / filt::COUNT][i % filt::COUNT];
        i += 1;
    }
    names[P_FILTER_MODE] = "f mode";
    names[P_FILTER_BALANCE] = "f bal";
    i = 0;
    while i < ENVS * env::COUNT {
        names[env_param(i / env::COUNT, i % env::COUNT)] = ENV_NAMES[i / env::COUNT][i % env::COUNT];
        i += 1;
    }
    i = 0;
    while i < LFOS * lfo::COUNT {
        names[lfo_param(i / lfo::COUNT, i % lfo::COUNT)] = LFO_NAMES[i / lfo::COUNT][i % lfo::COUNT];
        i += 1;
    }
    i = 0;
    while i < MACROS {
        names[macro_param(i)] = MACRO_NAMES[i];
        i += 1;
    }
    i = 0;
    while i < SLOTS * slot::COUNT {
        names[slot_param(i / slot::COUNT, i % slot::COUNT)] = SLOT_NAMES[i / slot::COUNT][i % slot::COUNT];
        i += 1;
    }
    i = 0;
    while i < 7 {
        names[P_POLY + i] = VOICE_NAMES[i];
        i += 1;
    }
    names
}

const OFF_ON: [&str; 2] = ["off", "on"];
const COUNTS: [&str; 25] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20",
    "21", "22", "23", "24",
];
const OCTAVE_LABELS: [&str; OCTAVES] = ["-3", "-2", "-1", "0", "+1", "+2", "+3"];
const SEMI_LABELS: [&str; SEMITONES] = [
    "-12", "-11", "-10", "-9", "-8", "-7", "-6", "-5", "-4", "-3", "-2", "-1", "0", "+1", "+2", "+3", "+4", "+5", "+6",
    "+7", "+8", "+9", "+10", "+11", "+12",
];

/// What switch or selector `index` reads at `value`, or `None` for a knob.
#[must_use]
pub fn discrete_label(index: usize, value: f32) -> Option<&'static str> {
    let count = steps(index)?;
    let at = selector(value, count);
    if let Some((_, field)) = slot_of(index) {
        return Some(match field {
            slot::SOURCE | slot::VIA => Source::LABELS[at],
            slot::DEST => destination(value).map_or("none", |dest| PARAM_NAMES[dest]),
            slot::POLARITY => ["uni", "bi"][at],
            _ => OFF_ON[at],
        });
    }
    if let Some((o, field)) = osc_of(index) {
        return Some(match field {
            osc::TABLE => factory::NAMES[at],
            osc::WARP => Warp::ALL[at].label(o),
            osc::UNISON => COUNTS[at + 1],
            osc::OCT => OCTAVE_LABELS[at],
            osc::SEMI => SEMI_LABELS[at],
            osc::FRAMES => ["smooth", "stepped"][at],
            osc::HQ => Hq::LABELS[at],
            osc::ROUTE => Route::LABELS[at],
            _ => OFF_ON[at],
        });
    }
    if let Some((_, field)) = filter_of(index) {
        return Some(if field == filt::TYPE { Kind::LABELS[at] } else { OFF_ON[at] });
    }
    if let Some((_, field)) = lfo_of(index) {
        return Some(match field {
            lfo::SHAPE => Shape::LABELS[at],
            lfo::DIVISION => DIVISIONS[at].0,
            lfo::MODE => Mode::LABELS[at],
            _ => OFF_ON[at],
        });
    }
    Some(match index {
        P_PATCH => bank::PATCH_NAMES[at],
        P_SUB_SHAPE => SUB_LABELS[at],
        P_SUB_OCT => ["-1 oct", "-2 oct"][at],
        P_NOISE_TYPE => NoiseKind::LABELS[at],
        P_SUB_ROUTE | P_NOISE_ROUTE => Route::LABELS[at],
        P_FILTER_MODE => FilterMode::LABELS[at],
        P_POLY => COUNTS[at + 1],
        P_VOICE_MODE => VoiceMode::LABELS[at],
        P_GLIDE_MODE => ["always", "legato"][at],
        P_BEND => COUNTS[at],
        _ => OFF_ON[at],
    })
}

/// The frame, counted from 1, that a position knob at `position` stands
/// nearest in a table of `frames`.
#[must_use]
pub fn frame_number(position: f32, frames: usize) -> usize {
    (f64::from(position) * frames.saturating_sub(1) as f64).round() as usize + 1
}

/// What knob `index` reads, in its own units, on `params`; `None` where a
/// percentage of its travel is the honest reading.
#[must_use]
pub fn reading(params: &[f32], index: usize) -> Option<Reading> {
    let value = *params.get(index)?;
    if let Some((o, field)) = osc_of(index) {
        return match field {
            osc::POS => {
                let frames = factory::FRAMES[super::factory_table(params, o)];
                Some(Reading::Frame { at: frame_number(value, frames), of: frames })
            }
            // The knob's own setting: what sync is held to on a high note
            // is the band's business, not the knob's.
            osc::WARP_AMOUNT => Shaping::new(warp_of(params, o), f64::from(value), f64::INFINITY).reading(),
            osc::DETUNE => Some(Reading::Cents(curves::detune_cents(value))),
            osc::FINE => Some(Reading::Cents(curves::fine_cents(value))),
            osc::PAN => Some(Reading::Pan(curves::bipolar(value))),
            osc::PHASE => Some(Reading::Degrees(f64::from(value) * 360.0)),
            _ => None,
        };
    }
    if let Some((n, field)) = filter_of(index) {
        return match field {
            // A formant filter's corner is where along the vowels it sits.
            filt::CUTOFF if kind_of(params, n) == Kind::Formant => {
                let (from, to, toward) = formant::vowels_at(filter::formant_morph(curves::cutoff_hz(value)));
                Some(Reading::Vowel { from, to, toward })
            }
            filt::CUTOFF => Some(Reading::Hertz(curves::cutoff_hz(value))),
            filt::DRIVE => Some(if value > 0.0 { Reading::Decibels(curves::drive_db(value)) } else { Reading::Off }),
            filt::PAN => Some(Reading::Pan(curves::bipolar(value))),
            _ => None,
        };
    }
    if let Some((_, field)) = env_of(index) {
        return match field {
            env::SUSTAIN => None,
            env::ATTACK_CURVE | env::FALL_CURVE => Some(Reading::Signed(curves::bipolar(value))),
            _ => Some(Reading::Seconds(curves::segment_seconds(value))),
        };
    }
    if let Some((_, field)) = lfo_of(index) {
        return match field {
            lfo::RATE => Some(Reading::Hertz(curves::lfo_hz(value))),
            lfo::PHASE => Some(Reading::Degrees(f64::from(value) * 360.0)),
            lfo::RISE => Some(Reading::Seconds(curves::rise_seconds(value))),
            lfo::SMOOTH => Some(Reading::Seconds(curves::smooth_seconds(value))),
            _ => None,
        };
    }
    if let Some((_, field)) = slot_of(index) {
        return (field == slot::AMOUNT).then(|| Reading::Signed(curves::bipolar(value)));
    }
    match index {
        P_SUB_PAN | P_NOISE_PAN => Some(Reading::Pan(curves::bipolar(value))),
        P_NOISE_COLOUR => Some(Reading::Signed(curves::bipolar(value))),
        // The balance only leans with the filters side by side.
        P_FILTER_BALANCE if filter_mode(params) == FilterMode::Serial => Some(Reading::Off),
        P_FILTER_BALANCE => Some(Reading::Signed(curves::bipolar(value))),
        P_GLIDE => Some(Reading::Seconds(curves::glide_seconds(value))),
        P_VOLUME => Some(curves::volume_db(value).map_or(Reading::Off, Reading::Decibels)),
        _ => None,
    }
}
