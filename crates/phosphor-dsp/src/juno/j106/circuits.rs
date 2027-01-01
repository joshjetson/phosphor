//! The shared Juno circuits at the Juno-106's own values: its high-pass
//! after the voice sum, and its chorus buttons.

use crate::bbd_chorus::{ChorusTable, Sweep};

use super::super::hpf::{one_pole_gain, BassShelf, OnePole};

// ── HPF ──
//
// One stage after the six voices are summed, not one per voice (**V**,
// schematic). Its four positions, fitted to a noise sweep of a unit to
// 0.55 dB: 0 is a *bass boost*, a first-order shelf from +1.4 dB at the top
// to +10.5 dB at the bottom with its corners near 59 and 170 Hz (the pair
// near 72 Hz cancel); 1 is flat; 2 and 3 are one-pole high-passes at 236
// and 754 Hz. Seventy of the 128 factory patches sit on position 0, which
// is most of why a 106 has more bass than a 60.

pub(super) const SHELF_POLE_HZ: f64 = 59.4;
pub(super) const SHELF_ZERO_HZ: f64 = 170.0;
pub(super) const SHELF_TOP_DB: f64 = 1.4;
pub(super) const HPF_CORNERS: [f64; 2] = [236.0, 754.0];

#[derive(Debug, Clone)]
pub(super) struct OutputHpf {
    shelf: BassShelf,
    pole: OnePole,
    /// `g` and `1 + g` for positions 2 and 3, worked out at the rate.
    corners: [(f64, f64); 2],
}

impl OutputHpf {
    pub(super) fn new(sr: f64) -> Self {
        Self {
            shelf: BassShelf::new(SHELF_POLE_HZ, SHELF_ZERO_HZ, SHELF_TOP_DB, sr),
            pole: OnePole::default(),
            corners: HPF_CORNERS.map(|hz| one_pole_gain(hz, sr)),
        }
    }

    pub(super) fn reset(&mut self) {
        self.shelf.reset();
        self.pole.reset();
    }

    /// Whether both sections are empty. The one its switch is not on is
    /// asked too: it still holds what it had when the switch left it, and
    /// plays that out when the switch comes back.
    pub(super) fn is_silent(&self) -> bool {
        self.shelf.is_silent() && self.pole.is_silent()
    }

    pub(super) fn process(&mut self, input: f64, position: usize) -> f64 {
        match position {
            0 => self.shelf.process(input),
            1 => input,
            _ => {
                let (g, one_plus_g) = self.corners[(position - 2).min(1)];
                self.pole.highpass(input, g, one_plus_g)
            }
        }
    }
}

// ── Chorus ──
//
// Both MN3009 lines round one centre delay, 3.30 ms (**V**, from click
// timing on a 106), swung in antiphase. Mode I runs at 0.514 Hz (**V**,
// measured on a 106) and swings 2.13 ms either way (**V**). Mode II's
// 0.842 Hz and ±1.71 ms, and the both-buttons mode's 7.85 Hz sine at
// ±0.24 ms, are a Juno-6's measurements (**E** for the 106). The mix is the
// J6's measured 0.863 dry to 1.257 delayed.

const CENTRE: f64 = 0.0033;
const DRY: f32 = 0.863;
const WET: f32 = 1.257;

/// The lines' hiss, as a peak level (**E**). The 106's chorus is known for
/// hissing audibly, but no measurement of how much has been published, so
/// the level is chosen: 70 dB under one voice at full scale in RMS, where
/// it is heard in a quiet passage and a chorus tail and lost under any
/// played note. A uniform noise's RMS is 1/√3 of its peak, as a full
/// sawtooth's is, so the peak is the voice's 1.0 brought down 70 dB.
const HISS: f32 = 3.2e-4;

const fn mode(rate: f64, swing: f64, shape: Sweep) -> ChorusTable {
    ChorusTable { rate, centre: CENTRE, swing, shape, invert_r: true, dry: DRY, wet: WET, hiss: HISS }
}

/// I, II and I+II.
pub(super) const CHORUS: [ChorusTable; 3] = [
    mode(0.514, 0.00213, Sweep::Triangle),
    mode(0.842, 0.00171, Sweep::Triangle),
    mode(7.85, 0.00024, Sweep::Sine),
];
