//! The organ's programs: registrations, written the way organists say them.
//!
//! A registration is the four drawbar sets and the pedal pair, which set is
//! in use on each manual, the percussion and vibrato tablets and the drive.
//! Everything else on the console — the Leslie's cabinet controls, the
//! click, the leakage — starts where a new organ's does; the performance
//! controls (`panel::PERFORM`) are never part of a program.

use crate::switch::knob_for;

use super::panel::*;
use super::registration;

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
/// Second-harmonic percussion: soft and fast, and at normal volume.
const SECOND_SOFT: Option<Perc> = Some(Perc { soft: true, fast: true, third: false });
const SECOND_LOUD: Option<Perc> = Some(Perc { soft: false, fast: true, third: false });

/// The vibrato knob's positions, by name.
const C1: usize = 3;
const V3: usize = 2;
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

/// A drawbar set as organists write it, `"88 8000 000"`. Read when the bank
/// is built, so a typo is a build error, not a wrong sound.
const fn bars(text: &str) -> [u8; DRAWBARS] {
    match registration::parse::<DRAWBARS>(text) {
        Ok(bars) => bars,
        Err(_) => panic!("a drawbar set is nine digits, 0 to 8"),
    }
}

/// What a row does not say: the B sets in use, full organ on the upper A#
/// key for a contrast, flutes on the lower, the 16' pedal at 5 and the 8'
/// out (organists' "x0"), no percussion, the vibrato knob on C3 with both
/// tablets off, clean.
const PLAIN: Registration = Registration {
    name: "",
    upper_b: bars("00 8000 000"),
    upper_a: bars("88 8888 888"),
    lower_b: bars("00 8800 000"),
    lower_a: bars("00 8000 000"),
    pedal: [5, 0],
    upper_on_b: true,
    lower_on_b: true,
    perc: None,
    vibrato: C3,
    vib_upper: false,
    vib_lower: false,
    drive: 0.0,
};

/// The factory programs, in order.
///
/// First the registrations players are known for, named for the sound and
/// not the player (E: the drawbar settings are the ones organists pass
/// round, HammondWiki's PopularDrawbarRegistrations and
/// StandardJazzRegistrations — folklore-grade). Then the B-3's own nine
/// preset keys, each upper preset with the lower preset of the same key
/// (V: the service manual's Table IV).
pub(crate) const BANK: &[Registration] = &[
    Registration { name: "Jazz Trio", upper_b: bars("88 8000 000"), lower_b: bars("83 8000 000"), perc: FOUR_UP, vib_upper: true, ..PLAIN },
    Registration { name: "Gospel Shout", upper_b: bars("88 8000 008"), vib_upper: true, ..PLAIN },
    Registration { name: "Blues", upper_b: bars("88 8800 000"), vib_upper: true, ..PLAIN },
    Registration { name: "Memphis Soul", upper_b: bars("88 8630 000"), perc: SECOND_SOFT, ..PLAIN },
    Registration { name: "Onions", upper_b: bars("88 8800 000"), upper_a: bars("80 8800 008"), ..PLAIN },
    Registration { name: "Hard Rock", upper_b: bars("88 8000 000"), perc: SECOND_LOUD, vibrato: C1, vib_upper: true, drive: 0.6, ..PLAIN },
    Registration { name: "Whiter Shade", upper_b: bars("80 0808 000"), vib_upper: true, vib_lower: true, ..PLAIN },
    Registration { name: "Soul Jazz", upper_b: bars("88 8110 000"), perc: SECOND_SOFT, vib_upper: true, ..PLAIN },
    Registration { name: "Modern Jazz", upper_b: bars("88 8400 080"), perc: FOUR_UP, vib_upper: true, ..PLAIN },
    Registration { name: "Gospel Comp", upper_b: bars("86 8600 006"), vib_upper: true, ..PLAIN },
    Registration { name: "Full Organ", upper_b: bars("88 8888 888"), lower_b: bars("88 8800 000"), vib_upper: true, vib_lower: true, drive: 0.3, ..PLAIN },
    Registration { name: "Ballad", upper_b: bars("00 8000 000"), lower_b: bars("00 6600 000"), vib_upper: true, ..PLAIN },
    Registration { name: "Theatre Tibia", upper_b: bars("80 0800 000"), vibrato: V3, vib_upper: true, ..PLAIN },
    Registration { name: "Bossa", upper_b: bars("80 0000 000"), perc: SECOND_LOUD, ..PLAIN },
    Registration { name: "Prog Pad", upper_b: bars("33 6866 330"), perc: SECOND_SOFT, vib_upper: true, ..PLAIN },
    Registration { name: "Bright Flutes", upper_b: bars("80 0008 888"), vib_upper: true, ..PLAIN },
    Registration { name: "Big Chords", upper_b: bars("84 8848 448"), vib_upper: true, ..PLAIN },
    Registration { name: "Groove", upper_b: bars("88 8804 664"), vib_upper: true, ..PLAIN },
    Registration { name: "Dark Rock", upper_b: bars("88 0000 000"), drive: 0.4, ..PLAIN },
    Registration { name: "Stopped Flute", upper_b: bars("00 5320 000"), lower_b: bars("00 4545 440"), ..PLAIN },
    Registration { name: "Dulciana", upper_b: bars("00 4432 000"), lower_b: bars("00 4423 220"), ..PLAIN },
    Registration { name: "French Horn", upper_b: bars("00 8740 000"), lower_b: bars("00 7373 430"), ..PLAIN },
    Registration { name: "Salicional", upper_b: bars("00 4544 222"), lower_b: bars("00 4544 220"), ..PLAIN },
    Registration { name: "Flutes 8' & 4'", upper_b: bars("00 5403 000"), lower_b: bars("00 6644 322"), ..PLAIN },
    Registration { name: "Oboe Horn", upper_b: bars("00 4675 300"), lower_b: bars("00 5642 200"), ..PLAIN },
    Registration { name: "Swell Diapason", upper_b: bars("00 5644 320"), lower_b: bars("00 6845 433"), ..PLAIN },
    Registration { name: "Trumpet", upper_b: bars("00 6876 540"), lower_b: bars("00 8030 000"), ..PLAIN },
    Registration { name: "Full Swell", upper_b: bars("32 7645 222"), lower_b: bars("42 7866 244"), ..PLAIN },
];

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
