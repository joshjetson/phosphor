//! The CS-80's patches: bank A, the eleven rows of factory presets as the
//! owner's manual pairs them, Channel I beside Channel II, read from its
//! chart ([`chart`]); and bank B, Phosphor's own voicings ([`house`]).
//!
//! The instrument's memories (four trimmer panels under a lid) are not
//! modelled: a player's own presets are the memories, and copying a channel
//! (`y`/`p` on a channel page) pairs any Channel I with any Channel II as the
//! preset buttons do.

mod chart;
mod house;

use crate::switch::knob_for;

use super::panel::*;
use chart::{ROW_LEN, CHART};

/// Bank A: the factory rows. Bank B: the house voicings.
pub const YAMAHA_COUNT: usize = 11;
pub const HOUSE_COUNT: usize = house::COUNT;
pub const PATCH_COUNT: usize = YAMAHA_COUNT + HOUSE_COUNT;
/// Patches in each bank, for the patch knob's bank stepping.
pub const BANK_SIZES: [usize; 2] = [YAMAHA_COUNT, HOUSE_COUNT];

/// A lever at `divisions` of its ten.
pub(super) const fn lever(divisions: f32) -> f32 {
    divisions / 10.0
}

/// Every global lever where a factory patch leaves it: nothing moving the
/// sound that the chart does not show, the centre-zero levers at their
/// centre, the ribbon as the bend, the drift at its natural amount.
const NEUTRAL: [f32; GLOBAL_COUNT] = {
    let mut g = [0.0; GLOBAL_COUNT];
    g[P_MIX] = 0.5;
    g[P_DETUNE] = 0.5;
    g[P_BRILLIANCE] = 0.5;
    g[P_RESONANCE] = 0.5;
    g[P_TUNE] = 0.5;
    g[P_VOLUME] = 0.8;
    g[P_GLIDE_MODE] = knob_for(0, 2);
    g[P_SUSTAIN_MODE] = knob_for(0, 2);
    g[P_BEND] = knob_for(0, 3);
    // The drift lever reaches twice the modelled drift; half way is it.
    g[P_DRIFT] = 0.5;
    g[P_SUB_FUNCTION] = knob_for(0, SUB_FUNCTIONS.len());
    g[P_SUB_SPEED] = 0.5;
    g[P_SCALE_BR_LOW] = 0.5;
    g[P_SCALE_BR_HIGH] = 0.5;
    g[P_SCALE_LV_LOW] = 0.5;
    g[P_SCALE_LV_HIGH] = 0.5;
    g[P_RING_SPEED] = 0.5;
    g[P_RING_ATTACK] = 0.5;
    g[P_RING_DECAY] = 0.5;
    g[P_CHORUS] = knob_for(0, 3);
    g[P_CHORUS_SPEED] = 0.5;
    g[P_CHORUS_DEPTH] = 0.5;
    g
};

/// Where each of a chart row's 24 sliders goes in a channel's block.
const SLIDER_OFFSETS: [usize; 24] = [
    C_PWM_SPEED, C_PWM, C_PW, C_NOISE,
    C_HPF, C_RES_H, C_LPF, C_RES_L, C_IL, C_AL, C_F_ATTACK, C_F_DECAY, C_F_RELEASE,
    C_VCF_LEVEL, C_SINE, C_ATTACK, C_DECAY, C_SUSTAIN, C_RELEASE, C_LEVEL,
    C_INITIAL_BR, C_INITIAL_LV, C_AFTER_BR, C_AFTER_LV,
];

/// One chart row as a channel's block, at 8'.
const fn channel_block(row: &[f32; ROW_LEN]) -> [f32; CH_STRIDE] {
    let mut block = [0.0; CH_STRIDE];
    let mut i = 0;
    while i < SLIDER_OFFSETS.len() {
        block[SLIDER_OFFSETS[i]] = lever(row[i]);
        i += 1;
    }
    block[C_FEET] = knob_for(1, 6);
    block[C_SQUARE] = knob_for(row[24] as usize, 2);
    block[C_SAW] = knob_for(row[25] as usize, 2);
    block
}

/// A whole panel from the neutral globals and two channel blocks.
pub(super) const fn panel(patch: usize, first: [f32; CH_STRIDE], second: [f32; CH_STRIDE]) -> [f32; PARAM_COUNT] {
    let mut p = [0.0; PARAM_COUNT];
    let mut i = 0;
    while i < GLOBAL_COUNT {
        p[i] = NEUTRAL[i];
        i += 1;
    }
    let mut o = 0;
    while o < CH_STRIDE {
        p[ch(0, o)] = first[o];
        p[ch(1, o)] = second[o];
        o += 1;
    }
    p[P_PATCH] = knob_for(patch, PATCH_COUNT);
    p
}

/// The chart row's channel block — for the house bank to build on.
pub(super) const fn row(index: usize) -> [f32; CH_STRIDE] {
    channel_block(&CHART[index])
}

/// One patch: its number, its full name and its label (number and a short
/// name, inside the twelve columns the editor gives a label).
pub(super) struct Named {
    pub(super) name: &'static str,
    pub(super) label: &'static str,
}

/// Bank A, in the manual's order: each row's two chart rows, Channel I first.
const YAMAHA: [(usize, usize, Named); YAMAHA_COUNT] = {
    use chart::*;
    const fn n(name: &'static str, label: &'static str) -> Named {
        Named { name, label }
    }
    [
        (STRING_1, STRING_2, n("String 1 / String 2", "A01 STRNG1/2")),
        (STRING_3, STRING_4, n("String 3 / String 4", "A02 STRNG3/4")),
        (BRASS_1, BRASS_2, n("Brass 1 / Brass 2", "A03 BRASS1/2")),
        (FLUTE, BRASS_3, n("Flute / Brass 3", "A04 FL/BRAS3")),
        (E_PIANO, BASS, n("Electric Piano / Bass", "A05 EP/BASS")),
        (CLAV_1, CLAV_2, n("Clavichord 1 / Clavichord 2", "A06 CLAV 1/2")),
        (HARPSI_1, HARPSI_2, n("Harpsichord 1 / Harpsichord 2", "A07 HARP 1/2")),
        (ORGAN_1, ORGAN_2, n("Organ 1 / Organ 2", "A08 ORGN 1/2")),
        (GUITAR_1, GUITAR_2, n("Guitar 1 / Guitar 2", "A09 GUIT 1/2")),
        (FUNKY_1, FUNKY_2, n("Funky 1 / Funky 2", "A10 FUNK 1/2")),
        (FUNKY_3, FUNKY_4, n("Funky 3 / Funky 4", "A11 FUNK 3/4")),
    ]
};

const fn all_panels() -> [[f32; PARAM_COUNT]; PATCH_COUNT] {
    let mut out = [[0.0; PARAM_COUNT]; PATCH_COUNT];
    let mut i = 0;
    while i < YAMAHA_COUNT {
        out[i] = panel(i, channel_block(&CHART[YAMAHA[i].0]), channel_block(&CHART[YAMAHA[i].1]));
        i += 1;
    }
    let mut j = 0;
    while j < HOUSE_COUNT {
        out[YAMAHA_COUNT + j] = house::panel_of(j, YAMAHA_COUNT + j);
        j += 1;
    }
    out
}

/// Every patch as a whole panel, worked once when the crate is compiled:
/// loading one is a copy.
pub(super) const PATCH_PANELS: [[f32; PARAM_COUNT]; PATCH_COUNT] = all_panels();

const fn names() -> ([&'static str; PATCH_COUNT], [&'static str; PATCH_COUNT]) {
    let mut name = [""; PATCH_COUNT];
    let mut label = [""; PATCH_COUNT];
    let mut i = 0;
    while i < PATCH_COUNT {
        let n = if i < YAMAHA_COUNT { &YAMAHA[i].2 } else { &house::NAMES[i - YAMAHA_COUNT] };
        name[i] = n.name;
        label[i] = n.label;
        i += 1;
    }
    (name, label)
}

const NAMES_AND_LABELS: ([&str; PATCH_COUNT], [&str; PATCH_COUNT]) = names();

/// Each patch's full name, for the add browser and the README.
pub const PATCH_NAMES: [&str; PATCH_COUNT] = NAMES_AND_LABELS.0;
/// Each patch's label on the patch knob.
pub const PATCH_LABELS: [&str; PATCH_COUNT] = NAMES_AND_LABELS.1;

/// The chart exactly as read, for the test that catches a stray edit.
#[cfg(test)]
pub(super) fn chart_as_read() -> &'static [[f32; ROW_LEN]] {
    &CHART
}
