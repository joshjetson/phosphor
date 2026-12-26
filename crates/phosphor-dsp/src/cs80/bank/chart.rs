//! The owner's manual's preset chart: the 22 factory voicings as slider
//! positions, one row per channel voicing.
//!
//! Source: "Using the programmable panels to duplicate the preset patches",
//! Yamaha CS-80 owner's manual, the scan CS80E_2.pdf, PDF pages 14-16
//! (manual pages 28-30). The chart draws each slider's cap rather than a
//! number. Each cap was measured on a 400 dpi render: its centre between the
//! bottom and top stops of its own row, with each row's tilt on the scan
//! taken out by the slope of the chart's printed rules, then checked by eye
//! against the image and rounded to half a division. Read as ±0.5 of a
//! division. The two switches (square and saw) were read by eye: the half of
//! the box drawn black is the lever, black below is ON.
//!
//! Which way the chart's sliders read is its own printing: every lever's
//! legend has its bottom at nothing or SHORT and its top at 10, HIGH, LONG,
//! +5 or FAST (IL's top is −5), so a cap at the bottom of A, D or R is the
//! quickest time. That is the panel's orientation here, up is more, so a
//! chart reading is the lever's knob directly: ORGAN 1's VCA attack and
//! release at the bottom are its quickest, as an organ's are.
//!
//! The chart has no footage: its own first step tunes every patch "with the
//! FEET selector at 8'" (manual p.28), and neither the chart nor the text
//! says another footage for any voicing, BASS included, so every voicing
//! here is at 8'. Played an octave down is the player's choice. Nor does it give
//! the global levers (the sub oscillator, touch response, ring modulator,
//! chorus): those are the panel's, and a factory patch leaves them neutral.

/// The order of a chart row's 26 values: the 24 sliders left to right
/// (VCO: speed, PWM, PW, noise; VCF: HPF, RES H, LPF, RES L, IL, AL, A, D,
/// R; VCA: VCF level, sine, A, D, S, R, level; TOUCH: initial brilliance,
/// initial level, after brilliance, after level), then the square and saw
/// switches, 1 for ON.
pub(super) const ROW_LEN: usize = 26;

pub(super) const STRING_1: usize = 0;
pub(super) const STRING_2: usize = 1;
pub(super) const STRING_3: usize = 2;
pub(super) const STRING_4: usize = 3;
pub(super) const BRASS_1: usize = 4;
pub(super) const BRASS_2: usize = 5;
pub(super) const FLUTE: usize = 6;
pub(super) const BRASS_3: usize = 7;
pub(super) const E_PIANO: usize = 8;
pub(super) const BASS: usize = 9;
pub(super) const CLAV_1: usize = 10;
pub(super) const CLAV_2: usize = 11;
pub(super) const HARPSI_1: usize = 12;
pub(super) const HARPSI_2: usize = 13;
pub(super) const ORGAN_1: usize = 14;
pub(super) const ORGAN_2: usize = 15;
pub(super) const GUITAR_1: usize = 16;
pub(super) const GUITAR_2: usize = 17;
pub(super) const FUNKY_1: usize = 18;
pub(super) const FUNKY_2: usize = 19;
pub(super) const FUNKY_3: usize = 20;
pub(super) const FUNKY_4: usize = 21;

pub(super) const ROWS: usize = 22;

/// The chart, in lever divisions 0-10 (switches 0 or 1), in its own order.
#[rustfmt::skip]
pub(super) const CHART: [[f32; ROW_LEN]; ROWS] = [
    // STRING 1 (p.14)
    [0.5, 0.5, 0.5, 0.0, 4.0, 8.0, 6.0, 8.0, 7.0, 6.0, 6.0, 4.0, 2.5, 10.0, 0.5, 6.0, 10.0, 6.0, 2.0, 9.5, 5.0, 10.0, 0.0, 0.0, 0.0, 1.0],
    // STRING 2 (p.14)
    [0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.5, 0.5, 10.0, 10.0, 2.0, 10.0, 0.0, 2.0, 0.0, 10.0, 0.0, 1.0],
    // STRING 3 (p.14)
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 8.0, 7.0, 10.0, 4.0, 10.0, 0.0, 5.0, 0.0, 10.0, 0.0, 1.0],
    // STRING 4 (p.14)
    [0.0, 0.0, 0.0, 0.0, 3.0, 0.0, 6.0, 0.0, 4.0, 4.0, 4.0, 6.0, 2.0, 10.0, 0.0, 4.0, 6.0, 10.0, 2.5, 10.0, 2.5, 0.0, 6.5, 10.0, 0.0, 1.0],
    // BRASS 1 (p.15)
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 4.0, 7.0, 7.0, 8.0, 7.0, 2.0, 10.0, 0.0, 5.0, 10.0, 10.0, 2.0, 10.0, 2.0, 10.0, 5.0, 7.0, 0.0, 1.0],
    // BRASS 2 (p.15)
    [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 6.0, 2.5, 8.0, 5.5, 8.0, 6.0, 3.5, 10.0, 0.0, 7.0, 6.0, 8.0, 1.5, 10.0, 3.5, 0.0, 6.0, 10.0, 0.0, 1.0],
    // FLUTE (p.15)
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 6.0, 10.0, 10.0, 2.0, 10.0, 2.0, 7.5, 2.5, 10.0, 0.0, 1.0],
    // BRASS 3 (p.15)
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 7.0, 5.5, 7.0, 4.0, 4.0, 2.0, 10.0, 0.0, 4.0, 6.0, 5.0, 2.5, 10.0, 3.0, 6.0, 4.5, 10.0, 0.0, 1.0],
    // ELECTRIC PIANO (p.15)
    [0.5, 0.0, 4.0, 0.0, 0.0, 0.0, 3.0, 2.0, 6.0, 6.0, 0.0, 6.0, 2.0, 10.0, 0.5, 0.0, 4.5, 4.5, 4.0, 8.0, 3.0, 10.0, 0.5, 0.5, 1.0, 0.0],
    // BASS (p.15)
    [0.0, 0.0, 7.0, 0.0, 0.0, 9.0, 2.0, 9.0, 3.0, 8.0, 0.0, 4.0, 2.0, 10.0, 0.0, 2.0, 7.0, 0.0, 0.0, 10.0, 8.0, 3.5, 0.0, 0.0, 1.0, 1.0],
    // CLAVICHORD 1 (p.15)
    [0.0, 0.0, 8.0, 0.0, 4.0, 6.0, 4.0, 4.0, 4.0, 4.0, 0.0, 8.0, 2.0, 10.0, 0.0, 0.0, 6.0, 4.0, 0.0, 8.0, 2.5, 10.0, 0.0, 0.0, 1.0, 0.0],
    // CLAVICHORD 2 (p.15)
    [0.0, 0.0, 9.5, 0.0, 2.0, 0.0, 1.0, 2.0, 0.0, 9.5, 0.0, 6.0, 4.0, 6.0, 0.0, 0.0, 4.0, 3.0, 2.0, 9.5, 4.0, 10.0, 0.0, 0.5, 1.0, 1.0],
    // HARPSICHORD 1 (p.15)
    [0.0, 0.0, 7.0, 0.0, 5.5, 2.0, 7.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 6.0, 2.0, 2.0, 10.0, 0.0, 10.0, 0.0, 0.0, 1.0, 0.0],
    // HARPSICHORD 2 (p.15)
    [0.0, 0.0, 7.0, 0.0, 6.0, 0.0, 7.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 6.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
    // ORGAN 1 (p.16)
    [0.0, 0.0, 0.0, 0.0, 3.5, 10.0, 3.5, 10.0, 0.0, 0.5, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0, 10.0, 0.0, 0.0, 0.5, 0.5, 0.0, 1.0],
    // ORGAN 2 (p.16)
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 10.0, 0.0, 0.5, 0.5, 0.5, 0.5, 10.0, 0.5, 0.5, 3.5, 4.0, 0.5, 10.0, 0.5, 0.5, 0.5, 0.5, 1.0, 0.0],
    // GUITAR 1 (p.16)
    [0.0, 0.0, 6.0, 0.0, 4.0, 4.0, 5.0, 5.0, 4.0, 4.0, 1.0, 4.0, 3.0, 7.0, 0.0, 0.0, 5.0, 3.0, 3.0, 10.0, 3.0, 10.0, 2.0, 10.0, 1.0, 0.0],
    // GUITAR 2 (p.16)
    [0.0, 0.0, 2.5, 0.0, 2.0, 6.0, 3.0, 5.5, 7.0, 8.0, 0.0, 7.0, 2.0, 10.0, 0.0, 0.0, 6.0, 2.0, 2.0, 10.0, 2.0, 10.0, 0.0, 10.0, 0.0, 1.0],
    // FUNKY 1 (p.16)
    [5.0, 1.5, 7.0, 0.0, 3.0, 9.5, 1.5, 9.5, 9.5, 8.0, 0.0, 2.5, 4.0, 9.5, 0.0, 1.5, 3.0, 9.5, 0.0, 9.5, 10.0, 10.0, 10.0, 10.0, 1.0, 1.0],
    // FUNKY 2 (p.16)
    [0.0, 0.0, 0.0, 0.0, 4.0, 4.0, 5.0, 7.0, 8.0, 8.0, 4.0, 4.0, 0.0, 10.0, 0.0, 2.0, 5.5, 4.0, 0.0, 10.0, 4.0, 0.0, 0.0, 8.0, 0.0, 1.0],
    // FUNKY 3 (p.16)
    [7.0, 1.5, 5.5, 0.0, 3.5, 10.0, 2.5, 10.0, 10.0, 10.0, 10.0, 8.0, 3.5, 9.0, 8.0, 0.0, 5.5, 10.0, 2.5, 10.0, 10.0, 10.0, 5.5, 9.5, 1.0, 0.0],
    // FUNKY 4 (p.16)
    [0.0, 0.0, 0.0, 0.0, 4.0, 10.0, 4.0, 10.0, 10.0, 10.0, 3.0, 3.0, 2.0, 10.0, 10.0, 0.0, 6.0, 8.0, 0.0, 10.0, 10.0, 9.5, 6.0, 10.0, 0.0, 1.0],
];
