//! What every pitch search reads: the voice low-passed, at the full rate
//! and decimated to a coarse one, each in a ring with the newest sample
//! last. Sized once, so pushing a sample is fixed work with no allocation.

use std::f64::consts::PI;

use crate::filter::{Svf, SvfCoeffs};

/// The anti-alias corner before decimating, as a fraction of the coarse
/// rate: well above the highest pitch, under the coarse Nyquist.
const ANTI_ALIAS: f64 = 0.36;

/// The filters' memory is let go under this in silence: some 400 dB down.
const SETTLED: f64 = 1.0e-20;

#[derive(Debug, Clone)]
pub(super) struct Front {
    pub decimate: usize,
    pub full_rate: f64,
    lowpass: [Svf; 2],
    lowpass_c: [SvfCoeffs; 2],
    full: Vec<f32>,
    full_write: usize,
    coarse: Vec<f32>,
    coarse_write: usize,
    /// Samples until the next decimated sample.
    until_coarse: usize,
    /// Full-rate samples pushed, up to the full ring's length.
    filled: usize,
    /// Full-rate samples since the last one that was not exactly zero, up
    /// to the ring's length: whether the rings hold nothing but silence.
    quiet: usize,
}

impl Front {
    /// The rate a voice at `sample_rate` is read at, the decimation that
    /// takes it to about `coarse_rate`, and the coarse rate that gives:
    /// what a search sizes its rings from before building a front.
    pub fn rates(sample_rate: f64, coarse_rate: f64) -> (f64, usize, f64) {
        let fs = sample_rate.max(8_000.0);
        let decimate = ((fs / coarse_rate).round() as usize).max(1);
        (fs, decimate, fs / decimate as f64)
    }

    /// At full rate `fs`, decimated by `decimate`, with rings of `full_len`
    /// and `coarse_len` samples. Allocates: built off the audio thread.
    pub fn new(fs: f64, decimate: usize, full_len: usize, coarse_len: usize) -> Self {
        let coarse_rate = fs / decimate as f64;
        let corner = (ANTI_ALIAS * coarse_rate).min(0.45 * fs);
        let g = (PI * corner / fs).tan();
        // A fourth-order Butterworth: Q 0.541 and 1.307.
        let lowpass_c = [SvfCoeffs::from_g(g, 1.0 / 0.541_196), SvfCoeffs::from_g(g, 1.0 / 1.306_563)];
        Self {
            decimate,
            full_rate: fs,
            lowpass: [Svf::new(); 2],
            lowpass_c,
            full: vec![0.0; full_len],
            full_write: 0,
            coarse: vec![0.0; coarse_len],
            coarse_write: 0,
            until_coarse: 0,
            filled: 0,
            quiet: full_len,
        }
    }

    pub fn reset(&mut self) {
        self.lowpass = [Svf::new(); 2];
        self.full.fill(0.0);
        self.coarse.fill(0.0);
        (self.full_write, self.coarse_write, self.until_coarse, self.filled) = (0, 0, 0, 0);
        self.quiet = self.full.len();
    }

    /// One sample of the voice. Real-time: fixed work.
    #[inline]
    pub fn push(&mut self, x: f64) {
        let mut y = x;
        for (state, c) in self.lowpass.iter_mut().zip(self.lowpass_c) {
            y = state.tick_with(y, c).0;
        }
        self.full[self.full_write] = y as f32;
        self.full_write = (self.full_write + 1) % self.full.len();
        if self.until_coarse == 0 {
            self.coarse[self.coarse_write] = y as f32;
            self.coarse_write = (self.coarse_write + 1) % self.coarse.len();
            self.until_coarse = self.decimate;
        }
        self.until_coarse -= 1;
        self.filled = (self.filled + 1).min(self.full.len());
        self.quiet = if y as f32 == 0.0 { (self.quiet + 1).min(self.full.len()) } else { 0 };
    }

    /// `frames` of silence pushed into a front that holds nothing but
    /// silence: only where the decimation and the rings stand moves.
    pub fn rest(&mut self, frames: usize) {
        self.full_write = (self.full_write + frames) % self.full.len();
        // The coarse samples that `frames` pushes would have taken.
        let taken = if frames > self.until_coarse { 1 + (frames - 1 - self.until_coarse) / self.decimate } else { 0 };
        self.coarse_write = (self.coarse_write + taken) % self.coarse.len();
        self.until_coarse = (self.until_coarse + taken * self.decimate) - frames;
        self.filled = (self.filled + frames).min(self.full.len());
    }

    /// Let a dying tail go once it is far below anything a search could
    /// hear: see `Svf::settle`. For silence in.
    pub fn settle(&mut self) {
        self.lowpass.iter_mut().for_each(|s| s.settle(SETTLED));
    }

    /// Whether everything it holds is silence and its filters are still.
    pub fn is_silent(&self) -> bool {
        self.quiet >= self.full.len() && self.lowpass.iter().all(Svf::is_still)
    }

    /// Whether the full ring has been filled once.
    pub fn is_full(&self) -> bool {
        self.filled == self.full.len()
    }

    /// The coarse sample `back` samples before the newest.
    #[inline]
    pub fn coarse_at(&self, back: usize) -> f64 {
        let len = self.coarse.len();
        f64::from(self.coarse[(self.coarse_write + len - 1 - back) % len])
    }

    /// The full-rate sample `back` samples before the newest.
    #[inline]
    pub fn full_at(&self, back: usize) -> f64 {
        let len = self.full.len();
        f64::from(self.full[(self.full_write + len - 1 - back) % len])
    }

    /// The difference function at the full rate, `Σ (xⱼ − xⱼ₊τ)²` over
    /// `window` samples from back index `start`, at lags `from..=to`, its
    /// floor, and a parabola through the floor and its two neighbours:
    /// the period to a fraction of a sample.
    pub fn refine(&self, lags: (usize, usize), window: usize, start: usize) -> f64 {
        floor_between(lags, |tau| {
            let mut sum = 0.0;
            for j in 0..window {
                let e = self.full_at(start - j) - self.full_at(start - j - tau);
                sum += e * e;
            }
            sum
        })
    }
}

/// The lag in `from..=to` where the difference function `d` is least, and
/// a parabola through it and its two neighbours: the period to a fraction
/// of a sample. Shared by the live refinement and the offline analysis,
/// which read their windows differently but find the floor the same way.
pub(super) fn floor_between((from, to): (usize, usize), d: impl Fn(usize) -> f64) -> f64 {
    let (mut best, mut best_d) = (from, f64::MAX);
    for tau in from..=to {
        let v = d(tau);
        if v < best_d {
            (best, best_d) = (tau, v);
        }
    }
    if best <= from || best >= to {
        return best as f64;
    }
    let (a, b, c) = (d(best - 1), best_d, d(best + 1));
    let denominator = a - 2.0 * b + c;
    if denominator.abs() < 1.0e-12 {
        return best as f64;
    }
    best as f64 + 0.5 * (a - c) / denominator
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Resting over silence leaves a front exactly where pushing the same
    /// silence would, whatever the decimation's phase.
    #[test]
    fn resting_moves_the_rings_as_silence_would() {
        for frames in [1usize, 2, 3, 4, 5, 7, 64, 113] {
            for lead in 0..4 {
                let mut pushed = Front::new(48_000.0, 4, 50, 17);
                for _ in 0..lead {
                    pushed.push(0.0);
                }
                let mut rested = pushed.clone();
                for _ in 0..frames {
                    pushed.push(0.0);
                }
                rested.rest(frames);
                assert_eq!(
                    (rested.full_write, rested.coarse_write, rested.until_coarse, rested.filled),
                    (pushed.full_write, pushed.coarse_write, pushed.until_coarse, pushed.filled),
                    "{frames} frames after {lead}"
                );
            }
        }
    }
}
