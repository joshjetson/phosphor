//! A sawtooth and a narrow pulse with no aliasing at all: the integral of
//! a band-limited impulse train.
//!
//! A polyBLEP edge (see `blep`) leaves the harmonics past Nyquist some 40
//! to 70 dB down, which an instrument's filter covers. A carrier that is
//! heard through nothing but a filter bank — the vocoder's robot — wants
//! more: every harmonic the bank passes, and none folded back between them.
//!
//! So the saw is built from what it is the integral of. A rising ramp that
//! falls once a cycle has the slope `1/π` a radian and a step of −2: its
//! derivative is `−(1/π)·D(θ)`, with `D(θ) = Σ 2·cos(kθ)` the Dirichlet
//! kernel — closed form `sin((N + ½)θ) / sin(θ/2) − 1` for the `N`
//! harmonics below the cut. Summing that a sample at a time gives a saw
//! with exactly those `N` harmonics and nothing else; the only error is the
//! sum's own, a gentle lift of the top harmonics (0.4 dB at 0.17 fs, 3 dB
//! at 0.45 fs), never a new frequency.
//!
//! The kernel is read at the middle of each step, so the sum is the
//! integral up to the sample with no half-sample lag, and a start in the
//! middle of a cycle — where the saw is zero — has no offset to lose. The
//! sum leaks nothing (a leak shifts the low harmonics' phase, and the saw
//! off its centre with them); the house's 5 Hz output coupling keeps it
//! centred instead through a long glide. Everything is in `f64` and
//! deterministic, so a render is the same render however it is cut.

use std::f64::consts::TAU;

use crate::dc_block::{DcBlock, OUTPUT_HZ};

/// The highest harmonic kept, as a fraction of the sample rate.
const CUT: f64 = 0.45;

/// Below this, `sin(θ/2)` is taken as zero and the kernel as its limit.
const NEAR_ZERO: f64 = 1.0e-9;

/// How wide the pulse is, as a part of the cycle: narrow, for bite.
pub(crate) const PULSE_DUTY: f64 = 0.1;

/// Where the oscillator starts: mid-cycle, where the saw crosses zero.
const START_PHASE: f64 = 0.5;

/// `Σₖ₌₁ᴺ 2·cos(kθ)`.
#[inline]
fn dirichlet(theta: f64, harmonics: u32) -> f64 {
    let half = (0.5 * theta).sin();
    if half.abs() < NEAR_ZERO {
        return 2.0 * f64::from(harmonics);
    }
    ((f64::from(harmonics) + 0.5) * theta).sin() / half - 1.0
}

/// A band-limited saw, and a narrow pulse from the same phase.
#[derive(Debug, Clone)]
pub(crate) struct BlitOsc {
    /// Where in the cycle, 0..1.
    phase: f64,
    saw: f64,
    pulse: f64,
    couple: [DcBlock; 2],
    couple_a: f64,
    sample_rate: f64,
}

impl BlitOsc {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let mut osc = Self {
            phase: START_PHASE,
            saw: 0.0,
            pulse: 0.0,
            couple: [DcBlock::new(); 2],
            couple_a: 1.0,
            sample_rate: 48_000.0,
        };
        osc.set_sample_rate(sample_rate);
        osc
    }

    pub(crate) fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(1.0);
        self.couple_a = DcBlock::coefficient(OUTPUT_HZ, self.sample_rate);
        self.reset();
    }

    /// Back to the middle of a cycle, each wave at the value it has there:
    /// the saw at zero, the pulse — the saw less itself a duty later — at
    /// `2·duty`, its coupling already charged to it. A start with no step.
    pub(crate) fn reset(&mut self) {
        self.phase = START_PHASE;
        self.saw = 0.0;
        self.pulse = 2.0 * PULSE_DUTY;
        // A coupling settled on a wave with no offset passes it as it is.
        self.couple = [DcBlock::new(), DcBlock { x1: self.pulse, y1: self.pulse }];
    }

    /// One sample at `hz`: the saw, rising from −1 to 1, and a pulse
    /// [`PULSE_DUTY`] of a cycle wide, of height 2 and no offset.
    #[inline]
    pub(crate) fn tick(&mut self, hz: f64) -> (f64, f64) {
        let step = (hz / self.sample_rate).clamp(0.0, 0.5);
        if step > 0.0 {
            let harmonics = ((CUT / step) as u32).max(1);
            self.phase += step;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let theta = TAU * (self.phase - 0.5 * step);
            let here = dirichlet(theta, harmonics);
            let behind = dirichlet(theta - TAU * PULSE_DUTY, harmonics);
            let slope = 2.0 * step;
            self.saw -= slope * here;
            // The pulse is the saw less itself a duty later.
            self.pulse -= slope * (here - behind);
        }
        let a = self.couple_a;
        (self.couple[0].tick(self.saw, a), self.couple[1].tick(self.pulse, a))
    }

    /// Where in the cycle the oscillator is, 0..1.
    #[cfg(test)]
    fn phase(&self) -> f64 {
        self.phase
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{alias_db, dc_db};

    fn render(hz: f64, fs: f64, frames: usize) -> (Vec<f32>, Vec<f32>) {
        let mut osc = BlitOsc::new(fs);
        (0..frames).map(|_| osc.tick(hz)).map(|(s, p)| (s as f32, p as f32)).unzip()
    }

    /// **No aliasing.** Every partial of the saw and of the pulse is a
    /// harmonic, from the lowest robot note to the top of the voice's
    /// range, at every rate: whatever is not sits 90 dB or more down.
    #[test]
    fn nothing_folds_back() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for hz in [32.7, 130.81, 523.25, 1000.0] {
                let (saw, pulse) = render(hz, fs, 1 << 16);
                for (name, x) in [("saw", &saw), ("pulse", &pulse)] {
                    let alias = alias_db(x, &[hz], fs, fs / 2.0);
                    assert!(alias < -90.0, "{name} at {hz} Hz, {fs} Hz: aliasing {alias:.1} dB");
                }
            }
        }
    }

    /// No offset from the very first sample, and the saw's shape: between
    /// its edges it follows the ramp, to the ripple a band-limited edge has.
    #[test]
    fn it_is_a_centred_saw() {
        let fs = 48_000.0;
        let hz = 100.0;
        let (saw, pulse) = render(hz, fs, 1 << 16);
        assert!(dc_db(&saw) < -80.0, "the saw has an offset: {:.1} dB", dc_db(&saw));
        assert!(dc_db(&pulse) < -80.0, "the pulse has an offset: {:.1} dB", dc_db(&pulse));
        let mut osc = BlitOsc::new(fs);
        let mut worst = 0.0f64;
        for _ in 0..4_800 {
            let (s, _) = osc.tick(hz);
            if (0.2..0.8).contains(&osc.phase()) {
                worst = worst.max((s - (2.0 * osc.phase() - 1.0)).abs());
            }
        }
        assert!(worst < 0.03, "the saw strays from the ramp by {worst}");
    }

    /// An octave's glide, the harmonic count changing under it all the
    /// way, keeps the saw a saw: bounded by a band-limited edge's own
    /// overshoot, its top harmonics lifted a little by the sum, and
    /// centred.
    #[test]
    fn a_glide_stays_a_saw() {
        let fs = 48_000.0;
        let mut osc = BlitOsc::new(fs);
        let mut out = Vec::with_capacity(96_000);
        for i in 0..96_000 {
            let hz = 110.0 * (2.0f64).powf(f64::from(i % 48_000) / 48_000.0);
            let (saw, _) = osc.tick(hz);
            assert!(saw.is_finite());
            out.push(saw as f32);
        }
        let worst = out.iter().fold(0.0f32, |w, s| w.max(s.abs()));
        // Gibbs alone is 1.18; the lifted top harmonics add a little.
        assert!(worst < 1.35, "the glide ran away to {worst}");
        // A glide's sum is not exactly the integral, and leaves a little
        // offset for the coupling to take away: far below any band.
        assert!(dc_db(&out) < -40.0, "the glide left an offset: {:.1} dB", dc_db(&out));
    }
}
