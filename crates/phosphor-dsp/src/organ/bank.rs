//! The organ's programs: registrations, written the way organists say them.
//!
//! A registration is the four drawbar sets and the pedal pair, which set is
//! in use on each manual, the percussion and vibrato tablets and the drive.
//! Everything else on the console — the Leslie's cabinet controls, the
//! click, the leakage — starts where a new organ's does; the performance
//! controls (`panel::PERFORM`) are never part of a program.

use crate::switch::knob_for;

use super::panel::*;

/// The percussion tablets, when percussion is on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Perc {
    pub soft: bool,
    pub fast: bool,
    pub third: bool,
}

/// "Four up": percussion on, soft, fast, third — the jazz organist's
/// setting, with all four tablets up (HammondWiki, FourUp).
const FOUR_UP: Option<Perc> = Some(Perc { soft: true, fast: true, third: true });

/// The vibrato knob's positions, V1 to C3.
const C3: usize = 5;

pub(crate) struct Registration {
    pub name: &'static str,
    pub upper_b: [u8; DRAWBARS],
    pub upper_a: [u8; DRAWBARS],
    pub lower_b: [u8; DRAWBARS],
    pub lower_a: [u8; DRAWBARS],
    pub pedal: [u8; 2],
    /// Whether the upper manual plays its B set (the A# set otherwise); the
    /// same for the lower.
    pub upper_on_b: bool,
    pub lower_on_b: bool,
    pub perc: Option<Perc>,
    pub vibrato: usize,
    pub vib_upper: bool,
    pub vib_lower: bool,
    /// The drive knob, 0 clean.
    pub drive: f32,
}

/// A drawbar set as organists write it, `"88 8000 000"`: nine digits 0-8,
/// spaces anywhere. Checked when the bank is built, so a typo is a build
/// error, not a wrong sound.
const fn bars(text: &str) -> [u8; DRAWBARS] {
    let bytes = text.as_bytes();
    let mut out = [0; DRAWBARS];
    let (mut i, mut n) = (0, 0);
    while i < bytes.len() {
        let b = bytes[i];
        if b != b' ' {
            assert!(b >= b'0' && b <= b'8', "a drawbar goes 0 to 8");
            assert!(n < DRAWBARS, "nine drawbars to a set");
            out[n] = b - b'0';
            n += 1;
        }
        i += 1;
    }
    assert!(n == DRAWBARS, "nine drawbars to a set");
    out
}

/// The factory programs, in order.
pub(crate) const BANK: &[Registration] = &[Registration {
    name: "Jazz Trio",
    upper_b: bars("88 8000 000"),
    upper_a: bars("88 8888 888"),
    lower_b: bars("83 8000 000"),
    lower_a: bars("00 8080 000"),
    pedal: [5, 0],
    upper_on_b: true,
    lower_on_b: true,
    perc: FOUR_UP,
    vibrato: C3,
    vib_upper: true,
    vib_lower: false,
    drive: 0.0,
}];

pub const PATCH_COUNT: usize = BANK.len();

pub const PATCH_NAMES: [&str; PATCH_COUNT] = {
    let mut names = [""; PATCH_COUNT];
    let mut i = 0;
    while i < PATCH_COUNT {
        names[i] = BANK[i].name;
        i += 1;
    }
    names
};

/// Where every control starts on a new organ that a registration does not
/// set: the rotors on slow, the cabinet and console at their middles, the
/// leakage at −40 dB, the expression pedal open, the keys all on the upper
/// manual with the splits at C4 and C3, in tune, the sustain pedal doing
/// nothing.
const fn panel_of(reg: &Registration, index: usize) -> [f32; PARAM_COUNT] {
    let mut p = [0.0; PARAM_COUNT];
    p[P_PATCH] = knob_for(index, PATCH_COUNT);
    let mut bar = 0;
    while bar < DRAWBARS {
        p[P_UPPER_B + bar] = drawbar_value(reg.upper_b[bar]);
        p[P_UPPER_A + bar] = drawbar_value(reg.upper_a[bar]);
        p[P_LOWER_B + bar] = drawbar_value(reg.lower_b[bar]);
        p[P_LOWER_A + bar] = drawbar_value(reg.lower_a[bar]);
        bar += 1;
    }
    p[P_PEDAL_16] = drawbar_value(reg.pedal[0]);
    p[P_PEDAL_8] = drawbar_value(reg.pedal[1]);
    p[P_UPPER_SET] = switch_knob(reg.upper_on_b);
    p[P_LOWER_SET] = switch_knob(reg.lower_on_b);
    let perc = match reg.perc {
        Some(perc) => perc,
        None => Perc { soft: false, fast: false, third: false },
    };
    p[P_PERC] = switch_knob(reg.perc.is_some());
    p[P_PERC_SOFT] = switch_knob(perc.soft);
    p[P_PERC_FAST] = switch_knob(perc.fast);
    p[P_PERC_THIRD] = switch_knob(perc.third);
    p[P_VIBRATO] = knob_for(reg.vibrato, VIBRATOS.len());
    p[P_VIB_UPPER] = switch_knob(reg.vib_upper);
    p[P_VIB_LOWER] = switch_knob(reg.vib_lower);
    p[P_LESLIE] = knob_for(1, LESLIE.len());
    p[P_ROTOR] = switch_knob(false);
    p[P_HORN_LEVEL] = 0.5;
    p[P_RAMP] = 0.5;
    p[P_SPREAD] = 1.0;
    p[P_CLICK] = 0.5;
    p[P_LEAKAGE] = 2.0 / 3.0;
    p[P_DRIVE] = reg.drive;
    p[P_EXPRESSION] = 1.0;
    p[P_VOLUME] = switch_knob(false);
    p[P_LEVEL] = 0.5;
    p[P_KEYS] = knob_for(0, 3);
    p[P_SPLIT] = 60.0 / 127.0;
    p[P_PEDAL_SPLIT] = 48.0 / 127.0;
    p[P_TUNE] = 0.5;
    p[P_SUSTAIN] = switch_knob(false);
    p
}

/// Every program's whole panel.
pub(crate) const PATCH_PANELS: [[f32; PARAM_COUNT]; PATCH_COUNT] = {
    let mut panels = [[0.0; PARAM_COUNT]; PATCH_COUNT];
    let mut i = 0;
    while i < PATCH_COUNT {
        panels[i] = panel_of(&BANK[i], i);
        i += 1;
    }
    panels
};
