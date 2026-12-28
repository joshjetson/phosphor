//! The splice engine, shared by tape and the harmonizer: the signal read
//! back at the shifted rate — exact pitch, the formants moving with it, as
//! a tape played faster or slower — in grains joined end to end to keep
//! its length.
//!
//! # The grains
//!
//! A new grain starts every `hop` inner samples and lasts `heads` hops, so
//! that many sound at once, each under a raised cosine `w = sin²(πk/G)`
//! over its length `G`; spaced a hop apart, the cosines sum to `heads / 2`
//! at every instant. Each reads the ring at the shifted rate `r` from its
//! own start. A grain started at inner time `t` starts at
//!
//! ```text
//! s = t − L + c·(1 − r) + o        c = G / 2
//! ```
//!
//! — centred, so its middle reads exactly `L` behind, and at a ratio of one
//! every grain carries on exactly where the last would have: the output is
//! the input `L` late, sinc-exact, with no splice to hear. `o` is the join:
//! zero for the harmonizer's blind splices, and for tape wherever within
//! reach the waveform already matches the newest grain (see `search`).
//!
//! # Holding the level
//!
//! Grains that match sum in amplitude; grains that do not sum in power,
//! and a mix of the two in between. So the sum is normalised by its own
//! expected level, `√(Σᵢ Σⱼ ρᵢⱼ wᵢ wⱼ)`, where `ρ` between neighbours is
//! the correlation measured at the join that started the younger, and
//! between grains further apart the product of the joins between them. A
//! steady tone, every join a perfect match, is divided by the plain sum of
//! the weights and comes out exactly at its own level; noise, matching
//! nothing, keeps its power; and neither wobbles with the grains.
//!
//! # The detuned pair
//!
//! The harmonizer's widener: two more readers at `r` times a few cents
//! down and up, the lower on the left and the upper on the right, each
//! averaged with the centre. They share every join, and at no detune they
//! read exactly what the centre does, so the detune knob comes in from
//! nothing rather than from a step.

use crate::clock_kernel::{Kernel, KERNEL};
use crate::oversample::Decimator;

use super::latency::Shape;
use super::ring::Ring;
use super::search::{Join, Search};

/// The most heads any mode sounds at once.
const MOST_HEADS: usize = 4;

/// The readers, in order: the centre, the lower (left) and the upper
/// (right) of the detuned pair.
const CENTRE: usize = 0;
const LOWER: usize = 1;
const UPPER: usize = 2;

/// The splice engine for one mode.
pub(super) struct Splicer {
    shape: Shape,
    /// Inner samples behind the write head a grain reads at a ratio of one.
    behind: usize,
    /// The raised cosine over a whole grain, one value per inner sample.
    window: Vec<f64>,
    search: Search,
    /// Where each reader's heads read now, newest first.
    heads: [[f64; MOST_HEADS]; 3],
    /// The correlation at the join that started each head, newest first:
    /// how well it matched the head before it.
    matched: [f64; MOST_HEADS],
    /// Inner samples since the newest head started.
    since: usize,
    down: [Decimator; 2],
    kernel: &'static Kernel,
}

impl Splicer {
    /// An engine with grains of `shape`, reading `behind` inner samples
    /// late. Allocates.
    pub(super) fn new(shape: Shape, behind: usize) -> Self {
        assert!((1..=MOST_HEADS).contains(&shape.heads), "{} heads", shape.heads);
        let grain = shape.grain().max(1);
        let window = (0..grain).map(|k| (std::f64::consts::PI * k as f64 / grain as f64).sin().powi(2)).collect();
        let longest = (shape.centre() * shape.fastest).ceil() as usize + behind;
        let offset = (shape.centre() * (shape.fastest - 1.0).max(1.0 - shape.slowest)).ceil() as usize + shape.reach + shape.grain() + 2;
        Self {
            shape,
            behind,
            window,
            search: Search::new(shape.reach, longest, offset),
            heads: [[0.0; MOST_HEADS]; 3],
            matched: [1.0; MOST_HEADS],
            since: 0,
            down: [Decimator::new(); 2],
            kernel: &KERNEL,
        }
    }

    /// Start reading from `ring` at `rate`, from the next frame it is given:
    /// every head where a grain started that many hops ago would be, as
    /// though the engine had been running all along on a steady pitch, so
    /// the first instant sounds whole and the first join is a match. Call
    /// before the next frame goes into `ring`.
    pub(super) fn start(&mut self, ring: &Ring, rate: f64) {
        let t = ring.written() as f64;
        let hop = self.shape.hop as f64;
        let reader: [f64; MOST_HEADS] = std::array::from_fn(|h| self.nominal(t - h as f64 * hop, rate) + h as f64 * hop * rate);
        self.heads = [reader; 3];
        self.matched = [1.0; MOST_HEADS];
        self.since = 0;
        self.down = [Decimator::new(); 2];
    }

    /// One session sample, read from `ring` at `rate`, the detuned pair at
    /// `rate` over and times `spread` (one: no pair), brought down to the
    /// session's rate. Call once per frame, after the frame is in `ring`.
    #[inline]
    pub(super) fn next(&mut self, ring: &Ring, rate: f64, spread: f64) -> [f64; 2] {
        let first = ring.written() - 2;
        let mut inner = [[0.0; 2]; 2];
        for (phase, out) in inner.iter_mut().enumerate() {
            if self.since == self.shape.hop {
                self.join(ring, (first + phase as u64) as f64, rate, spread);
            }
            *out = self.read(ring, rate, spread);
        }
        [self.down[0].downsample(inner[0][0], inner[1][0]), self.down[1].downsample(inner[0][1], inner[1][1])]
    }

    /// Where a grain started at inner time `t` at `ratio` begins, before
    /// its join moves it.
    #[inline]
    fn nominal(&self, t: f64, ratio: f64) -> f64 {
        t - self.behind as f64 + self.shape.centre() * (1.0 - ratio)
    }

    /// One inner sample: every head of each reader under its weight, the
    /// sum held at its level.
    #[inline]
    fn read(&mut self, ring: &Ring, rate: f64, spread: f64) -> [f64; 2] {
        let heads = self.shape.heads;
        let mut weights = [0.0; MOST_HEADS];
        for (h, w) in weights.iter_mut().enumerate().take(heads) {
            *w = self.window[self.since + h * self.shape.hop];
        }
        let gain = self.gain(&weights[..heads]);
        let kernel = self.kernel;
        let sum = |at: &[f64; MOST_HEADS]| {
            let mut total = [0.0; 2];
            // Heads reading the same instant — every head, at no shift —
            // share one read.
            let (mut last, mut value) = (f64::NAN, [0.0; 2]);
            for (&w, &place) in weights[..heads].iter().zip(at) {
                if place != last {
                    (last, value) = (place, ring.read(place, kernel));
                }
                total = [w.mul_add(value[0], total[0]), w.mul_add(value[1], total[1])];
            }
            total.map(|t| gain * t)
        };
        let mut out = sum(&self.heads[CENTRE]);
        if spread != 1.0 {
            out[0] = 0.5 * (out[0] + sum(&self.heads[LOWER])[0]);
            out[1] = 0.5 * (out[1] + sum(&self.heads[UPPER])[1]);
        }
        for (reader, ratio) in self.heads.iter_mut().zip(ratios(rate, spread)) {
            reader.iter_mut().take(heads).for_each(|at| *at += ratio);
        }
        self.since += 1;
        out
    }

    /// One over the expected level of the heads' weighted sum: see the
    /// module's notes. The plain sum of the weights when every join so far
    /// was a perfect match, which is the common case and skips the root.
    #[inline]
    fn gain(&self, weights: &[f64]) -> f64 {
        let plain: f64 = weights.iter().sum();
        if self.matched[..weights.len()].iter().all(|&m| m >= 1.0) {
            return 1.0 / plain;
        }
        let mut level = 0.0;
        for (i, &wi) in weights.iter().enumerate() {
            level = wi.mul_add(wi, level);
            let mut rho = 1.0;
            for (j, &wj) in weights.iter().enumerate().skip(i + 1) {
                // The joins between head `i` (younger) and head `j`.
                rho *= self.matched[j - 1];
                level = (2.0 * rho * wi).mul_add(wj, level);
            }
        }
        1.0 / level.sqrt().max(1.0e-12)
    }

    /// A new grain at inner time `t`: every head moves one along, the
    /// oldest retires, and the new one starts at its nominal place, moved
    /// to where it matches the newest.
    fn join(&mut self, ring: &Ring, t: f64, rate: f64, spread: f64) {
        let continuation = self.heads[CENTRE][0];
        let centre = self.nominal(t, rate);
        let window = self.shape.window(self.behind, rate);
        let Join { start, correlation } = if rate == 1.0 && continuation == centre {
            // Carrying straight on: at a ratio of one a grain continues
            // the last exactly, and there is nothing to search for.
            Join { start: centre, correlation: 1.0 }
        } else if rate == 1.0 {
            // Back at a ratio of one after a shift: home to the nominal
            // place, so the delay is exactly the one declared again.
            self.search.join_at(ring, continuation, centre, window)
        } else {
            self.search.join(ring, continuation, centre, window)
        };
        let starts = ratios(rate, spread).map(|ratio| self.nominal(t, ratio) + start - centre);
        for (reader, start) in self.heads.iter_mut().zip(starts) {
            reader.copy_within(0..MOST_HEADS - 1, 1);
            reader[0] = start;
        }
        self.matched.copy_within(0..MOST_HEADS - 1, 1);
        self.matched[0] = correlation;
        self.since = 0;
    }
}

/// Each reader's rate: the centre's, and the pair's either side of it.
#[inline]
fn ratios(rate: f64, spread: f64) -> [f64; 3] {
    [rate, rate / spread, rate * spread]
}
