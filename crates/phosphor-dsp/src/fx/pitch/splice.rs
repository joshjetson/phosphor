//! Tape's engine: the signal read back at the shifted rate — exact pitch,
//! the formants moving with it, as a tape played faster or slower — in
//! grains joined end to end, each where the waveform already matches, to
//! keep its length.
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
//! wherever within reach the waveform already matches the newest grain
//! (see `search`).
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

use crate::clock_kernel::{Kernel, KERNEL};
use crate::oversample::Decimator;

use super::latency::Shape;
use super::ring::Ring;
use super::search::{Join, Search};

/// The most heads the engine sounds at once.
const MOST_HEADS: usize = 4;

/// Tape's splice engine.
pub(super) struct Splicer {
    shape: Shape,
    /// Inner samples behind the write head a grain reads at a ratio of one.
    behind: usize,
    /// The raised cosine over a whole grain, one value per inner sample.
    window: Vec<f64>,
    search: Search,
    /// Where the newest head read when the next join's search was set
    /// going, a few milliseconds ahead of it.
    prepared: Option<f64>,
    /// Where each head reads now, newest first.
    heads: [f64; MOST_HEADS],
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
            search: Search::decimated(shape.reach, longest, offset, shape.step),
            prepared: None,
            heads: [0.0; MOST_HEADS],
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
        self.heads = std::array::from_fn(|h| self.nominal(t - h as f64 * hop, rate) + h as f64 * hop * rate);
        self.matched = [1.0; MOST_HEADS];
        self.since = 0;
        self.down = [Decimator::new(); 2];
        self.search.cancel();
        self.prepared = None;
    }

    /// One session sample, read from `ring` at `rate` and brought down to
    /// the session's rate. Call once per frame, after the frame is in
    /// `ring`.
    #[inline]
    pub(super) fn next(&mut self, ring: &Ring, rate: f64) -> [f64; 2] {
        let first = ring.written() - 2;
        let mut inner = [[0.0; 2]; 2];
        for (phase, out) in inner.iter_mut().enumerate() {
            let t = (first + phase as u64) as f64;
            if self.since + self.shape.lead == self.shape.hop {
                self.prepare(t, rate);
            }
            self.search.advance(ring);
            if self.since == self.shape.hop {
                self.join(ring, t, rate);
            }
            *out = self.read(ring, rate);
        }
        [self.down[0].downsample(inner[0][0], inner[1][0]), self.down[1].downsample(inner[0][1], inner[1][1])]
    }

    /// Where a grain started at inner time `t` at `rate` begins, before its
    /// join moves it.
    #[inline]
    fn nominal(&self, t: f64, rate: f64) -> f64 {
        t - self.behind as f64 + self.shape.centre() * (1.0 - rate)
    }

    /// One inner sample: every head under its weight, the sum held at its
    /// level.
    #[inline]
    fn read(&mut self, ring: &Ring, rate: f64) -> [f64; 2] {
        let heads = self.shape.heads;
        let mut weights = [0.0; MOST_HEADS];
        for (h, w) in weights.iter_mut().enumerate().take(heads) {
            *w = self.window[self.since + h * self.shape.hop];
        }
        let gain = self.gain(&weights[..heads]);
        let mut total = [0.0; 2];
        // Heads reading the same instant — every head, at no shift — share
        // one read.
        let (mut last, mut value) = (f64::NAN, [0.0; 2]);
        for (&w, &place) in weights[..heads].iter().zip(&self.heads) {
            if place != last {
                (last, value) = (place, ring.read(place, self.kernel));
            }
            total = [w.mul_add(value[0], total[0]), w.mul_add(value[1], total[1])];
        }
        self.heads.iter_mut().take(heads).for_each(|at| *at += rate);
        self.since += 1;
        total.map(|t| gain * t)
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

    /// Set the next join's search going at inner time `t`, `lead` inner
    /// samples before it is due: on the newest head where it reads now and
    /// a nominal place the same lag behind it as the join's will be then,
    /// should the rate hold — the lag being what a search finds, and the
    /// input either side of both places already written. At a ratio of one
    /// a join needs no search.
    fn prepare(&mut self, t: f64, rate: f64) {
        if rate == 1.0 {
            return;
        }
        let lead = self.shape.lead as f64;
        let continuation = self.heads[0];
        let lag = continuation + rate * lead - self.nominal(t + lead, rate);
        let window = self.shape.window(self.behind, rate);
        self.search.begin(continuation, continuation - lag, window, 0, self.shape.lead);
        self.prepared = Some(continuation);
    }

    /// A new grain at inner time `t`: every head moves one along, the
    /// oldest retires, and the new one starts at its nominal place, moved
    /// to where it matches the newest.
    fn join(&mut self, ring: &Ring, t: f64, rate: f64) {
        let continuation = self.heads[0];
        let nominal = self.nominal(t, rate);
        let window = self.shape.window(self.behind, rate);
        let prepared = self.prepared.take().zip(self.search.finish(ring));
        let Join { start, correlation } = if rate == 1.0 && continuation == nominal {
            // Carrying straight on: at a ratio of one a grain continues
            // the last exactly, and there is nothing to search for.
            Join { start: nominal, correlation: 1.0 }
        } else if rate == 1.0 {
            // Back at a ratio of one after a shift: home to the nominal
            // place, so the delay is exactly the one declared again.
            self.search.join_at(ring, continuation, nominal, window)
        } else if let Some((from, join)) = prepared {
            // Searched ahead: the lag it found from where the newest head
            // was then, from where it is now.
            Join { start: continuation - (from - join.start), ..join }
        } else {
            self.search.join(ring, continuation, nominal, window)
        };
        self.heads.copy_within(0..MOST_HEADS - 1, 1);
        self.heads[0] = start;
        self.matched.copy_within(0..MOST_HEADS - 1, 1);
        self.matched[0] = correlation;
        self.since = 0;
    }
}
