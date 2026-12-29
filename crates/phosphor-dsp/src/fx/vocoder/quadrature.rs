//! Two all-pass chains whose outputs stay 90° apart over the whole audio
//! band: a signal and its quadrature, so an envelope can be read as the
//! length of the pair rather than by rectifying and smoothing.
//!
//! A band's envelope taken by a rectifier and a one-pole ripples at twice
//! the band's frequency, and a fast follower passes that ripple on as a
//! buzz on every vowel (measured: 3rd harmonic −23 dB at 0.5/5 ms); slowed
//! enough to stop the buzz it mumbles. Run the bank on both outputs of this
//! pair and the envelope `√(I² + Q²)` has no ripple to smooth, so the
//! followers can be as fast as articulation wants (−72 dB at 0.5/5 ms).
//!
//! # The design
//!
//! The pair is the polyphase half-band filter shifted up a quarter of the
//! rate. A half-band low-pass is `½·[A₀(z²) + z⁻¹·A₁(z²)]`, two chains of
//! all-passes `(c + z⁻²)/(1 + c·z⁻²)`; shifting it by `fs/4` (`z → j·z`)
//! turns it into a filter that passes positive frequencies and stops
//! negative ones — `A₀(−z²)` is the signal, `z⁻¹·A₁(−z²)` its quadrature,
//! each section `(c − z⁻²)/(1 − c·z⁻²)`. Niemitalo's well-known pair is
//! this structure with eight coefficients found by search.
//!
//! The coefficients here are designed at the session's rate by the
//! elliptic method Laurent de Soras' HIIR library uses (after Valenzuela
//! and Constantinides): from a transition band and a stop-band depth. The
//! half-band's transition `t` (a fraction of the rate around `fs/4`) puts
//! the pair's accurate range at `t·fs/2 … fs/2 − t·fs/2`, so the pair is
//! asked to be accurate from [`ACCURATE_FROM_HZ`], whatever the rate: at
//! 96 kHz too, where Niemitalo's fixed pair is only good above 60 Hz. The
//! depth `A` is how far the negative frequency is kept out, which is the
//! envelope's ripple: `±10^(−A/20)` of the level.

use std::f64::consts::PI;

/// The lowest frequency the pair holds its 90° at: well under the lowest
/// band centre (50 Hz) at every rate.
pub(super) const ACCURATE_FROM_HZ: f64 = 20.0;

/// How far the negative frequency is kept out, dB: the envelope ripple is
/// 0.017 dB.
const DEPTH_DB: f64 = 60.0;

/// The most coefficients a design takes: 12 at 96 kHz for these targets.
const MOST: usize = 16;

/// The elliptic half-band's two parameters for transition band `t`.
fn transition_parameters(t: f64) -> (f64, f64) {
    let k = ((1.0 - 2.0 * t) * PI / 4.0).tan().powi(2);
    let root = (1.0 - k * k).powf(0.25);
    let e = 0.5 * (1.0 - root) / (1.0 + root);
    let e4 = e.powi(4);
    let q = e * (1.0 + e4 * (2.0 + e4 * (15.0 + 150.0 * e4)));
    (k, q)
}

/// The odd filter order that keeps the stop band `depth` dB down.
fn order_for(depth: f64, q: f64) -> usize {
    let p = 10f64.powf(-depth / 10.0);
    let a = p / (1.0 - p);
    let mut order = ((a * a / 16.0).ln() / q.ln()).ceil() as usize;
    if order.is_multiple_of(2) {
        order += 1;
    }
    order.max(3)
}

/// The theta-function sums the coefficients are built from.
fn numerator(q: f64, order: usize, c: usize) -> f64 {
    let (mut acc, mut sign, mut i) = (0.0, 1.0, 0usize);
    loop {
        let term = q.powf((i * (i + 1)) as f64) * ((2 * i + 1) as f64 * c as f64 * PI / order as f64).sin() * sign;
        acc += term;
        if term.abs() <= 1e-100 || i > 64 {
            return acc;
        }
        sign = -sign;
        i += 1;
    }
}

fn denominator(q: f64, order: usize, c: usize) -> f64 {
    let (mut acc, mut sign, mut i) = (0.0, -1.0, 1usize);
    loop {
        let term = q.powf((i * i) as f64) * ((2 * i) as f64 * c as f64 * PI / order as f64).cos() * sign;
        acc += term;
        if term.abs() <= 1e-100 || i > 64 {
            return acc;
        }
        sign = -sign;
        i += 1;
    }
}

/// The half-band's all-pass coefficients for transition `t` and stop band
/// `depth`, in ascending order — even places the signal's chain, odd the
/// quadrature's — and how many there are, at most [`MOST`].
fn design(t: f64, depth: f64) -> ([f64; MOST], usize) {
    let (k, q) = transition_parameters(t);
    let order = order_for(depth, q);
    let count = ((order - 1) / 2).min(MOST);
    let mut out = [0.0; MOST];
    for (index, coefficient) in out.iter_mut().enumerate().take(count) {
        let c = index + 1;
        let ww = numerator(q, order, c) * q.powf(0.25) / (denominator(q, order, c) + 0.5);
        let wwsq = ww * ww;
        let x = ((1.0 - wwsq * k) * (1.0 - wwsq / k)).sqrt() / (1.0 + wwsq);
        *coefficient = (1.0 - x) / (1.0 + x);
    }
    (out, count)
}

/// One section `(c − z⁻²)/(1 − c·z⁻²)`: `y = c·(x + y₂) − x₂`.
#[derive(Debug, Clone, Copy, Default)]
struct Section {
    c: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Section {
    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.c * (x + self.y2) - self.x2;
        (self.x2, self.x1) = (self.x1, x);
        (self.y2, self.y1) = (self.y1, y);
        y
    }
}

/// The pair, designed for one rate.
#[derive(Debug, Clone)]
pub(super) struct Quadrature {
    signal: [Section; MOST / 2],
    quadrature: [Section; MOST / 2],
    lengths: (usize, usize),
    /// The quadrature chain's one-sample delay.
    delayed: f64,
}

impl Quadrature {
    pub(super) fn new(sample_rate: f64) -> Self {
        let mut pair =
            Self { signal: [Section::default(); MOST / 2], quadrature: [Section::default(); MOST / 2], lengths: (0, 0), delayed: 0.0 };
        pair.set_sample_rate(sample_rate);
        pair
    }

    /// Design for `sample_rate`: a few dozen transcendental functions, off
    /// the per-sample path — called when the effect is built for its rate.
    pub(super) fn set_sample_rate(&mut self, sample_rate: f64) {
        let t = (2.0 * ACCURATE_FROM_HZ / sample_rate.max(1.0)).clamp(1.0e-5, 0.2);
        let (coefficients, count) = design(t, DEPTH_DB);
        let (mut s, mut q) = (0, 0);
        for (i, &c) in coefficients.iter().take(count).enumerate() {
            if i % 2 == 0 {
                self.signal[s] = Section { c, ..Section::default() };
                s += 1;
            } else {
                self.quadrature[q] = Section { c, ..Section::default() };
                q += 1;
            }
        }
        self.lengths = (s, q);
        self.reset();
    }

    pub(super) fn reset(&mut self) {
        for section in self.signal.iter_mut().chain(self.quadrature.iter_mut()) {
            *section = Section { c: section.c, ..Section::default() };
        }
        self.delayed = 0.0;
    }

    /// One sample in, the pair out: `(signal, quadrature)`.
    #[inline]
    pub(super) fn tick(&mut self, x: f64) -> (f64, f64) {
        let mut i = x;
        for section in &mut self.signal[..self.lengths.0] {
            i = section.tick(i);
        }
        let mut q = x;
        for section in &mut self.quadrature[..self.lengths.1] {
            q = section.tick(q);
        }
        let out = (i, self.delayed);
        self.delayed = q;
        out
    }

    /// Zero memories decayed below `floor`, once a control step.
    pub(super) fn flush_below(&mut self, floor: f64) {
        for section in self.signal.iter_mut().chain(self.quadrature.iter_mut()) {
            for m in [&mut section.x1, &mut section.x2, &mut section.y1, &mut section.y2] {
                if m.abs() < floor {
                    *m = 0.0;
                }
            }
        }
        if self.delayed.abs() < floor {
            self.delayed = 0.0;
        }
    }

    /// How many sections the design took.
    #[cfg(test)]
    pub(super) fn sections(&self) -> usize {
        self.lengths.0 + self.lengths.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phase difference between the pair's outputs on a steady sine,
    /// in degrees, measured from the running pair.
    fn phase_difference(fs: f64, hz: f64) -> f64 {
        let mut pair = Quadrature::new(fs);
        let frames = (fs * 4.0) as usize;
        let (mut si, mut ci, mut sq, mut cq) = (0.0, 0.0, 0.0, 0.0);
        for n in 0..frames {
            let w = std::f64::consts::TAU * hz * n as f64 / fs;
            let (i, q) = pair.tick(w.sin());
            if n > frames / 2 {
                si += i * w.sin();
                ci += i * w.cos();
                sq += q * w.sin();
                cq += q * w.cos();
            }
        }
        let mut d = (cq.atan2(sq) - ci.atan2(si)).to_degrees();
        while d > 180.0 {
            d -= 360.0;
        }
        while d < -180.0 {
            d += 360.0;
        }
        d.abs()
    }

    /// **90° from 30 Hz to 0.45 of the rate**, within 0.75°, at 48 kHz —
    /// and at 44.1 and 96 kHz too, where the design follows the rate.
    #[test]
    fn the_pair_holds_ninety_degrees() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for hz in [30.0, 50.0, 100.0, 1_000.0, 5_000.0, 15_000.0, 0.45 * fs] {
                let error = (phase_difference(fs, hz) - 90.0).abs();
                assert!(error < 0.75, "{hz} Hz at {fs}: {error:.3}° off 90");
            }
        }
        let sections = Quadrature::new(48_000.0).sections();
        assert!((8..=MOST).contains(&sections), "the design took {sections} sections");
    }

    /// **The envelope is flat**: `√(I² + Q²)` of a steady sine at the
    /// lowest band a vocoder has ripples under 0.1 dB, at every rate.
    #[test]
    fn the_envelope_has_no_ripple() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for hz in [50.0, 100.0] {
                let mut pair = Quadrature::new(fs);
                let frames = (fs * 2.0) as usize;
                let (mut low, mut high) = (f64::MAX, 0.0f64);
                for n in 0..frames {
                    let (i, q) = pair.tick((std::f64::consts::TAU * hz * n as f64 / fs).sin());
                    if n > frames / 2 {
                        let e = i.hypot(q);
                        low = low.min(e);
                        high = high.max(e);
                    }
                }
                let ripple = 20.0 * (high / low).log10();
                assert!(ripple < 0.1, "{hz} Hz at {fs}: envelope ripple {ripple:.3} dB");
            }
        }
    }
}
