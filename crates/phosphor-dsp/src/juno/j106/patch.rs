//! The Juno-106's factory bank: 128 patches, A11 to B88, in the
//! instrument's own bytes, and their names.
//!
//! The bytes are `patches.bin`, beside this file, written by
//! `examples/j106_rom.rs`, whose doc carries where they came from and the
//! checks they pass. Each patch is the eighteen-byte payload of the
//! instrument's patch dump: sixteen sliders, 0-127, then two switch bytes.

use crate::switch::knob_for;

use super::library;
use super::panel::{
    PARAM_COUNT, P_ATTACK, P_CHORUS, P_CUTOFF, P_DCO_LFO, P_DECAY, P_ENV_MOD, P_ENV_POLARITY, P_HPF,
    P_KEY_FOLLOW, P_LEVEL, P_LFO_DELAY, P_LFO_RATE, P_NOISE, P_PATCH, P_PULSE, P_PWM, P_PWM_MODE,
    P_RANGE, P_RELEASE, P_RESO, P_SAW, P_SUB, P_SUSTAIN, P_VCA_MODE, P_VCF_LFO,
};

/// The 128 factory patches (A11 to B88), first so existing songs keep their
/// indices.
pub const FACTORY_COUNT: usize = 128;
/// Two factory groups, A and B, of eight banks each.
pub const FACTORY_BANKS: usize = 16;
pub const PATCHES_PER_BANK: usize = 8;
/// Factory patches plus the built-in library banks.
pub const PATCH_COUNT: usize = FACTORY_COUNT + library::COUNT;
/// Factory banks A1..B8 followed by the library banks.
pub const BANK_COUNT: usize = FACTORY_BANKS + library::BANKS;

/// Patches in each bank, A1..B8 then the library banks.
pub const BANK_SIZES: [usize; BANK_COUNT] = {
    let mut sizes = [PATCHES_PER_BANK; BANK_COUNT];
    let mut b = 0;
    while b < library::BANKS {
        sizes[FACTORY_BANKS + b] = library::SIZES[b];
        b += 1;
    }
    sizes
};

const FACTORY_BANK_NAMES: [&str; FACTORY_BANKS] = [
    "A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8",
];

/// Each bank's name, in order.
pub const BANK_NAMES: [&str; BANK_COUNT] = {
    let mut names = [""; BANK_COUNT];
    let mut b = 0;
    while b < FACTORY_BANKS {
        names[b] = FACTORY_BANK_NAMES[b];
        b += 1;
    }
    let mut b = 0;
    while b < library::BANKS {
        names[FACTORY_BANKS + b] = library::BANK_NAMES[b];
        b += 1;
    }
    names
};

/// Bank `bank`'s name: `A1`..`B8` for the factory groups, then each
/// library bank's own name.
#[must_use]
pub fn bank_name(bank: usize) -> &'static str {
    BANK_NAMES[bank]
}

/// Bytes per patch: sixteen sliders and two switch bytes.
pub(super) const PATCH_BYTES: usize = 18;

const ROM: &[u8; FACTORY_COUNT * PATCH_BYTES] = include_bytes!("patches.bin");

// ── The byte map ──
//
// From the patch dump's documentation (Cassidy and Savoie, 1994) with one
// correction: that text has the second switch byte's bits 1 and 2 the wrong
// way round. The firmware's own variables, and the factory organs that set
// bit 2 with the VCA on GATE, settle it as written here.

/// The parameter each of the sixteen sliders loads, in the dump's order.
pub(super) const SLIDERS: [usize; 16] = [
    P_LFO_RATE, P_LFO_DELAY, P_DCO_LFO, P_PWM, P_NOISE, P_CUTOFF, P_RESO, P_ENV_MOD,
    P_VCF_LFO, P_KEY_FOLLOW, P_LEVEL, P_ATTACK, P_DECAY, P_SUSTAIN, P_RELEASE, P_SUB,
];

/// First switch byte: one of bits 0-2 for 16', 8' or 4'.
pub(super) const SW1_RANGE: [u8; 3] = [1 << 0, 1 << 1, 1 << 2];
pub(super) const SW1_PULSE: u8 = 1 << 3;
pub(super) const SW1_SAW: u8 = 1 << 4;
/// Set when the chorus is *off*.
pub(super) const SW1_CHORUS_OFF: u8 = 1 << 5;
/// Set for chorus I, clear for II.
pub(super) const SW1_CHORUS_I: u8 = 1 << 6;
/// Second switch byte: PWM from the slider rather than the LFO.
pub(super) const SW2_PWM_MANUAL: u8 = 1 << 0;
pub(super) const SW2_ENV_INVERT: u8 = 1 << 1;
pub(super) const SW2_VCA_GATE: u8 = 1 << 2;
/// Bits 3-4 hold the HPF the other way up: 3 is position 0, 0 is position 3.
pub(super) const SW2_HPF_SHIFT: u32 = 3;

const fn flag(byte: u8, mask: u8) -> usize {
    (byte & mask != 0) as usize
}

/// The range switch's position, 0-2. The bank sets exactly one bit, which
/// the generator checks; 8' is the answer for a byte that does not.
pub(super) const fn range_of(sw1: u8) -> usize {
    if sw1 & SW1_RANGE[0] != 0 {
        0
    } else if sw1 & SW1_RANGE[2] != 0 {
        2
    } else {
        1
    }
}

/// The chorus as stored: 0 off, 1 I, 2 II. I+II cannot be stored.
pub(super) const fn chorus_of(sw1: u8) -> usize {
    if sw1 & SW1_CHORUS_OFF != 0 {
        0
    } else if sw1 & SW1_CHORUS_I != 0 {
        1
    } else {
        2
    }
}

/// One factory patch as a panel. The performance controls are left at zero:
/// a patch does not hold them, and whoever loads one says what they are.
const fn decode(patch: usize) -> [f32; PARAM_COUNT] {
    let at = patch * PATCH_BYTES;
    let mut panel = [0.0f32; PARAM_COUNT];
    panel[P_PATCH] = knob_for(patch, PATCH_COUNT);
    let mut slider = 0;
    while slider < SLIDERS.len() {
        panel[SLIDERS[slider]] = ROM[at + slider] as f32 / 127.0;
        slider += 1;
    }
    let (sw1, sw2) = (ROM[at + 16], ROM[at + 17]);
    panel[P_RANGE] = knob_for(range_of(sw1), 3);
    panel[P_PULSE] = knob_for(flag(sw1, SW1_PULSE), 2);
    panel[P_SAW] = knob_for(flag(sw1, SW1_SAW), 2);
    panel[P_CHORUS] = knob_for(chorus_of(sw1), 4);
    panel[P_PWM_MODE] = knob_for(flag(sw2, SW2_PWM_MANUAL), 2);
    panel[P_ENV_POLARITY] = knob_for(flag(sw2, SW2_ENV_INVERT), 2);
    panel[P_VCA_MODE] = knob_for(flag(sw2, SW2_VCA_GATE), 2);
    panel[P_HPF] = knob_for(3 - ((sw2 >> SW2_HPF_SHIFT) & 3) as usize, 4);
    panel
}

const fn decode_all() -> [[f32; PARAM_COUNT]; FACTORY_COUNT] {
    let mut out = [[0.0; PARAM_COUNT]; FACTORY_COUNT];
    let mut patch = 0;
    while patch < FACTORY_COUNT {
        out[patch] = decode(patch);
        patch += 1;
    }
    out
}

/// Every factory patch decoded once, when the crate is compiled: loading
/// one is a copy.
pub(super) const PATCH_PANELS: [[f32; PARAM_COUNT]; FACTORY_COUNT] = decode_all();

/// Patch `index` as a panel: a copy for A11..B88, decoded in place for the
/// library banks.
pub(super) fn patch_panel(index: usize) -> [f32; PARAM_COUNT] {
    if index < FACTORY_COUNT {
        PATCH_PANELS[index]
    } else {
        library::panel(index - FACTORY_COUNT, knob_for(index, PATCH_COUNT))
    }
}

/// One patch's eighteen bytes as the bank holds them.
#[cfg(test)]
pub(super) fn rom_bytes(patch: usize) -> &'static [u8] {
    &ROM[patch * PATCH_BYTES..(patch + 1) * PATCH_BYTES]
}

#[cfg(test)]
pub(super) fn rom() -> &'static [u8] {
    ROM
}

// ── Names ──
//
// The factory names as synthmania lists them, which Edy Hinzen's pages give
// as the origin of the list (http://www.hinzen.de/midi/juno-106/misc/,
// "Names for the original factory patches"). Two spellings are corrected,
// "Pizzacato" and "Tremelo". The list marks a few patches as meant to be
// played a particular way — an octave up or down, in unison, low chords —
// and those notes are the `hint` column rather than part of the name. The
// instrument stores none of that, so a hint is advice for the player and is
// never applied on its own.

/// How a factory patch was voiced to be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    Unison,
    OctaveUp,
    OctaveDown,
    LowChords,
}

impl Hint {
    /// The advice, in words for the player.
    #[must_use]
    pub fn advice(self) -> &'static str {
        match self {
            Self::Unison => "voiced for UNISON: set assign to UNISON",
            Self::OctaveUp => "voiced to be played an octave up",
            Self::OctaveDown => "voiced to be played an octave down",
            Self::LowChords => "voiced for low chords",
        }
    }
}

/// One row of the factory list.
struct Factory {
    number: &'static str,
    name: &'static str,
    /// Number and name, cut to the twelve columns the editor gives a label.
    label: &'static str,
    hint: Option<Hint>,
}

const fn row(number: &'static str, name: &'static str, label: &'static str) -> Factory {
    Factory { number, name, label, hint: None }
}

const fn hinted(number: &'static str, name: &'static str, label: &'static str, hint: Hint) -> Factory {
    Factory { number, name, label, hint: Some(hint) }
}

const FACTORY: [Factory; FACTORY_COUNT] = [
    row("A11", "Brass", "A11 BRASS"),
    row("A12", "Brass Swell", "A12 BRASS SW"),
    row("A13", "Trumpet", "A13 TRUMPET"),
    row("A14", "Flutes", "A14 FLUTES"),
    row("A15", "Moving Strings", "A15 MOV STRS"),
    row("A16", "Brass & Strings", "A16 BRS+STRS"),
    row("A17", "Choir", "A17 CHOIR"),
    row("A18", "Piano I", "A18 PIANO I"),
    row("A21", "Organ I", "A21 ORGAN I"),
    row("A22", "Organ II", "A22 ORGAN II"),
    row("A23", "Combo Organ", "A23 CMBO ORG"),
    row("A24", "Calliope", "A24 CALLIOPE"),
    row("A25", "Donald Pluck", "A25 D. PLUCK"),
    hinted("A26", "Celeste", "A26 CELESTE", Hint::OctaveUp),
    row("A27", "Elect. Piano I", "A27 E.PNO I"),
    row("A28", "Elect. Piano II", "A28 E.PNO II"),
    hinted("A31", "Clock Chimes", "A31 CLK CHIM", Hint::OctaveUp),
    row("A32", "Steel Drums", "A32 STEEL DR"),
    row("A33", "Xylophone", "A33 XYLOPHON"),
    row("A34", "Brass III", "A34 BRS III"),
    row("A35", "Fanfare", "A35 FANFARE"),
    row("A36", "Strings III", "A36 STRS III"),
    row("A37", "Pizzicato", "A37 PIZZICAT"),
    row("A38", "High Strings", "A38 HI STRS"),
    row("A41", "Bass Clarinet", "A41 BASS CLR"),
    row("A42", "English Horn", "A42 ENG HORN"),
    row("A43", "Brass Ensemble", "A43 BRS ENS"),
    row("A44", "Guitar", "A44 GUITAR"),
    row("A45", "Koto", "A45 KOTO"),
    row("A46", "Dark Pluck", "A46 DK PLUCK"),
    row("A47", "Funky I", "A47 FUNK I"),
    hinted("A48", "Synth Bass I", "A48 SYNBS I", Hint::Unison),
    row("A51", "Lead I", "A51 LEAD I"),
    row("A52", "Lead II", "A52 LEAD II"),
    row("A53", "Lead III", "A53 LEAD III"),
    row("A54", "Funky II", "A54 FUNK II"),
    row("A55", "Synth Bass II", "A55 SYNBS II"),
    row("A56", "Funky III", "A56 FUNK III"),
    row("A57", "Thud Wah", "A57 THUD WAH"),
    row("A58", "Going Up", "A58 GOING UP"),
    row("A61", "Piano II", "A61 PIANO II"),
    row("A62", "Clav.", "A62 CLAV"),
    row("A63", "Frontier Organ", "A63 FRNT ORG"),
    hinted("A64", "Snare Drum", "A64 SNARE", Hint::Unison),
    hinted("A65", "Tom Toms", "A65 TOM TOMS", Hint::Unison),
    hinted("A66", "Timpani", "A66 TIMPANI", Hint::Unison),
    row("A67", "Shaker", "A67 SHAKER"),
    row("A68", "Synth Pad", "A68 SYN PAD"),
    row("A71", "Sweep I", "A71 SWEEP I"),
    row("A72", "Pluck Sweep", "A72 PLK SWP"),
    row("A73", "Repeater", "A73 REPEATER"),
    row("A74", "Sweep II", "A74 SWEEP II"),
    row("A75", "Pluck Bell", "A75 PLK BELL"),
    row("A76", "Dark Synth Piano", "A76 DK S.PNO"),
    row("A77", "Sustainer", "A77 SUSTAINR"),
    row("A78", "Wah Release", "A78 WAH REL"),
    hinted("A81", "Gong", "A81 GONG", Hint::LowChords),
    row("A82", "Resonance Funk", "A82 RES FUNK"),
    hinted("A83", "Drum Booms", "A83 DRM BOOM", Hint::OctaveDown),
    row("A84", "Dust Storm", "A84 DUST STM"),
    row("A85", "Rocket Men", "A85 ROCKET M"),
    row("A86", "Hand Claps", "A86 HANDCLAP"),
    row("A87", "F X Sweep", "A87 FX SWEEP"),
    row("A88", "Caverns", "A88 CAVERNS"),
    row("B11", "Strings", "B11 STRINGS"),
    row("B12", "Violin", "B12 VIOLIN"),
    row("B13", "Chorus Vibes", "B13 CHO VIBE"),
    row("B14", "Organ 1", "B14 ORGAN 1"),
    row("B15", "Harpsichord 1", "B15 HARPSI 1"),
    row("B16", "Recorder", "B16 RECORDER"),
    row("B17", "Perc. Pluck", "B17 PERC PLK"),
    row("B18", "Noise Sweep", "B18 NOISE SW"),
    row("B21", "Space Chimes", "B21 SP CHIME"),
    row("B22", "Nylon Guitar", "B22 NYLON GT"),
    row("B23", "Orchestral Pad", "B23 ORCH PAD"),
    row("B24", "Bright Pluck", "B24 BRT PLCK"),
    row("B25", "Organ Bell", "B25 ORG BELL"),
    row("B26", "Accordion", "B26 ACCORDN"),
    row("B27", "FX Rise 1", "B27 FX RISE1"),
    row("B28", "FX Rise 2", "B28 FX RISE2"),
    row("B31", "Brass", "B31 BRASS"),
    row("B32", "Helicopter", "B32 HELICOPT"),
    row("B33", "Lute", "B33 LUTE"),
    row("B34", "Chorus Funk", "B34 CHO FUNK"),
    row("B35", "Tomita", "B35 TOMITA"),
    row("B36", "FX Sweep 1", "B36 FX SWP 1"),
    row("B37", "Sharp Reed", "B37 SHP REED"),
    row("B38", "Bass Pluck", "B38 BS PLUCK"),
    row("B41", "Resonant Rise", "B41 RES RISE"),
    row("B42", "Harpsichord 2", "B42 HARPSI 2"),
    row("B43", "Dark Ensemble", "B43 DK ENS"),
    row("B44", "Contact Wah", "B44 CONT WAH"),
    row("B45", "Noise Sweep 2", "B45 NOIS SW2"),
    row("B46", "Glassy Wah", "B46 GLSY WAH"),
    row("B47", "Phase Ensemble", "B47 PHS ENS"),
    row("B48", "Chorused Bell", "B48 CHO BELL"),
    row("B51", "Clav", "B51 CLAV"),
    row("B52", "Organ 2", "B52 ORGAN 2"),
    row("B53", "Bassoon", "B53 BASSOON"),
    row("B54", "Auto Release Noise Sweep", "B54 AR NOISE"),
    row("B55", "Brass Ensemble", "B55 BRS ENS"),
    row("B56", "Ethereal", "B56 ETHEREAL"),
    row("B57", "Chorus Bell 2", "B57 CHO BEL2"),
    row("B58", "Blizzard", "B58 BLIZZARD"),
    row("B61", "E. Piano w/Tremolo", "B61 EP TREM"),
    row("B62", "Clarinet", "B62 CLARINET"),
    row("B63", "Thunder", "B63 THUNDER"),
    row("B64", "Reedy Organ", "B64 REED ORG"),
    row("B65", "Flute / Horn", "B65 FL/HORN"),
    row("B66", "Toy Rhodes", "B66 TOY RHDS"),
    row("B67", "Surf's Up", "B67 SURFS UP"),
    row("B68", "OW Bass", "B68 OW BASS"),
    row("B71", "Piccolo", "B71 PICCOLO"),
    row("B72", "Melodic Taps", "B72 MEL TAPS"),
    row("B73", "Meow Brass", "B73 MEOW BRS"),
    row("B74", "Violin (high)", "B74 HI VIOLN"),
    row("B75", "High Bells", "B75 HI BELLS"),
    row("B76", "Rolling Wah", "B76 ROLL WAH"),
    row("B77", "Ping Bell", "B77 PING BEL"),
    row("B78", "Brassy Organ", "B78 BRSY ORG"),
    row("B81", "Low Dark Strings", "B81 LOW STRS"),
    row("B82", "Piccolo Trumpet", "B82 PIC TRPT"),
    row("B83", "Cello", "B83 CELLO"),
    row("B84", "High Strings", "B84 HI STRS"),
    row("B85", "Rocket Men", "B85 ROCKET M"),
    row("B86", "Forbidden Planet", "B86 FORB PLT"),
    row("B87", "Froggy", "B87 FROGGY"),
    row("B88", "Owgan", "B88 OWGAN"),
];

/// Every patch's full name: the 128 factory patches, then the library banks.
pub const PATCH_NAMES: [&str; PATCH_COUNT] = {
    let mut out = [""; PATCH_COUNT];
    let mut i = 0;
    while i < FACTORY_COUNT {
        out[i] = FACTORY[i].name;
        i += 1;
    }
    let mut i = 0;
    while i < library::COUNT {
        out[FACTORY_COUNT + i] = library::name(i);
        i += 1;
    }
    out
};

/// The factory patch numbers as the instrument shows them: A11 to B88.
pub const PATCH_NUMBERS: [&str; FACTORY_COUNT] = {
    let mut out = [""; FACTORY_COUNT];
    let mut i = 0;
    while i < FACTORY_COUNT {
        out[i] = FACTORY[i].number;
        i += 1;
    }
    out
};

/// Number and name in twelve columns or fewer, for the editor.
pub const PATCH_LABELS: [&str; PATCH_COUNT] = {
    let mut out = [""; PATCH_COUNT];
    let mut i = 0;
    while i < FACTORY_COUNT {
        out[i] = FACTORY[i].label;
        i += 1;
    }
    let mut i = 0;
    while i < library::COUNT {
        out[FACTORY_COUNT + i] = library::label(i);
        i += 1;
    }
    out
};

/// How patch `index` was meant to be played, where the factory list says:
/// `None` for a patch played as it comes.
#[must_use]
pub fn patch_hint(index: usize) -> Option<Hint> {
    FACTORY.get(index)?.hint
}
