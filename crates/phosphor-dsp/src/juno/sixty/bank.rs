//! The Juno-60's factory bank: all 56 patches, as Roland's charts print them.

use super::super::selector::{knob_for, selector};
use super::voice::PwmSource;

// ── Patches ──
//
// The factory bank, in the instrument's own order: seven banks of eight,
// numbered 11-18, 21-28 and so on to 78, which is how a Juno player refers to
// them and so how they are labelled here.

pub const PATCH_COUNT: usize = 56;

/// The factory names, in full. Up to twenty characters, so a caller with a
/// column to fill wants [`PATCH_LABELS`] instead.
pub const PATCH_NAMES: [&str; PATCH_COUNT] = derive_names();

/// The patch numbers as the instrument prints them: bank digit, patch digit.
pub const PATCH_NUMBERS: [&str; PATCH_COUNT] = derive_numbers();

/// Number and name, abbreviated to the twelve columns the editor's selector
/// row leaves for a label. `every_juno_patch_label_fits_the_fx_panel` in the
/// editor holds these to that width.
pub const PATCH_LABELS: [&str; PATCH_COUNT] = derive_labels();

/// The knob position that selects patch `index`, for a caller sweeping the
/// bank from outside — a level measurement, an export, a test.
///
/// The midpoint of the step, which is the one position in it that no amount
/// of float rounding can push into a neighbour, and the same position
/// [`super::step_discrete`] moves between. `index / (count - 0.01)`, the
/// obvious alternative, is not reliable at every bank size: it happens to be
/// exact for 56 and misses seven of its own indices at 42.
#[must_use]
pub fn patch_knob(index: usize) -> f32 {
    knob_for(index.min(PATCH_COUNT - 1), PATCH_COUNT)
}

/// Which patch a knob position selects. Total: every float lands on a patch,
/// because `params` is public and the knob can arrive as anything.
#[must_use]
pub fn patch_index(value: f32) -> usize {
    selector(value, PATCH_COUNT)
}

// ── The factory bank ──
//
// One row per patch, in panel units: where each slider sat and which way each
// switch was thrown on Roland's chart for that patch. That is what the chart
// records, so that is what is stored — the seconds and hertz behind a row come
// out of the same tapers a player's own hand on the panel goes through, in
// `active_patch`.
//
// Two things the chart does not record, and where they came from:
//
// * the OCTAVE TRANSPOSE switch, which the manual says is memorised with the
//   patch but which the printed panel on the chart leaves out. The `range`
//   column is Andy Harman's transcription of the same bank;
// * the HPF, drawn on the chart as a slider though the control has four
//   detents. The caps cluster on four heights and `hpf` is which one, with
//   the bass patches at the bottom of the travel and the reeds at the top.
//
// The chart also records knob positions that do nothing on their patch —
// Roland say as much in the manual — the commonest being a SUB OSC fader left
// up with the sub button out. `params_for_patch` gates the fader on the
// button, since the panel here has no button to leave out.

/// One row of the factory chart.
#[derive(Debug, Clone, Copy)]
pub(super) struct Chart {
    /// The instrument's own patch number, "11" to "78".
    pub(super) number: &'static str,
    pub(super) name: &'static str,
    /// Number and name, cut to twelve columns for the editor.
    pub(super) label: &'static str,
    /// RATE, DELAY TIME.
    pub(super) lfo: [f32; 2],
    pub(super) pwm_mode: PwmSource,
    /// LFO, PWM, SUB OSC, NOISE.
    pub(super) dco: [f32; 4],
    /// The pulse, sawtooth and sub-oscillator buttons.
    pub(super) waves: [bool; 3],
    /// OCTAVE TRANSPOSE: 0 = down, 1 = normal, 2 = up.
    pub(super) range: u8,
    /// HPF: 0 = no filtering, 1-3 = the three corners.
    pub(super) hpf: u8,
    /// The VCF's ENV polarity switch.
    pub(super) invert: bool,
    /// FREQ, RES, ENV, LFO, KYBD.
    pub(super) vcf: [f32; 5],
    /// The VCA's ENV/GATE switch.
    pub(super) gate: bool,
    pub(super) level: f32,
    /// A, D, S, R.
    pub(super) env: [f32; 4],
    /// 0 = off, 1 = I, 2 = II. No factory patch presses both.
    pub(super) chorus: u8,
}

// Unqualified in the table below, where a column of `PwmSource::Manual` would
// be three times the width of the thing it says.
use PwmSource::{Env, Lfo, Manual};

pub(super) const BANK: [Chart; PATCH_COUNT] = [
    Chart { number: "11", name: "STRINGS 1", label: "11 STRINGS 1",
        lfo: [0.608, 0.000], pwm_mode: Lfo, dco: [0.000, 0.000, 0.008, 0.000],
        waves: [false, true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.714, 0.014, 0.028, 0.014, 1.000], gate: false, level: 0.511,
        env: [0.412, 0.008, 0.992, 0.440], chorus: 1 },
    Chart { number: "12", name: "STRINGS 2", label: "12 STRINGS 2",
        lfo: [0.398, 0.008], pwm_mode: Lfo, dco: [0.008, 0.608, 0.000, 0.014],
        waves: [true , true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.497, 0.588, 0.000, 0.008, 0.986], gate: false, level: 0.300,
        env: [0.406, 0.406, 0.992, 0.805], chorus: 2 },
    Chart { number: "13", name: "STRINGS 3", label: "13 STRINGS 3",
        lfo: [0.329, 0.805], pwm_mode: Lfo, dco: [0.008, 0.714, 0.992, 0.000],
        waves: [true , true , true ], range: 1, hpf: 0, invert: false,
        vcf: [0.497, 0.008, 0.008, 0.022, 1.000], gate: false, level: 0.329,
        env: [0.315, 0.000, 0.992, 0.602], chorus: 2 },
    Chart { number: "14", name: "ORGAN 1", label: "14 ORGAN 1",
        lfo: [0.308, 0.805], pwm_mode: Manual, dco: [0.008, 0.511, 0.992, 0.000],
        waves: [true , false, true ], range: 1, hpf: 0, invert: false,
        vcf: [0.398, 0.594, 0.454, 0.008, 1.000], gate: true , level: 0.511,
        env: [0.000, 0.000, 0.000, 0.000], chorus: 1 },
    Chart { number: "15", name: "ORGAN 2", label: "15 ORGAN 2",
        lfo: [0.511, 0.252], pwm_mode: Lfo, dco: [0.000, 0.560, 0.818, 0.000],
        waves: [true , false, true ], range: 1, hpf: 0, invert: false,
        vcf: [0.371, 0.560, 0.028, 0.014, 1.000], gate: true , level: 0.511,
        env: [0.008, 0.126, 0.000, 0.118], chorus: 1 },
    Chart { number: "16", name: "ORGAN 3", label: "16 ORGAN 3",
        lfo: [0.517, 0.385], pwm_mode: Lfo, dco: [0.008, 0.566, 0.805, 0.014],
        waves: [true , false, true ], range: 2, hpf: 0, invert: false,
        vcf: [0.357, 0.552, 0.357, 0.000, 0.986], gate: true , level: 0.497,
        env: [0.000, 0.000, 0.105, 0.000], chorus: 2 },
    Chart { number: "17", name: "BRASS", label: "17 BRASS",
        lfo: [0.511, 0.665], pwm_mode: Manual, dco: [0.168, 0.008, 0.000, 0.000],
        waves: [false, true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.000, 0.008, 0.854, 0.022, 0.412], gate: false, level: 0.692,
        env: [0.258, 0.398, 0.623, 0.217], chorus: 1 },
    Chart { number: "18", name: "PHASE BRASS", label: "18 PHS BRASS",
        lfo: [0.608, 0.000], pwm_mode: Env, dco: [0.008, 1.000, 0.992, 0.000],
        waves: [true , true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.322, 0.105, 0.552, 0.008, 1.000], gate: true , level: 0.412,
        env: [0.238, 0.440, 0.440, 0.322], chorus: 1 },
    Chart { number: "21", name: "PIANO 1", label: "21 PIANO 1",
        lfo: [0.608, 0.069], pwm_mode: Manual, dco: [0.371, 0.602, 0.008, 0.000],
        waves: [true , false, false], range: 1, hpf: 0, invert: false,
        vcf: [0.105, 0.000, 0.692, 0.014, 0.392], gate: false, level: 0.692,
        env: [0.008, 0.818, 0.175, 0.315], chorus: 0 },
    Chart { number: "22", name: "PIANO 2", label: "22 PIANO 2",
        lfo: [0.398, 0.000], pwm_mode: Manual, dco: [0.008, 0.406, 0.440, 0.014],
        waves: [true , false, true ], range: 2, hpf: 0, invert: false,
        vcf: [0.357, 0.000, 0.258, 0.189, 0.783], gate: false, level: 0.805,
        env: [0.000, 0.734, 0.000, 0.357], chorus: 0 },
    Chart { number: "23", name: "CELESTA", label: "23 CELESTA",
        lfo: [0.335, 0.588], pwm_mode: Env, dco: [0.000, 0.497, 0.978, 0.000],
        waves: [true , true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.085, 0.777, 0.000, 0.008, 0.958], gate: false, level: 0.580,
        env: [0.000, 0.651, 0.203, 0.846], chorus: 1 },
    Chart { number: "24", name: "MELLOW PIANO", label: "24 MEL PIANO",
        lfo: [0.511, 0.000], pwm_mode: Manual, dco: [0.008, 0.511, 0.992, 0.000],
        waves: [true , false, false], range: 1, hpf: 0, invert: false,
        vcf: [0.322, 0.008, 0.272, 0.105, 0.895], gate: false, level: 0.692,
        env: [0.118, 0.762, 0.217, 0.846], chorus: 1 },
    Chart { number: "25", name: "HARPSICHORD 1", label: "25 HARPSI 1",
        lfo: [0.511, 0.412], pwm_mode: Manual, dco: [0.008, 0.343, 0.692, 0.008],
        waves: [true , false, true ], range: 2, hpf: 1, invert: false,
        vcf: [0.308, 0.000, 0.511, 0.014, 0.714], gate: false, level: 0.412,
        env: [0.008, 0.608, 0.377, 0.280], chorus: 1 },
    Chart { number: "26", name: "HARPSICHORD 2", label: "26 HARPSI 2",
        lfo: [0.538, 0.588], pwm_mode: Manual, dco: [0.008, 0.203, 0.818, 0.014],
        waves: [true , false, true ], range: 2, hpf: 1, invert: false,
        vcf: [0.483, 0.231, 0.300, 0.000, 0.965], gate: false, level: 0.483,
        env: [0.000, 0.511, 0.168, 0.497], chorus: 2 },
    Chart { number: "27", name: "GUITAR", label: "27 GUITAR",
        lfo: [0.580, 0.566], pwm_mode: Manual, dco: [0.000, 0.594, 0.992, 0.000],
        waves: [true , false, false], range: 1, hpf: 2, invert: false,
        vcf: [0.300, 0.008, 0.434, 0.154, 0.497], gate: false, level: 0.902,
        env: [0.000, 0.566, 0.343, 0.629], chorus: 0 },
    Chart { number: "28", name: "SYNTHESIZER HARP", label: "28 SYN HARP",
        lfo: [0.308, 0.805], pwm_mode: Manual, dco: [0.008, 0.008, 1.000, 0.000],
        waves: [false, true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.322, 0.008, 0.511, 0.008, 0.818], gate: false, level: 0.608,
        env: [0.000, 0.580, 0.322, 0.525], chorus: 1 },
    Chart { number: "31", name: "BASS 1", label: "31 BASS 1",
        lfo: [0.511, 0.475], pwm_mode: Manual, dco: [0.008, 0.511, 0.308, 0.008],
        waves: [true , true , true ], range: 0, hpf: 0, invert: false,
        vcf: [0.308, 0.238, 0.371, 0.014, 0.008], gate: true , level: 0.511,
        env: [0.008, 0.392, 0.118, 0.280], chorus: 1 },
    Chart { number: "32", name: "BASS 2", label: "32 BASS 2",
        lfo: [0.483, 0.588], pwm_mode: Manual, dco: [0.008, 0.489, 0.300, 0.014],
        waves: [true , true , false], range: 0, hpf: 0, invert: false,
        vcf: [0.315, 0.469, 0.440, 0.000, 0.497], gate: true , level: 0.398,
        env: [0.000, 0.308, 0.349, 0.258], chorus: 1 },
    Chart { number: "33", name: "CLAVICHORD 1", label: "33 CLAVI 1",
        lfo: [0.608, 0.280], pwm_mode: Manual, dco: [0.008, 0.511, 0.014, 0.000],
        waves: [true , false, false], range: 0, hpf: 0, invert: false,
        vcf: [0.000, 0.308, 0.791, 0.008, 0.629], gate: false, level: 0.714,
        env: [0.014, 0.497, 0.377, 0.175], chorus: 1 },
    Chart { number: "34", name: "CLAVICHORD 2", label: "34 CLAVI 2",
        lfo: [0.580, 0.791], pwm_mode: Manual, dco: [0.000, 0.497, 0.992, 0.000],
        waves: [true , false, false], range: 0, hpf: 1, invert: false,
        vcf: [0.566, 0.678, 0.195, 0.258, 0.678], gate: false, level: 0.986,
        env: [0.000, 0.469, 0.203, 0.203], chorus: 0 },
    Chart { number: "35", name: "PIZZICATO SOUND 1", label: "35 PIZZ 1",
        lfo: [0.497, 0.462], pwm_mode: Manual, dco: [0.000, 0.335, 0.294, 0.000],
        waves: [true , false, false], range: 1, hpf: 0, invert: false,
        vcf: [0.440, 0.300, 0.335, 0.300, 0.986], gate: false, level: 0.805,
        env: [0.000, 0.195, 0.343, 0.566], chorus: 1 },
    Chart { number: "36", name: "PIZZICATO SOUND 2", label: "36 PIZZ 2",
        lfo: [0.483, 0.588], pwm_mode: Manual, dco: [0.008, 0.203, 0.300, 0.014],
        waves: [true , false, true ], range: 2, hpf: 0, invert: false,
        vcf: [0.497, 0.308, 0.315, 0.000, 0.986], gate: false, level: 0.602,
        env: [0.000, 0.308, 0.349, 0.377], chorus: 2 },
    Chart { number: "37", name: "XYLOPHONE", label: "37 XYLOPHONE",
        lfo: [0.511, 0.000], pwm_mode: Manual, dco: [0.008, 0.511, 0.992, 0.000],
        waves: [false, false, true ], range: 2, hpf: 1, invert: false,
        vcf: [0.440, 0.511, 0.308, 0.008, 0.629], gate: false, level: 1.000,
        env: [0.014, 0.357, 0.000, 0.357], chorus: 0 },
    Chart { number: "38", name: "GLOCKENSPEIL", label: "38 GLOCKEN",
        lfo: [0.511, 0.000], pwm_mode: Manual, dco: [0.008, 0.028, 0.000, 0.000],
        waves: [true , false, false], range: 2, hpf: 1, invert: false,
        vcf: [0.580, 0.511, 0.329, 0.008, 0.594], gate: false, level: 0.895,
        env: [0.000, 0.343, 0.300, 0.503], chorus: 0 },
    Chart { number: "41", name: "VIOLINE", label: "41 VIOLINE",
        lfo: [0.594, 0.475], pwm_mode: Lfo, dco: [0.231, 0.008, 0.000, 0.008],
        waves: [false, true , false], range: 1, hpf: 1, invert: false,
        vcf: [0.651, 0.000, 0.008, 0.000, 1.000], gate: false, level: 0.692,
        env: [0.412, 0.008, 1.000, 0.440], chorus: 0 },
    Chart { number: "42", name: "TRUMPET", label: "42 TRUMPET",
        lfo: [0.258, 0.629], pwm_mode: Manual, dco: [0.168, 0.008, 0.000, 0.014],
        waves: [false, true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.014, 0.022, 0.846, 0.000, 0.420], gate: false, level: 0.700,
        env: [0.146, 0.406, 0.588, 0.217], chorus: 0 },
    Chart { number: "43", name: "HORN", label: "43 HORN",
        lfo: [0.266, 0.678], pwm_mode: Manual, dco: [0.008, 0.008, 0.014, 0.000],
        waves: [false, true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.217, 0.008, 0.552, 0.203, 0.412], gate: false, level: 0.714,
        env: [0.398, 0.497, 0.580, 0.343], chorus: 0 },
    Chart { number: "44", name: "TUBA", label: "44 TUBA",
        lfo: [0.272, 0.706], pwm_mode: Manual, dco: [0.168, 0.028, 0.000, 0.000],
        waves: [false, true , false], range: 0, hpf: 0, invert: false,
        vcf: [0.162, 0.008, 0.594, 0.008, 0.412], gate: false, level: 1.000,
        env: [0.322, 0.398, 0.398, 0.322], chorus: 0 },
    Chart { number: "45", name: "FLUTE", label: "45 FLUTE",
        lfo: [0.538, 0.497], pwm_mode: Manual, dco: [0.000, 0.000, 0.000, 0.154],
        waves: [false, true , false], range: 2, hpf: 1, invert: false,
        vcf: [0.475, 0.000, 0.000, 0.182, 0.594], gate: false, level: 0.986,
        env: [0.195, 0.594, 0.483, 0.266], chorus: 0 },
    Chart { number: "46", name: "CLARINET", label: "46 CLARINET",
        lfo: [0.497, 0.671], pwm_mode: Manual, dco: [0.168, 0.008, 0.000, 0.014],
        waves: [true , false, false], range: 1, hpf: 1, invert: false,
        vcf: [0.483, 0.308, 0.258, 0.000, 0.580], gate: false, level: 0.580,
        env: [0.146, 0.588, 0.588, 0.258], chorus: 0 },
    Chart { number: "47", name: "OBOE", label: "47 OBOE",
        lfo: [0.538, 0.651], pwm_mode: Manual, dco: [0.154, 0.637, 0.000, 0.000],
        waves: [true , false, false], range: 1, hpf: 3, invert: false,
        vcf: [0.448, 0.497, 0.252, 0.000, 0.517], gate: false, level: 0.700,
        env: [0.182, 0.588, 0.566, 0.266], chorus: 0 },
    Chart { number: "48", name: "ENGLISH HORN", label: "48 ENG HORN",
        lfo: [0.497, 0.692], pwm_mode: Manual, dco: [0.217, 0.637, 0.000, 0.000],
        waves: [true , false, false], range: 0, hpf: 3, invert: false,
        vcf: [0.489, 0.700, 0.000, 0.154, 0.497], gate: false, level: 0.986,
        env: [0.189, 0.588, 0.566, 0.245], chorus: 0 },
    Chart { number: "51", name: "FUNNY CAT", label: "51 FUNNY CAT",
        lfo: [0.623, 0.055], pwm_mode: Manual, dco: [0.294, 0.000, 0.000, 0.000],
        waves: [false, true , false], range: 1, hpf: 1, invert: false,
        vcf: [0.154, 0.748, 0.497, 0.223, 0.497], gate: false, level: 0.805,
        env: [0.258, 0.398, 0.978, 0.105], chorus: 0 },
    Chart { number: "52", name: "WAH BRASS", label: "52 WAH BRASS",
        lfo: [0.602, 0.189], pwm_mode: Manual, dco: [0.308, 0.008, 0.000, 0.014],
        waves: [false, true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.315, 0.706, 0.440, 0.000, 0.580], gate: true , level: 0.678,
        env: [0.175, 0.286, 0.406, 0.258], chorus: 0 },
    Chart { number: "53", name: "PHASE COMBINATION", label: "53 PHS COMB",
        lfo: [0.608, 0.217], pwm_mode: Manual, dco: [0.008, 0.811, 0.014, 0.000],
        waves: [true , true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.643, 0.231, 0.329, 0.008, 0.203], gate: false, level: 0.308,
        env: [0.014, 0.720, 0.217, 0.238], chorus: 1 },
    Chart { number: "54", name: "REED 1", label: "54 REED 1",
        lfo: [0.608, 0.217], pwm_mode: Manual, dco: [0.412, 0.008, 0.000, 0.000],
        waves: [true , false, false], range: 1, hpf: 0, invert: false,
        vcf: [0.098, 0.608, 0.692, 0.008, 0.511], gate: true , level: 0.608,
        env: [0.000, 0.888, 0.503, 0.140], chorus: 1 },
    Chart { number: "55", name: "POPCORN", label: "55 POPCORN",
        lfo: [0.014, 0.000], pwm_mode: Manual, dco: [0.000, 0.008, 1.000, 0.008],
        waves: [false, false, true ], range: 2, hpf: 1, invert: false,
        vcf: [0.272, 0.217, 0.552, 0.014, 1.000], gate: false, level: 0.818,
        env: [0.028, 0.329, 0.238, 0.014], chorus: 0 },
    Chart { number: "56", name: "REED 2", label: "56 REED 2",
        lfo: [0.343, 0.805], pwm_mode: Manual, dco: [0.000, 0.022, 1.000, 0.028],
        waves: [false, false, true ], range: 2, hpf: 0, invert: false,
        vcf: [0.231, 0.022, 0.594, 0.022, 0.818], gate: false, level: 0.511,
        env: [0.000, 0.580, 0.322, 0.637], chorus: 1 },
    Chart { number: "57", name: "REED 3", label: "57 REED 3",
        lfo: [0.594, 0.203], pwm_mode: Manual, dco: [0.189, 0.517, 0.978, 0.000],
        waves: [false, false, true ], range: 2, hpf: 0, invert: false,
        vcf: [0.329, 0.217, 0.315, 0.000, 0.986], gate: false, level: 0.594,
        env: [0.286, 0.000, 0.978, 0.223], chorus: 0 },
    Chart { number: "58", name: "PWM CHORUS", label: "58 PWM CHOR",
        lfo: [0.308, 0.000], pwm_mode: Lfo, dco: [0.008, 0.511, 0.992, 0.000],
        waves: [true , false, true ], range: 1, hpf: 0, invert: false,
        vcf: [0.805, 0.008, 0.028, 0.008, 0.972], gate: false, level: 0.209,
        env: [0.300, 0.000, 0.992, 0.440], chorus: 2 },
    Chart { number: "61", name: "SYNTHESIZER ORGAN", label: "61 SYN ORGAN",
        lfo: [0.448, 0.462], pwm_mode: Manual, dco: [0.000, 0.637, 0.742, 0.000],
        waves: [true , false, true ], range: 1, hpf: 0, invert: false,
        vcf: [0.258, 0.000, 0.497, 0.203, 0.678], gate: true , level: 0.497,
        env: [0.014, 0.195, 0.511, 0.266], chorus: 2 },
    Chart { number: "62", name: "EFFECT SOUND 1", label: "62 EFFECT 1",
        lfo: [0.426, 0.608], pwm_mode: Manual, dco: [0.168, 0.978, 0.678, 0.014],
        waves: [true , true , true ], range: 2, hpf: 0, invert: true ,
        vcf: [0.623, 0.008, 0.440, 0.008, 0.700], gate: false, level: 0.678,
        env: [0.000, 0.511, 0.000, 0.580], chorus: 1 },
    Chart { number: "63", name: "EFFECT SOUND 2", label: "63 EFFECT 2",
        lfo: [0.552, 0.888], pwm_mode: Lfo, dco: [0.000, 0.315, 0.651, 0.000],
        waves: [false, true , true ], range: 1, hpf: 0, invert: true ,
        vcf: [0.629, 0.315, 0.398, 0.000, 0.112], gate: true , level: 0.398,
        env: [0.629, 0.525, 0.223, 0.651], chorus: 1 },
    Chart { number: "64", name: "SPACE HARP", label: "64 SPC HARP",
        lfo: [0.552, 0.000], pwm_mode: Env, dco: [0.231, 0.008, 0.022, 0.000],
        waves: [false, true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.665, 0.511, 0.552, 0.008, 0.972], gate: false, level: 0.608,
        env: [0.022, 0.825, 0.825, 0.902], chorus: 1 },
    Chart { number: "65", name: "FUNK", label: "65 FUNK",
        lfo: [0.315, 0.272], pwm_mode: Manual, dco: [0.000, 0.608, 1.000, 0.008],
        waves: [true , true , true ], range: 1, hpf: 0, invert: true ,
        vcf: [0.734, 0.602, 0.511, 0.000, 0.469], gate: true , level: 0.209,
        env: [0.594, 0.511, 0.014, 0.014], chorus: 1 },
    Chart { number: "66", name: "SPACE SOUND 1", label: "66 SPACE 1",
        lfo: [0.608, 0.692], pwm_mode: Manual, dco: [0.203, 0.448, 0.986, 0.014],
        waves: [true , false, true ], range: 1, hpf: 0, invert: true ,
        vcf: [0.665, 0.692, 0.560, 0.008, 0.986], gate: true , level: 0.300,
        env: [0.000, 0.511, 0.000, 0.300], chorus: 1 },
    Chart { number: "67", name: "MYSTERIOUS INVENTION", label: "67 MYSTERY",
        lfo: [0.594, 0.811], pwm_mode: Env, dco: [0.189, 0.797, 0.978, 0.000],
        waves: [true , true , false], range: 1, hpf: 0, invert: true ,
        vcf: [0.791, 0.678, 0.594, 0.272, 0.000], gate: false, level: 0.475,
        env: [0.000, 0.978, 0.000, 0.992], chorus: 0 },
    Chart { number: "68", name: "SPACE SOUND 2", label: "68 SPACE 2",
        lfo: [0.294, 0.308], pwm_mode: Manual, dco: [0.000, 0.594, 0.791, 0.000],
        waves: [true , true , false], range: 1, hpf: 0, invert: false,
        vcf: [0.203, 0.838, 0.594, 0.000, 0.958], gate: false, level: 0.217,
        env: [0.992, 0.992, 0.992, 0.992], chorus: 1 },
    Chart { number: "71", name: "PERCUSSIVE SOUND 1", label: "71 PERC 1",
        lfo: [0.014, 0.000], pwm_mode: Env, dco: [0.000, 0.000, 0.000, 1.000],
        waves: [false, false, false], range: 2, hpf: 1, invert: false,
        vcf: [0.392, 1.000, 0.168, 0.000, 1.000], gate: false, level: 1.000,
        env: [0.008, 0.329, 0.014, 0.440], chorus: 0 },
    Chart { number: "72", name: "PERCUSSIVE SOUND 2", label: "72 PERC 2",
        lfo: [0.022, 0.022], pwm_mode: Env, dco: [0.022, 0.000, 0.008, 0.028],
        waves: [false, false, false], range: 1, hpf: 1, invert: true ,
        vcf: [0.511, 1.000, 0.371, 0.022, 1.000], gate: false, level: 1.000,
        env: [0.000, 0.322, 0.000, 0.412], chorus: 0 },
    Chart { number: "73", name: "WHISTLE", label: "73 WHISTLE",
        lfo: [0.552, 0.483], pwm_mode: Manual, dco: [0.000, 0.000, 0.000, 0.203],
        waves: [false, false, false], range: 2, hpf: 1, invert: false,
        vcf: [0.363, 0.958, 0.154, 0.217, 0.986], gate: false, level: 0.797,
        env: [0.300, 0.000, 0.992, 0.085], chorus: 0 },
    Chart { number: "74", name: "EFFECT SOUND 3", label: "74 EFFECT 3",
        lfo: [0.538, 0.406], pwm_mode: Env, dco: [0.000, 0.000, 0.000, 0.000],
        waves: [false, false, false], range: 1, hpf: 1, invert: false,
        vcf: [0.343, 1.000, 0.014, 0.195, 0.986], gate: false, level: 0.958,
        env: [0.000, 0.426, 0.566, 0.692], chorus: 0 },
    Chart { number: "75", name: "UFO", label: "75 UFO",
        lfo: [0.602, 0.000], pwm_mode: Manual, dco: [0.000, 0.000, 0.000, 0.209],
        waves: [false, false, false], range: 2, hpf: 0, invert: false,
        vcf: [0.008, 0.965, 0.692, 0.398, 1.000], gate: false, level: 0.426,
        env: [0.008, 0.608, 0.992, 0.825], chorus: 1 },
    Chart { number: "76", name: "SPACE SOUND 3", label: "76 SPACE 3",
        lfo: [0.580, 0.022], pwm_mode: Manual, dco: [0.022, 0.000, 0.008, 0.209],
        waves: [false, false, false], range: 2, hpf: 0, invert: true ,
        vcf: [0.511, 0.992, 0.412, 0.022, 1.000], gate: false, level: 0.511,
        env: [0.000, 0.992, 0.000, 0.818], chorus: 1 },
    Chart { number: "77", name: "SURF", label: "77 SURF",
        lfo: [0.008, 0.000], pwm_mode: Env, dco: [0.008, 0.008, 0.965, 0.965],
        waves: [false, false, false], range: 1, hpf: 0, invert: false,
        vcf: [0.602, 0.008, 0.022, 0.608, 1.000], gate: false, level: 0.915,
        env: [0.000, 0.398, 1.000, 0.825], chorus: 0 },
    Chart { number: "78", name: "SYNTHESIZER DRUM", label: "78 SYN DRUM",
        lfo: [0.008, 0.000], pwm_mode: Env, dco: [0.008, 0.008, 0.000, 0.000],
        waves: [false, false, false], range: 1, hpf: 0, invert: false,
        vcf: [0.217, 1.000, 0.412, 0.008, 1.000], gate: false, level: 0.608,
        env: [0.000, 0.525, 0.000, 0.602], chorus: 0 },
];

// The three public name tables are the bank's own columns rather than copies
// of them, so a patch cannot be renamed in one place and not the other.

const fn derive_names() -> [&'static str; PATCH_COUNT] {
    let mut out = [""; PATCH_COUNT];
    let mut i = 0;
    while i < PATCH_COUNT {
        out[i] = BANK[i].name;
        i += 1;
    }
    out
}

const fn derive_numbers() -> [&'static str; PATCH_COUNT] {
    let mut out = [""; PATCH_COUNT];
    let mut i = 0;
    while i < PATCH_COUNT {
        out[i] = BANK[i].number;
        i += 1;
    }
    out
}

const fn derive_labels() -> [&'static str; PATCH_COUNT] {
    let mut out = [""; PATCH_COUNT];
    let mut i = 0;
    while i < PATCH_COUNT {
        out[i] = BANK[i].label;
        i += 1;
    }
    out
}
