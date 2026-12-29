//! One band's filter: a sixth-order Butterworth band-pass, as three
//! state-variable sections.
//!
//! The low-pass prototype's three poles are mapped low-pass to band-pass
//! (`s → (s² + 1)/(b·s)`, `b` the relative bandwidth), each giving one
//! section of the band-pass; the edges are prewarped (`tan(π·f/fs)`), and
//! the sections run in the topology-preserving form, which is the bilinear
//! transform of exactly this analog filter — so a band is where it was
//! designed to be all the way to Nyquist, and its response can be read off
//! the analog prototype at the prewarped frequency, sample for sample what
//! the running filter does.
//!
//! The edges are the layout's, widened by a factor: matched bands at their
//! −3 dB edges dip 3 dB at every crossover (each band is down 3 dB twice),
//! and widened by 1.2 the bank sums to within 0.67 dB with crosstalk 31.5
//! dB down two bands away (measured, see the tests).
//!
//! Designed in `f64`, off the per-sample path: once per control step, and
//! only while a control that moves the bands is moving.

use std::f64::consts::PI;

use crate::filter::SvfCoeffs;

/// Sections a band runs: a sixth-order band-pass.
pub(super) const SECTIONS: usize = 3;

/// The highest an edge is placed, as a fraction of the rate.
const TOP_EDGE: f64 = 0.45;

/// One band's sections and the gain that puts its centre at 0 dB.
#[derive(Debug, Clone, Copy)]
pub(super) struct BandDesign {
    /// Each section's prewarped corner `g` and damping `k`.
    pub(super) corner: [(f64, f64); SECTIONS],
    pub(super) gain: f64,
}

impl BandDesign {
    /// The sections' coefficients, in the form the bank runs them.
    pub(super) fn coefficients(&self) -> [SvfCoeffs; SECTIONS] {
        self.corner.map(|(g, k)| SvfCoeffs::from_g(g, k))
    }
}

/// A complex number, for the pole arithmetic and the responses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Complex {
    pub(super) re: f64,
    pub(super) im: f64,
}

impl Complex {
    pub(super) const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    fn add(self, o: Self) -> Self {
        Self::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: Self) -> Self {
        Self::new(self.re - o.re, self.im - o.im)
    }
    pub(super) fn mul(self, o: Self) -> Self {
        Self::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn div(self, o: Self) -> Self {
        let d = o.re * o.re + o.im * o.im;
        Self::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
    fn scale(self, s: f64) -> Self {
        Self::new(self.re * s, self.im * s)
    }
    pub(super) fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    pub(super) fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }
    fn sqrt(self) -> Self {
        let r = self.abs().sqrt();
        let t = 0.5 * self.arg();
        Self::new(r * t.cos(), r * t.sin())
    }
}

/// Of the two roots of `s² − c·s + 1`, the one above the real axis.
fn upper_root(c: Complex) -> Complex {
    let disc = c.mul(c).sub(Complex::new(4.0, 0.0)).sqrt();
    let (a, b) = (c.add(disc).scale(0.5), c.sub(disc).scale(0.5));
    if a.im >= b.im { a } else { b }
}

/// The section a pole pair `s, s*` makes: its natural frequency and its
/// damping.
fn section_of(pole: Complex) -> (f64, f64) {
    let omega = pole.abs();
    (omega, -2.0 * pole.re / omega)
}

/// The band-pass from `low` to `high` hertz, its bandwidth widened by
/// `widen`, at `fs`.
#[must_use]
pub(super) fn band(low: f64, high: f64, widen: f64, fs: f64) -> BandDesign {
    let warp = |hz: f64| (PI * hz / fs).tan();
    let high = high.min(TOP_EDGE * fs);
    let low = low.clamp(1.0, high * 0.99);
    let (wl, wh) = (warp(low), warp(high));
    let centre = (wl * wh).sqrt();
    let b = (wh - wl) / centre * widen;

    // The third-order Butterworth prototype's poles: one real, at −1, and
    // a pair at 120° and 240°. The real one maps to `s² + b·s + 1` whatever
    // the bandwidth; each of the pair maps to one root above the axis.
    let pair = Complex::new((2.0 * PI / 3.0).cos(), (2.0 * PI / 3.0).sin());
    let sections = [
        (1.0, b),
        section_of(upper_root(pair.scale(b))),
        section_of(upper_root(Complex::new(pair.re, -pair.im).scale(b))),
    ];
    let mut design = BandDesign { corner: sections.map(|(omega, k)| (centre * omega, k)), gain: 1.0 };
    design.gain = 1.0 / response_at(&design, centre).abs();
    design
}

/// The band's response at prewarped frequency `w`.
fn response_at(design: &BandDesign, w: f64) -> Complex {
    let s = Complex::new(0.0, w);
    design.corner.iter().fold(Complex::new(design.gain, 0.0), |acc, &(g, k)| {
        // The section's normalised band-pass: k·(s/g) / ((s/g)² + k·(s/g) + 1).
        let x = s.scale(1.0 / g);
        let num = x.scale(k);
        acc.mul(num.div(x.mul(x).add(num).add(Complex::new(1.0, 0.0))))
    })
}

/// The band's response at `hz`, as the running filter has it.
#[cfg(test)]
#[must_use]
pub(super) fn response(design: &BandDesign, hz: f64, fs: f64) -> Complex {
    response_at(design, (PI * hz / fs).tan())
}

#[cfg(test)]
mod tests {
    use super::super::layout::Layout;
    use super::*;

    fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    /// **The bank sums flat.** Twenty ERB bands, analysis times synthesis
    /// as the vocoder runs them, edges widened by 1.2: the power sum moves
    /// under 0.8 dB from the first centre to the last; summed with the
    /// alternating polarity a coherent carrier sees it moves under 4 dB;
    /// and the same bands in one polarity dip further between neighbours —
    /// which proves the measurement sees the polarity at all. (A sixth-order
    /// band is 270° from its neighbour where they cross, so one polarity
    /// dips some 6 dB there rather than the deep notch fourth-order bands
    /// make in antiphase.)
    #[test]
    fn the_bank_sums_flat() {
        let fs = 48_000.0;
        let layout = Layout::new(20, 100.0, 8_000.0);
        let bands: Vec<BandDesign> =
            (0..20).map(|b| band(layout.low_edge[b], layout.high_edge[b], 1.2, fs)).collect();
        let (mut power, mut alternating, mut same) = ((f64::MAX, 0.0f64), (f64::MAX, 0.0f64), (f64::MAX, 0.0f64));
        let steps = 4000;
        for step in 0..=steps {
            let hz = layout.centre[0] * (layout.centre[19] / layout.centre[0]).powf(f64::from(step) / f64::from(steps));
            let (mut p, mut alt, mut one) = (0.0, Complex::new(0.0, 0.0), Complex::new(0.0, 0.0));
            for (b, design) in bands.iter().enumerate() {
                let h = response(design, hz, fs);
                // Analysis level times synthesis response: |H|·H.
                let both = h.scale(h.abs());
                p += both.abs() * both.abs();
                alt = alt.add(if b % 2 == 0 { both } else { both.scale(-1.0) });
                one = one.add(both);
            }
            let (p, alt, one) = (10.0 * p.log10(), db(alt.abs()), db(one.abs()));
            power = (power.0.min(p), power.1.max(p));
            alternating = (alternating.0.min(alt), alternating.1.max(alt));
            same = (same.0.min(one), same.1.max(one));
        }
        let ripple = |r: (f64, f64)| r.1 - r.0;
        assert!(ripple(power) < 0.8, "power ripple {:.2} dB", ripple(power));
        assert!(ripple(alternating) < 4.0, "alternating ripple {:.2} dB", ripple(alternating));
        assert!(
            ripple(same) > ripple(alternating) + 1.0,
            "one polarity ({:.2} dB) is no worse than alternating ({:.2} dB)",
            ripple(same),
            ripple(alternating)
        );

        // Two bands away, a band hears its neighbour's neighbour 30 dB down.
        let crosstalk = db(response(&bands[10], layout.centre[12], fs).abs());
        assert!(crosstalk < -30.0, "crosstalk {crosstalk:.1} dB");
    }

    /// A band is unity at its centre and the sections are stable, at every
    /// rate and band count, out to the widest bandwidth there is.
    #[test]
    fn every_band_is_unity_at_its_centre() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for n in [4usize, 20, 40] {
                let layout = Layout::new(n, 50.0, 12_000.0);
                for b in 0..n {
                    for widen in [0.5, 1.2, 2.4] {
                        let d = band(layout.low_edge[b], layout.high_edge[b], widen, fs);
                        let centre = (layout.low_edge[b] * layout.high_edge[b]).sqrt();
                        let at = response(&d, centre, fs).abs();
                        assert!(d.corner.iter().all(|&(g, k)| g > 0.0 && k > 0.0), "an unstable section");
                        // The geometric centre in hertz is near, not at, the
                        // prewarped one: within a few hundredths of a dB.
                        assert!((db(at)).abs() < 0.5, "band {b}/{n} at {fs}: {:.3} dB at its centre", db(at));
                    }
                }
            }
        }
    }
}
