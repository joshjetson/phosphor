//! The fixed filters either side of the bucket brigade, and the coupling
//! capacitor after them.
//!
//! The service manual draws them — a third-order low-pass with a notch
//! before the line and a fifth-order one with two notches after it, each
//! built from state-variable sections and a pole — and gives no values. So
//! they are fitted to what it does publish: 30 Hz–15 kHz within ±1 dB at a
//! 6 ms delay and about −4 dB at 15 kHz at 26 ms. The hold's droop and the
//! charge carry, which follow the clock, take −0.2 dB and −3.1 dB of that
//! at those two delays, so the two filters together are fitted flat within
//! ±0.1 dB to 14 kHz and −0.35 dB at 15 kHz, then as steep as their orders
//! allow: −11 dB at 18 kHz, −27 dB at 20 kHz, −74 dB at the deepest notch.
//! The anti-alias filter alone is −16 dB at 21 kHz, which is how much of a
//! tone just past half the slowest clock folds back.
//!
//! # Why every corner is prewarped at 15 kHz
//!
//! Filters this steep this close to the band's edge move with the rate:
//! prewarped each at its own corner, the response at 15 kHz differed by
//! 0.8 dB between 88.2 and 96 kHz. Prewarped together at 15 kHz — where the
//! specification is quoted — every section lands on the analogue curve
//! there at every rate, and the band below it agrees within 0.05 dB from
//! 88.2 to 192 kHz. What moves with the rate is the stopband, a little,
//! where nothing is heard.

use crate::dc_block::DcBlock;
use crate::filter::{OnePole, Svf, SvfCoeffs};

/// The anti-alias filter: a pole, and a low-pass section with a notch.
const AA_POLE_HZ: f64 = 28_806.0;
const AA_SECTION: Section = Section { hz: 19_689.0, q: 1.335_1, zero_hz: 25_644.0 };
/// The reconstruction filter: a pole and two low-pass sections with
/// notches.
const RECON_POLE_HZ: f64 = 30_844.0;
const RECON_SECTIONS: [Section; 2] = [
    Section { hz: 16_681.0, q: 2.999_4, zero_hz: 28_947.0 },
    Section { hz: 20_572.0, q: 0.630_1, zero_hz: 32_496.0 },
];
/// Where every corner is prewarped; see the module notes.
const MATCH_HZ: f64 = 15_000.0;
/// The output coupling capacitor's corner.
const COUPLING_HZ: f64 = 5.0;

/// Anything smaller than this is zero, and zero is faster.
pub(super) const DENORMAL_FLOOR: f64 = 1.0e-30;

/// An analogue low-pass section with a notch: corner, Q, and the zero pair.
#[derive(Clone, Copy)]
struct Section {
    hz: f64,
    q: f64,
    zero_hz: f64,
}

/// The bilinear transform's `g` for an analogue corner at `hz`, prewarped
/// at [`MATCH_HZ`] rather than at the corner itself — or, at a rate too low
/// to carry 15 kHz at all, at a quarter of the rate, which keeps every `g`
/// positive and so every section stable.
fn prewarped(hz: f64, rate: f64) -> f64 {
    let at = MATCH_HZ.min(0.25 * rate);
    (std::f64::consts::PI * at / rate).tan() * hz / at
}

/// One section's coefficients at a rate. The notch is the section's high
/// pass weighted by the ratio of the pole's and the zero's corners squared,
/// plus its low pass, which puts the zero pair on `zero_hz` and keeps the
/// gain at DC exactly one.
#[derive(Clone, Copy)]
struct Notch {
    coeffs: SvfCoeffs,
    high: f64,
}

impl Notch {
    fn design(section: Section, rate: f64) -> Self {
        let ratio = section.hz / section.zero_hz;
        Self { coeffs: SvfCoeffs::from_g(prewarped(section.hz, rate), 1.0 / section.q), high: ratio * ratio }
    }

    #[inline]
    fn tick(&self, state: &mut Svf, x: f64) -> f64 {
        let (low, _, high) = state.tick_with(x, self.coeffs);
        self.high.mul_add(high, low)
    }
}

/// The trapezoidal one-pole's `g / (1 + g)` for a corner, prewarped as the
/// sections are.
fn pole(hz: f64, rate: f64) -> f64 {
    let g = prewarped(hz, rate);
    g / (1.0 + g)
}

/// Every filter coefficient, for one rate.
#[derive(Clone, Copy)]
pub(super) struct FilterDesign {
    aa_pole: f64,
    aa: Notch,
    recon_pole: f64,
    recon: [Notch; 2],
    /// The coupling capacitors' coefficient: after the reconstruction
    /// filter, and on each side's output after the expander.
    pub(super) coupling: f64,
}

impl FilterDesign {
    pub(super) fn new(rate: f64) -> Self {
        Self {
            aa_pole: pole(AA_POLE_HZ, rate),
            aa: Notch::design(AA_SECTION, rate),
            recon_pole: pole(RECON_POLE_HZ, rate),
            recon: RECON_SECTIONS.map(|s| Notch::design(s, rate)),
            coupling: DcBlock::coefficient(COUPLING_HZ, rate),
        }
    }
}

/// The anti-alias filter's memory.
#[derive(Clone, Copy, Default)]
pub(super) struct AntiAlias {
    pole: OnePole,
    section: Svf,
}

impl AntiAlias {
    #[inline]
    pub(super) fn tick(&mut self, x: f64, d: &FilterDesign) -> f64 {
        d.aa.tick(&mut self.section, self.pole.low_trapezoid(x, d.aa_pole))
    }

    pub(super) fn flush(&mut self) {
        self.pole.flush_below(DENORMAL_FLOOR);
        self.section.flush_below(DENORMAL_FLOOR);
    }
}

/// The reconstruction filter's memory, and the coupling capacitor after
/// it — inside the feedback loop, so no offset can walk round it.
#[derive(Clone, Copy, Default)]
pub(super) struct Reconstruction {
    pole: OnePole,
    sections: [Svf; 2],
    coupling: DcBlock,
}

impl Reconstruction {
    #[inline]
    pub(super) fn tick(&mut self, x: f64, d: &FilterDesign) -> f64 {
        let x = self.pole.low_trapezoid(x, d.recon_pole);
        let x = d.recon[0].tick(&mut self.sections[0], x);
        let x = d.recon[1].tick(&mut self.sections[1], x);
        self.coupling.tick(x, d.coupling)
    }

    pub(super) fn flush(&mut self) {
        self.pole.flush_below(DENORMAL_FLOOR);
        self.sections.iter_mut().for_each(|s| s.flush_below(DENORMAL_FLOOR));
        self.coupling.flush_below(DENORMAL_FLOOR);
    }
}

/// What the two filters together do to `hz` at `rate`, in decibels — the
/// digital sections exactly, each the analogue curve at its prewarped
/// frequency. For the tests that hold the designed curve to the measured
/// one, and that predict what folds and what is imaged.
#[cfg(test)]
pub(super) fn filters_db(hz: f64, rate: f64) -> f64 {
    aa_db(hz, rate) + recon_db(hz, rate)
}

#[cfg(test)]
pub(super) fn aa_db(hz: f64, rate: f64) -> f64 {
    pole_db(hz, AA_POLE_HZ, rate) + section_db(hz, AA_SECTION, rate)
}

#[cfg(test)]
pub(super) fn recon_db(hz: f64, rate: f64) -> f64 {
    pole_db(hz, RECON_POLE_HZ, rate) + RECON_SECTIONS.iter().map(|&s| section_db(hz, s, rate)).sum::<f64>()
}

/// Where `hz` lands against a corner at `corner` once both are through the
/// bilinear transform as the design prewarps them.
#[cfg(test)]
fn warped(hz: f64, corner: f64, rate: f64) -> f64 {
    (std::f64::consts::PI * hz / rate).tan() / prewarped(corner, rate)
}

#[cfg(test)]
fn pole_db(hz: f64, corner: f64, rate: f64) -> f64 {
    -10.0 * (1.0 + warped(hz, corner, rate).powi(2)).log10()
}

#[cfg(test)]
fn section_db(hz: f64, s: Section, rate: f64) -> f64 {
    let r = warped(hz, s.hz, rate);
    let z = warped(hz, s.zero_hz, rate);
    let num = (1.0 - z * z).abs().max(1.0e-12);
    let den = ((1.0 - r * r).powi(2) + (r / s.q).powi(2)).sqrt();
    20.0 * (num / den).log10()
}
