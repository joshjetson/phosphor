//! Whether the voice is saying a consonant: the high band's share of the
//! voice's energy, as the VSM 201 compares its top channel with a low-pass
//! and the EMS its high band with its low.
//!
//! `r = E(voice above 4 kHz) / E(voice)`, both over 10 ms. On two voices
//! it measured bimodal — 71–74% of the voiced samples under 0.1, 11–15%
//! over 0.8 — so a soft decision between 0.25 and 0.5 separates them
//! cleanly: `u = smoothstep((r − 0.25)/0.25)`. It drives the `hiss`, noise
//! put into the carrier while the voice is a fricative, so "sh" and "f"
//! speak on a carrier with nothing up there to shape.

use std::f64::consts::PI;

use crate::filter::{Svf, SvfCoeffs};

/// Where the high band starts, hertz.
const SPLIT_HZ: f64 = 4_000.0;

/// The energies' window, seconds.
const WINDOW_S: f64 = 0.010;

/// The decision's window on the high band's share.
const FROM: f64 = 0.25;
const WIDTH: f64 = 0.25;

/// The detector at one rate.
#[derive(Debug, Clone)]
pub(super) struct Unvoiced {
    high: Svf,
    high_c: SvfCoeffs,
    a: f64,
    e_high: f64,
    e_all: f64,
}

impl Unvoiced {
    pub(super) fn new(fs: f64) -> Self {
        let g = (PI * SPLIT_HZ.min(0.45 * fs) / fs).tan();
        Self {
            high: Svf::new(),
            high_c: SvfCoeffs::from_g(g, std::f64::consts::SQRT_2),
            a: f64::from(super::follow::one_pole(WINDOW_S, fs)),
            e_high: 0.0,
            e_all: 0.0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.high = Svf::new();
        (self.e_high, self.e_all) = (0.0, 0.0);
    }

    /// One sample of the voice: how unvoiced it is, 0 to 1.
    #[inline]
    pub(super) fn tick(&mut self, x: f64) -> f64 {
        let h = self.high.tick_with(x, self.high_c).2;
        self.e_high += self.a * (h * h - self.e_high);
        self.e_all += self.a * (x * x - self.e_all);
        if self.e_all < 1.0e-12 {
            return 0.0;
        }
        let t = ((self.e_high / self.e_all - FROM) / WIDTH).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    pub(super) fn flush_below(&mut self, floor: f64) {
        self.high.flush_below(floor);
        if self.e_all < floor {
            (self.e_high, self.e_all) = (0.0, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vowel-like low tone reads voiced; hiss above 4 kHz reads unvoiced.
    #[test]
    fn a_fricative_is_told_from_a_vowel() {
        let fs = 48_000.0;
        let mut detector = Unvoiced::new(fs);
        let mut u = 0.0;
        for n in 0..9_600 {
            u = detector.tick(0.2 * (std::f64::consts::TAU * 220.0 * n as f64 / fs).sin());
        }
        assert!(u < 0.01, "a vowel read as unvoiced: {u}");
        let mut noise = crate::noise::Noise::new(3);
        let mut hp = Svf::new();
        let c = SvfCoeffs::new(5_000.0, 0.707, fs);
        for _ in 0..9_600 {
            u = detector.tick(0.2 * hp.tick_with(noise.tick(), c).2);
        }
        assert!(u > 0.99, "a fricative read as voiced: {u}");
    }
}
