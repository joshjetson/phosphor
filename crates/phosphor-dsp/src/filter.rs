//! The plain state-variable filter: one two-pole section, all three outputs.
//!
//! The topology-preserving (trapezoidal) form — stable at any cutoff below
//! Nyquist, and free of the zipper a naive biquad makes when its corner
//! moves. This is the unvoiced one: no clamps, no saturation, no denormal
//! floors. Instruments that need a character of their own keep their own
//! (the TEO-5's SEM morph, the compressor's sidechain with its floors); the
//! drum rack and the sampler's chop analysis want exactly this and share it.

use std::f64::consts::PI;

/// Below this a memory fed silence is let go to exact zero: six hundred
/// decibels under full scale, where nothing is heard. Left alone, a
/// trapezoidal section fed silence can circle just above the subnormals
/// forever — its products flush to zero while its memory does not — and
/// an instrument or effect holding one would never be at rest.
pub(crate) const LET_GO: f64 = 1.0e-30;

/// After a sample of input `x` into a one-pole whose memory is `state`:
/// fed silence and under [`LET_GO`], the memory is emptied. For the poles
/// instruments and effects keep as a bare number rather than a
/// [`OnePole`]; decided sample by sample, as [`Svf::let_go`] is.
#[inline]
pub(crate) fn let_go(state: &mut f64, x: f64) {
    if x == 0.0 && state.abs() < LET_GO {
        *state = 0.0;
    }
}

/// The coefficients one corner and one Q name.
///
/// Worth holding when the corner stands still: `tan` per sample is most of
/// what a fixed filter costs, and an analysis pass over ten minutes of audio
/// runs it tens of millions of times.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SvfCoeffs {
    k: f64,
    a1: f64,
    a2: f64,
    a3: f64,
}

impl SvfCoeffs {
    /// `cutoff` and `sr` in Hz; `q` of 0.707 is the flat Butterworth corner.
    #[must_use]
    pub fn new(cutoff: f64, q: f64, sr: f64) -> Self {
        Self::from_g((PI * cutoff / sr).tan(), 1.0 / q)
    }

    /// From the prewarped corner `g` (`tan(π·cutoff/sr)`) and the damping
    /// `k` (1/Q) — for a voice that works `g` out at a control rate and
    /// slides it from sample to sample, which costs a division a sample
    /// rather than a `tan`.
    #[must_use]
    pub fn from_g(g: f64, k: f64) -> Self {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { k, a1, a2, a3 }
    }

    /// The four numbers a section runs on, `[k, a1, a2, a3]`: for a bank
    /// that keeps many sections side by side in lanes of its own and runs
    /// them as [`Svf::tick_with`] does.
    #[must_use]
    pub(crate) fn terms(self) -> [f64; 4] {
        [self.k, self.a1, self.a2, self.a3]
    }
}

/// One two-pole section's memory.
#[derive(Debug, Clone, Copy, Default)]
pub struct Svf {
    ic1eq: f64,
    ic2eq: f64,
}

impl Svf {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the section holds nothing: silence in puts silence out and
    /// leaves it as it is — what an effect at rest asks of its filters.
    #[must_use]
    pub(crate) fn is_still(&self) -> bool {
        self.ic1eq == 0.0 && self.ic2eq == 0.0
    }

    /// Let go of a memory smaller than `floor` either way. A tail dying
    /// under flush-to-zero can stick just above the smallest normal
    /// number, where each step's change is flushed away and the state
    /// never reaches zero; this is the way out, far below hearing.
    #[inline]
    pub(crate) fn settle(&mut self, floor: f64) {
        if self.ic1eq.abs() < floor && self.ic2eq.abs() < floor {
            (self.ic1eq, self.ic2eq) = (0.0, 0.0);
        }
    }

    /// One sample through fixed coefficients: `(low, band, high)`.
    #[inline]
    pub fn tick_with(&mut self, x: f64, c: SvfCoeffs) -> (f64, f64, f64) {
        let v3 = x - self.ic2eq;
        let v1 = c.a1 * self.ic1eq + c.a2 * v3;
        let v2 = self.ic2eq + c.a2 * self.ic1eq + c.a3 * v3;

        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;

        (v2, v1, x - c.k * v1 - v2)
    }

    /// One sample with the corner named afresh — for a corner that moves.
    #[inline]
    pub fn tick(&mut self, x: f64, cutoff: f64, q: f64, sr: f64) -> (f64, f64, f64) {
        self.tick_with(x, SvfCoeffs::new(cutoff, q, sr))
    }

    pub fn bandpass(&mut self, x: f64, cutoff: f64, q: f64, sr: f64) -> f64 {
        self.tick(x, cutoff, q, sr).1
    }

    pub fn lowpass(&mut self, x: f64, cutoff: f64, q: f64, sr: f64) -> f64 {
        self.tick(x, cutoff, q, sr).0
    }

    pub fn highpass(&mut self, x: f64, cutoff: f64, q: f64, sr: f64) -> f64 {
        self.tick(x, cutoff, q, sr).2
    }

    /// One sample through the all-pass the same coefficients make: flat in
    /// level, and exactly twice the low-pass's phase at every frequency —
    /// the bilinear transform maps the all-pass's mirrored numerator onto
    /// the low-pass's zeros at Nyquist. So one all-pass section lines a dry
    /// signal up with two identical low-pass sections.
    #[inline]
    pub fn allpass_with(&mut self, x: f64, c: SvfCoeffs) -> f64 {
        let (low, band, high) = self.tick_with(x, c);
        low - c.k * band + high
    }

    /// Zero whichever half of the memory has decayed below `floor`.
    ///
    /// For an effect that runs on silence: a section left ringing down
    /// reaches subnormal numbers, which are slow on some processors, and
    /// zero is both exact and fast. Called every so often, not per sample.
    pub fn flush_below(&mut self, floor: f64) {
        if self.ic1eq.abs() < floor {
            self.ic1eq = 0.0;
        }
        if self.ic2eq.abs() < floor {
            self.ic2eq = 0.0;
        }
    }

    /// Whether the memory is empty: silence in is silence out, and the
    /// section stays as it is — what a resting instrument or effect asks.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.ic1eq == 0.0 && self.ic2eq == 0.0
    }

    /// After a sample of input `x`: a section fed silence whose memory has
    /// fallen under [`LET_GO`] is emptied. Decided sample by sample, so the
    /// moment is the same whatever the block size.
    #[inline]
    pub(crate) fn let_go(&mut self, x: f64) {
        if x == 0.0 && self.ic1eq.abs() < LET_GO && self.ic2eq.abs() < LET_GO {
            *self = Self::default();
        }
    }
}

/// One pole: the gentlest low-pass, and the high-pass that is its input
/// less its output.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnePole {
    state: f64,
}

impl OnePole {
    /// The coefficient for a corner at `hz`, exact at any rate (the pole
    /// at `exp(−2π·hz/sr)`).
    #[must_use]
    pub fn coefficient(hz: f64, sr: f64) -> f64 {
        1.0 - (-std::f64::consts::TAU * hz / sr).exp()
    }

    #[inline]
    pub fn low(&mut self, x: f64, a: f64) -> f64 {
        self.state += a * (x - self.state);
        self.state
    }

    #[inline]
    pub fn high(&mut self, x: f64, a: f64) -> f64 {
        x - self.low(x, a)
    }

    /// The trapezoidal (topology-preserving) low-pass, for a corner that is
    /// the specification: its −3 dB point lands exactly on the corner at
    /// every rate, and it has a zero at Nyquist, where the impulse-invariant
    /// [`OnePole::low`] has none. `gain` is `g / (1 + g)` for the prewarped
    /// corner `g`, as [`crate::fx::reverb::tpt_gain`] works it out.
    #[inline]
    pub fn low_trapezoid(&mut self, x: f64, gain: f64) -> f64 {
        let v = (x - self.state) * gain;
        let low = v + self.state;
        self.state = low + v;
        low
    }

    /// Zero the memory once it has decayed below `floor`, rather than let
    /// it fall into subnormal numbers. Called now and then, not per sample.
    pub fn flush_below(&mut self, floor: f64) {
        if self.state.abs() < floor {
            self.state = 0.0;
        }
    }

    /// Whether the memory is empty: silence in is silence out, and the pole
    /// stays as it is.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.state == 0.0
    }

    /// After a sample of input `x`: a pole fed silence whose memory has
    /// fallen under [`LET_GO`] is emptied, sample by sample as
    /// [`Svf::let_go`] is.
    #[inline]
    pub(crate) fn let_go(&mut self, x: f64) {
        let_go(&mut self.state, x);
    }

    pub fn reset(&mut self) {
        self.state = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// A one-pole is 3 dB down at its corner, and its low and high parts
    /// add back up to the input.
    #[test]
    fn a_one_pole_corners_where_it_is_told() {
        let a = OnePole::coefficient(1_000.0, SR);
        let (mut low, mut split) = (OnePole::default(), OnePole::default());
        let n = (SR * 0.5) as usize;
        let mut peak = 0.0f64;
        for i in 0..n {
            let x = (std::f64::consts::TAU * 1_000.0 * i as f64 / SR).sin();
            let y = low.low(x, a);
            if i > n / 2 {
                peak = peak.max(y.abs());
            }
            let mut copy = split;
            assert!((copy.low(x, a) + split.high(x, a) - x).abs() < 1.0e-12);
        }
        // The sampled pole's corner sits a hair off the analogue's.
        assert!((peak - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.01, "{peak}");
    }

    /// Steady-state peak of a sine at `hz` through one output.
    fn gain_at(hz: f64, pick: fn((f64, f64, f64)) -> f64) -> f64 {
        let c = SvfCoeffs::new(1_000.0, std::f64::consts::FRAC_1_SQRT_2, SR);
        let mut f = Svf::new();
        let n = (SR * 0.5) as usize;
        let mut peak = 0.0f64;
        for i in 0..n {
            let x = (std::f64::consts::TAU * hz * i as f64 / SR).sin();
            let y = pick(f.tick_with(x, c));
            if i > n / 2 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    #[test]
    fn each_output_passes_its_own_band() {
        let low = |t: (f64, f64, f64)| t.0;
        let high = |t: (f64, f64, f64)| t.2;
        assert!(gain_at(100.0, low) > 0.95, "the low pass cut its pass band");
        assert!(gain_at(10_000.0, low) < 0.02, "the low pass let the top through");
        assert!(gain_at(10_000.0, high) > 0.95, "the high pass cut its pass band");
        assert!(gain_at(100.0, high) < 0.02, "the high pass let the bottom through");
        let corner = gain_at(1_000.0, low);
        assert!((corner - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.02, "corner at {corner}");
    }

    /// Held coefficients and fresh ones are the same filter, bit for bit —
    /// the drum rack moved onto this without its sound moving at all.
    #[test]
    fn held_and_fresh_coefficients_agree_exactly() {
        let c = SvfCoeffs::new(2_345.0, 3.0, SR);
        let (mut a, mut b) = (Svf::new(), Svf::new());
        for i in 0..2_000 {
            let x = ((i * 7919) % 101) as f64 / 50.0 - 1.0;
            assert_eq!(a.tick_with(x, c), b.tick(x, 2_345.0, 3.0, SR));
        }
    }
}
