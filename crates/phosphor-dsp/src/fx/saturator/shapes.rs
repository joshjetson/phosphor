//! The curves, each with its antiderivative, and the first-order
//! antiderivative anti-aliasing that runs them.
//!
//! # Why antiderivatives
//!
//! A curve applied sample by sample makes harmonics without end, and every
//! one past half the rate folds back as a tone in tune with nothing. Twice
//! the rate pushes the fold further out; the antiderivative method (Parker,
//! Zavalishin and Le Bivic, DAFx-16; Bilbao, Esqueda, Parker and Välimäki,
//! IEEE SPL 2017) makes what does fold far quieter: instead of the curve at
//! each sample it takes the curve's average over the straight line between
//! two samples, `(F(u₁) − F(u₀)) / (u₁ − u₀)`, `F` the curve's integral —
//! the output of a continuous-time curve run through a one-sample box
//! filter. The cost is a half-sample delay and a gentle droop at the top of
//! the band, both of which the dry side of `mix` is given too (a linear
//! curve's average is exactly the mean of the two samples).
//!
//! Every curve here is odd or near it, has unit slope at rest so a quiet
//! signal passes at its own level, and has an integral in closed form that
//! costs a square root at most.

/// The circuits a saturator can be, in the order of the panel's selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The algebraic sigmoid `u/√(1+u²)`: the gentlest knee, odd
    /// harmonics falling away fast — tape's soft compression.
    Tape,
    /// The same knee, twice as soft below zero as above: a triode's
    /// asymmetry, so even harmonics come with the odd.
    Tube,
    /// The cubic soft clip, flat past ±1.5: a transistor stage's firmer
    /// knee.
    Transistor,
    /// A hard clip, its negative rail lower than its positive: a fuzz
    /// pedal's square-edged, gated buzz.
    Fuzz,
    /// The sine folder: past its peak the wave folds back on itself,
    /// adding harmonics as it is driven rather than flattening.
    Fold,
}

impl Mode {
    pub const ALL: [Self; 5] = [Self::Tape, Self::Tube, Self::Transistor, Self::Fuzz, Self::Fold];
    pub const LABELS: [&'static str; 5] = ["tape", "tube", "transistor", "fuzz", "fold"];

    /// The curve at `u`.
    #[inline]
    #[must_use]
    pub fn curve(self, u: f64) -> f64 {
        match self {
            Self::Tape => u / (1.0 + u * u).sqrt(),
            Self::Tube if u >= 0.0 => u / (1.0 + u * u).sqrt(),
            Self::Tube => u / (1.0 + TUBE_SOFT * TUBE_SOFT * u * u).sqrt(),
            Self::Transistor if u.abs() >= TRANSISTOR_EDGE => u.signum(),
            Self::Transistor => u - u * u * u / 6.75,
            Self::Fuzz => u.clamp(-FUZZ_LOW, 1.0),
            Self::Fold => u.sin(),
        }
    }

    /// The curve's integral at `u`, continuous everywhere, zero at rest.
    #[inline]
    #[must_use]
    pub fn integral(self, u: f64) -> f64 {
        match self {
            Self::Tape => (1.0 + u * u).sqrt() - 1.0,
            Self::Tube if u >= 0.0 => (1.0 + u * u).sqrt() - 1.0,
            Self::Tube => ((1.0 + TUBE_SOFT * TUBE_SOFT * u * u).sqrt() - 1.0) / (TUBE_SOFT * TUBE_SOFT),
            Self::Transistor if u.abs() >= TRANSISTOR_EDGE => u.abs() - 0.5625,
            Self::Transistor => {
                let u2 = u * u;
                0.5 * u2 - u2 * u2 / 27.0
            }
            Self::Fuzz if u > 1.0 => u - 0.5,
            Self::Fuzz if u < -FUZZ_LOW => -FUZZ_LOW * u - 0.5 * FUZZ_LOW * FUZZ_LOW,
            Self::Fuzz => 0.5 * u * u,
            Self::Fold => 1.0 - u.cos(),
        }
    }
}

/// Where the transistor's cubic meets its rail: the classic `1.5x − 0.5x³`
/// stretched by half again, so it leaves rest at unit slope like the rest.
const TRANSISTOR_EDGE: f64 = 1.5;

/// How much softer the tube's negative half bends: its knee at twice the
/// level, its rail at −2.
const TUBE_SOFT: f64 = 0.5;

/// The fuzz's negative rail.
const FUZZ_LOW: f64 = 0.7;

/// Below this a step between two samples is no step: the average is the
/// curve at their midpoint, which it tends to, rather than a difference of
/// two nearly equal integrals divided by nearly nothing.
const FLAT: f64 = 1.0e-6;

/// One channel's antiderivative anti-aliasing: the last input, which every
/// curve shares — its integral is taken afresh, so the curve now and the
/// one a change of mode is crossing from both average over the same line.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Adaa {
    last: f64,
}

impl Adaa {
    pub(super) fn clear(&mut self) {
        self.last = 0.0;
    }

    /// The curve `mode`'s average between the last input and `u`, without
    /// moving on: a crossfade asks it of two curves.
    #[inline]
    pub(super) fn average(&self, mode: Mode, u: f64) -> f64 {
        let step = u - self.last;
        // Relative to the signal's size: the integrals grow with it, and so
        // does the rounding in their difference — absolute, a drive pushed
        // to ±17 lost three digits where two samples nearly met.
        if step.abs() < FLAT * (1.0 + u.abs()) {
            return mode.curve(0.5 * (u + self.last));
        }
        (mode.integral(u) - mode.integral(self.last)) / step
    }

    /// Move on to `u`.
    #[inline]
    pub(super) fn advance(&mut self, u: f64) {
        self.last = u;
    }

    /// The input it last moved on to.
    pub(super) fn last(&self) -> f64 {
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each integral is the curve's: its slope, taken numerically, is the
    /// curve everywhere from −8 to 8, the joins included; each curve
    /// passes a quiet signal at its own level.
    #[test]
    fn each_integral_is_its_curves() {
        for mode in Mode::ALL {
            for i in -1600..=1600 {
                let u = f64::from(i) / 200.0;
                let h = 1.0e-5;
                let slope = (mode.integral(u + h) - mode.integral(u - h)) / (2.0 * h);
                // A curve's corner (the transistor's and the fuzz's rails)
                // costs a central difference an error of order h there.
                assert!((slope - mode.curve(u)).abs() < 1.0e-4, "{mode:?} at {u}: {slope} against {}", mode.curve(u));
            }
            assert_eq!(mode.integral(0.0), 0.0);
            let small = mode.curve(1.0e-4) / 1.0e-4;
            assert!((small - 1.0).abs() < 1.0e-3, "{mode:?} has slope {small} at rest");
        }
    }

    /// **The average is right when two samples nearly meet**: against the
    /// curve's average worked by Simpson's rule on a thousand points, every
    /// curve within a billionth, for steps from a thousandth down to a
    /// trillionth — either side of the switch to the midpoint — and for
    /// signals from rest up to the top of the drive.
    #[test]
    fn the_average_holds_as_two_samples_meet() {
        let simpson = |mode: Mode, a: f64, b: f64| {
            let n = 1000;
            let h = (b - a) / n as f64;
            let sum: f64 = (0..=n).map(|i| {
                let w = if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
                w * mode.curve(a + h * i as f64)
            }).sum();
            sum * h / 3.0 / (b - a)
        };
        for mode in Mode::ALL {
            for centre in [0.0, 0.3, -0.9, 1.49, 2.7, -17.0, 63.0] {
                let edge = FLAT * (1.0 + f64::abs(centre));
                for step in [1.0e-3, 1.0e-5, 1.1e-6, 0.9e-6, 1.1 * edge, 0.9 * edge, 1.0e-8, 1.0e-12] {
                    let mut a = Adaa::default();
                    a.advance(centre);
                    let got = a.average(mode, centre + step);
                    let want = if step < 1.0e-7 { mode.curve(centre + 0.5 * step) } else { simpson(mode, centre, centre + step) };
                    assert!((got - want).abs() < 1.0e-9, "{mode:?} at {centre} by {step}: {got} against {want}");
                }
            }
        }
    }

    /// A line's average is the mean of its ends: what the dry side of
    /// `mix` is given so the blend lines up.
    #[test]
    fn the_average_of_a_quiet_signal_is_the_mean_of_two_samples() {
        let mut a = Adaa::default();
        a.advance(0.001);
        let y = a.average(Mode::Tape, 0.003);
        assert!((y - 0.002).abs() < 1.0e-8, "{y}");
    }
}
