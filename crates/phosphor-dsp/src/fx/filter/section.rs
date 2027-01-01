//! The filter itself, at the oversampled rate: a state-variable section
//! whose resonance can run into self-oscillation and stay in tune, two of
//! them for the 24 dB types, and the house ladder.
//!
//! # A resonance that oscillates without running away
//!
//! The section is the crate's topology-preserving SVF (Simper's trapezoidal
//! form, as `crate::filter::Svf` runs it), with one change: its damping is
//! split into the flat part a type starts from, `k₀`, and a resonance `r`
//! taken back off it through a saturator on the band-pass,
//! `k = k₀ − r·sat(bp)/bp`. For a small signal the ratio is one and the
//! section is exactly the linear SVF at `k₀ − r`; past the knee of the
//! resonance travel `k₀ − r` goes negative, the loop grows, and the growing
//! band-pass bends the saturator over until the effective damping averages
//! zero — a sine at the corner whose level is the saturator's rail rather
//! than infinity.
//!
//! The ratio is the secant of the house Padé tanh, `(27 + u²)/(27 + 9u²)`
//! — no division by the signal at all — taken at an estimate of this
//! sample's band-pass, which keeps the solve zero-delay (Voipio's "cheap
//! non-linear zero-delay filter"). The estimate is refined once: solved
//! first at the ratio the state implies, then again at the ratio that
//! solution's band-pass implies. Taken from the state alone the ratio lags
//! a sample, and the ring drifted sharp with pitch (+5.5 cents at 3.5 kHz);
//! refined, it is a cent or two. Because the integrators are trapezoidal,
//! the bilinear prewarp puts the pole of the undamped loop exactly on the
//! corner: the oscillation is the cutoff's pitch (`tests::pitch`).

use crate::ladder::{input_lift, Ladder};
use crate::wavetable::curves::resonance_q;
use crate::wavetable::filter::{Kind, BUTTERWORTH_4};

/// The level the resonance saturates against: the band-pass at which the
/// resonance has given up a third of itself. Roughly full scale, so a
/// self-oscillating filter rings a little under it and a signal below it
/// passes as the linear filter would.
const RAIL: f64 = 1.0;

/// Where on the resonance travel the Q reaches the top of the wavetable
/// voice's own law (30), and past which the damping goes on down through
/// zero into self-oscillation.
const KNEE: f64 = 0.9;

/// The damping at the top of the travel: negative, so the loop grows from
/// any signal until the saturator holds it. Tuned so the ring starts at
/// about 93 % of the travel and settles a few decibels under full scale.
const K_TOP: f64 = -0.1;

/// The ladder's loop gain at the top of the travel: past the four at which
/// four poles are marginal, as the Moog-style ladders in the house run to,
/// so the ring holds at twice the rate rather than barely sustaining.
const LADDER_TOP: f64 = 4.6;

/// The least damping a band-pass is normalised by: a constant 0 dB peak up
/// to a Q of 4, rising past it at half the rate a low-pass's corner does,
/// so a resonant band-pass sings — its ring 12 dB under a low-pass's —
/// rather than thinning to nothing as it narrows (at a floor of 0.1 it rang
/// 20 dB down, a whistle under the mix).
const BAND_FLOOR: f64 = 0.25;

/// Below this a state is exact zero: a section ringing down on silence
/// never reaches subnormal arithmetic.
const FLUSH: f64 = 1.0e-18;

/// The damping (1/Q) the resonance travel `res` (0 to 1) asks of a section
/// whose own Q with no resonance is `flat_q`.
#[must_use]
pub(super) fn damping(res: f64, flat_q: f64) -> f64 {
    let res = res.clamp(0.0, 1.0);
    if res <= KNEE {
        return 1.0 / resonance_q((res / KNEE) as f32, flat_q);
    }
    let knee = 1.0 / resonance_q(1.0, flat_q);
    knee + (K_TOP - knee) * (res - KNEE) / (1.0 - KNEE)
}

/// The ladder's loop gain for the resonance travel `res`: the Junos' own
/// four times it up to the knee, then on to [`LADDER_TOP`].
#[must_use]
pub(super) fn ladder_loop(res: f64) -> f64 {
    let res = res.clamp(0.0, 1.0);
    if res <= KNEE { 4.0 * res } else { 4.0 * KNEE + (LADDER_TOP - 4.0 * KNEE) * (res - KNEE) / (1.0 - KNEE) }
}

/// The saturator's ratio `sat(v)/v` for the band-pass `v`: the Padé tanh
/// over its argument inside ±3 rails, and the rail over the signal past
/// them.
#[inline]
fn secant(v: f64) -> f64 {
    let u = v / RAIL;
    let u2 = u * u;
    if u2 >= 9.0 { 1.0 / u.abs() } else { (27.0 + u2) / (27.0 + 9.0 * u2) }
}

/// One state-variable section's memory.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ResonantSvf {
    s1: f64,
    s2: f64,
}

impl ResonantSvf {
    fn is_silent(&self) -> bool {
        self.s1 == 0.0 && self.s2 == 0.0
    }

    /// The linear section's band-pass and high-pass at damping `k`, from
    /// the state the sample starts with.
    #[inline]
    fn solve(&self, x: f64, g: f64, k: f64) -> (f64, f64) {
        let hp = (x - (k + g) * self.s1 - self.s2) / (1.0 + g * (k + g));
        (g * hp + self.s1, hp)
    }

    /// One sample: `g` the prewarped corner, `flat` the type's own damping
    /// and `k` the damping the resonance asks for. Answers `(low, band,
    /// high)`.
    #[inline]
    fn tick(&mut self, x: f64, g: f64, flat: f64, k: f64) -> (f64, f64, f64) {
        let resonance = flat - k;
        let (guess, _) = self.solve(x, g, resonance.mul_add(-secant(self.s1), flat));
        let (bp, hp) = self.solve(x, g, resonance.mul_add(-secant(guess), flat));
        self.s1 = 2.0 * bp - self.s1;
        let v2 = g * bp;
        let lp = v2 + self.s2;
        self.s2 = lp + v2;
        if self.s1.abs() < FLUSH {
            self.s1 = 0.0;
        }
        if self.s2.abs() < FLUSH {
            self.s2 = 0.0;
        }
        (lp, bp, hp)
    }
}

/// What one sample of one channel runs on, worked once a session sample
/// and held for both of its oversampled points.
#[derive(Debug, Clone, Copy)]
pub(super) struct Coeffs {
    pub(super) kind: Kind,
    /// The SVF's prewarped corner, or the ladder's integrator gain.
    pub(super) g: f64,
    /// The first section's flat damping and the damping it runs at; for
    /// the ladder, its loop gain and its input's lift.
    pub(super) flat: f64,
    pub(super) k: f64,
}

impl Coeffs {
    /// The second section's two dampings: the Butterworth partner of a
    /// 24 dB low- or high-pass, fixed and so linear; the first section's
    /// own for a 24 dB band-pass, whose two halves are alike.
    fn second(&self) -> (f64, f64) {
        match self.kind {
            Kind::Bp24 => (self.flat, self.k),
            _ => (1.0 / BUTTERWORTH_4.0, 1.0 / BUTTERWORTH_4.0),
        }
    }
}

/// How a type's section outputs mix, `k` the damping it runs at.
#[must_use]
pub(super) fn type_mix(kind: Kind, k: f64) -> (f64, f64, f64) {
    kind.mix(k.max(BAND_FLOOR))
}

/// The ladder's loop gain and its input's lift, where its coefficients
/// carry them.
#[must_use]
pub(super) fn ladder_terms(res: f64) -> (f64, f64) {
    (ladder_loop(res), input_lift(res))
}

/// One channel's filter: both sections and the ladder, the type choosing
/// which run.
#[derive(Debug, Clone)]
pub(super) struct Core {
    first: ResonantSvf,
    second: ResonantSvf,
    ladder: Ladder,
}

impl Core {
    pub(super) fn new() -> Self {
        Self { first: ResonantSvf::default(), second: ResonantSvf::default(), ladder: Ladder::new() }
    }

    pub(super) fn clear(&mut self) {
        *self = Self::new();
    }

    /// Whether every memory is empty: silence in is silence out, whatever
    /// the type and however far up the resonance is, since even a ring
    /// past the knee needs something to grow from.
    pub(super) fn is_silent(&self) -> bool {
        self.first.is_silent() && self.second.is_silent() && self.ladder.is_silent()
    }

    /// One sample at the oversampled rate.
    #[inline]
    pub(super) fn tick(&mut self, x: f64, c: &Coeffs) -> f64 {
        if c.kind == Kind::Ladder {
            return self.ladder.process_loop(x, c.g, c.flat, c.k);
        }
        let (low, band, high) = type_mix(c.kind, c.k);
        let (l, b, h) = self.first.tick(x, c.g, c.flat, c.k);
        let y = low * l + band * b + high * h;
        if !c.kind.is_four_pole() {
            return y;
        }
        let (flat, k) = c.second();
        let (l, b, h) = self.second.tick(y, c.g, flat, k);
        low * l + band * b + high * h
    }
}

/// The response of `kind` with its corner at `corner` and the resonance
/// travel `res`, at `hz`, in decibels, run at `rate`: what the panel draws,
/// from the closed forms every instrument's picture uses. Small-signal: the
/// saturators are unity for a signal small enough to draw a response from.
#[must_use]
pub fn response_db(kind: Kind, corner: f64, res: f64, hz: f64, rate: f64) -> f64 {
    if kind == Kind::Ladder {
        let (lift, corner) = (input_lift(res), crate::ladder::ringing_at(corner, res, rate));
        return crate::synth::ladder_db(hz, corner.min(0.45 * rate), ladder_loop(res), rate) + 20.0 * lift.log10();
    }
    let g = (std::f64::consts::PI * corner.min(0.45 * rate) / rate).tan();
    let k = damping(res, kind.flat_q());
    let mix = type_mix(kind, k);
    let first = crate::synth::svf_db(hz, g, k, mix, rate);
    if !kind.is_four_pole() {
        return first;
    }
    let second = if kind == Kind::Bp24 { k } else { 1.0 / BUTTERWORTH_4.0 };
    first + crate::synth::svf_db(hz, g, second, mix, rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The travel runs from the flat Q through the voice's 30 at the knee
    /// and on through zero damping, which it crosses at about 93 %; the
    /// ladder's loop passes its marginal four at about the same place.
    #[test]
    fn the_resonance_travel_crosses_into_oscillation_past_the_knee() {
        let flat = std::f64::consts::FRAC_1_SQRT_2;
        assert!((damping(0.0, flat) - std::f64::consts::SQRT_2).abs() < 1.0e-12);
        assert!((damping(KNEE, flat) - 1.0 / 30.0).abs() < 1.0e-9);
        assert!((damping(1.0, flat) - K_TOP).abs() < 1.0e-12);
        let crossing = |f: &dyn Fn(f64) -> bool| (0..=1000).map(|i| f64::from(i) / 1000.0).find(|&r| f(r)).unwrap();
        let svf = crossing(&|r| damping(r, flat) <= 0.0);
        let ladder = crossing(&|r| ladder_loop(r) >= 4.0);
        assert!((0.92..0.94).contains(&svf), "{svf}");
        assert!((0.93..0.95).contains(&ladder), "{ladder}");
    }

    /// For a small signal the ratio is one: the section is the plain SVF.
    #[test]
    fn a_small_signal_sees_the_linear_filter() {
        use crate::filter::{Svf, SvfCoeffs};
        let (g, k) = (0.2, 0.5);
        let mut ours = ResonantSvf::default();
        let mut plain = Svf::new();
        for i in 0..2_000 {
            let x = 1.0e-6 * (f64::from(i) * 0.3).sin();
            let (a, b) = (ours.tick(x, g, std::f64::consts::SQRT_2, k), plain.tick_with(x, SvfCoeffs::from_g(g, k)));
            assert!((a.0 - b.0).abs() < 1.0e-15 && (a.2 - b.2).abs() < 1.0e-15, "sample {i}");
        }
    }
}
