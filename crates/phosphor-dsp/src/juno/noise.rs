//! The noise source the six voices share.

use super::TWO_PI;

// ── Noise generator ──
//
// One source shared by all six voices, as on the instrument, low-passed at
// 5 kHz — the noise on a Juno is a soft wash rather than a hiss, and the
// filter is in the voice board ahead of the mixer.

const NOISE_CORNER_HZ: f64 = 5000.0;

#[derive(Debug, Clone)]
pub(super) struct NoiseGen {
    state: u32,
    lp: f64,
    coeff: f64,
    makeup: f64,
}

impl NoiseGen {
    pub(super) fn new(sr: f64) -> Self {
        let coeff = 1.0 - (-TWO_PI * NOISE_CORNER_HZ / sr).exp();
        Self {
            state: 12345,
            lp: 0.0,
            coeff,
            // The filter costs the source most of its power; this puts the
            // level back where the slider expects it.
            makeup: ((2.0 - coeff) / coeff).sqrt(),
        }
    }

    pub(super) fn tick(&mut self) -> f64 {
        self.state = self.state.wrapping_mul(1103515245).wrapping_add(12345);
        let white = f64::from(self.state as i32) / f64::from(i32::MAX);
        self.lp += self.coeff * (white - self.lp);
        self.lp * self.makeup
    }
}
