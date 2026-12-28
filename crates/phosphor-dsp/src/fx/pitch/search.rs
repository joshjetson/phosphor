//! Where to join a new grain: the start, within reach of its nominal place,
//! at which the waveform already matches the one it replaces.
//!
//! The old grain, left alone, would go on reading from `continuation`; the
//! new one is meant to start near `nominal`. Both read at the same rate, so
//! how well they match is the input's own correlation between those two
//! places — no resampling needed to measure it. That is the 1981 glitch
//! minimiser's idea ("an autocorrelation function on two time displaced
//! segments … determines the best splicing point", US 4,464,784), measured
//! here as a normalised correlation on the mid channel, so both sides share
//! one join and the stereo image cannot wander.
//!
//! Three refinements make it exact rather than nearly so:
//!
//! * **A tapered window.** A plain sum over a window that does not hold a
//!   whole number of periods leans the peak off the true lag, the same way
//!   every join, and a steady lean is a pitch error: measured, a 110 Hz
//!   tone an octave down came out 1.4 cents flat. Under a raised cosine the
//!   lean is gone.
//! * **Between samples.** The best whole lag is refined by a parabola
//!   through its neighbours, so a join is placed to a fraction of a sample
//!   and the high partials meet in phase too.
//! * **Coarse to fine.** Every eighth lag on every eighth sample of a
//!   box-smoothed copy first, to choose the period; then a climb, lag by
//!   lag at the full rate, to the top of that period's peak.
//!
//! Coarse lags are tried nearest first and a farther one must beat the
//! best by a margin, so a sine — which matches at every period — and
//! silence — which matches nowhere — join where an unsearched splice
//! would.

use super::ring::Ring;

/// Inner samples between the lags (and the samples) of the coarse pass,
/// and the box the coarse pass's copy is smoothed over.
const COARSE: usize = 16;
/// How much better a farther lag must match to be taken over a nearer one.
/// Wide enough that the coarse grid's own error — a peak sampled up to
/// half a coarse step off its top — cannot choose a farther period over a
/// nearer one that matches as well.
const MARGIN: f64 = 0.05;
/// Below this energy a window is silence, and matches nothing.
const SILENT: f64 = 1.0e-20;
/// The strike detector's block: 4 ms at the inner rate of a 48 kHz session
/// (shorter at higher rates, which only makes it keener) — longer than the
/// beat between the partials of a chord, so a sound that carries on reads
/// steady block to block whatever its harmony; a millisecond block took a
/// bass under a chord for a strike.
const STRIKE_BLOCK: usize = 384;
/// How far above the average block the loudest must be to be a strike.
const STRIKE_CREST: f64 = 6.0;

/// A join: where the new grain starts, and how well it matches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Join {
    pub(super) start: f64,
    /// The normalised correlation at the join, 0 to 1: what the crossfade's
    /// gain law reads.
    pub(super) correlation: f64,
}

/// The scratch a search works in, sized once for the longest search there
/// will be.
pub(super) struct Search {
    /// How far either side of the nominal start a join may move, in inner
    /// samples.
    reach: usize,
    /// The mid channel over everything a search compares, at the inner rate.
    fine: Vec<f64>,
    /// The same, box-smoothed over [`COARSE`] samples, for the coarse pass.
    smooth: Vec<f64>,
    /// The raised cosine over the window being compared.
    weight: Vec<f64>,
    /// The old grain's window in each copy, weighted by it.
    old_fine: Vec<f64>,
    old_smooth: Vec<f64>,
}

impl Search {
    /// Room for a search of `reach` either side, over windows up to
    /// `longest` inner samples, whose nominal start may sit up to `offset`
    /// from the continuation. Allocates.
    pub(super) fn new(reach: usize, longest: usize, offset: usize) -> Self {
        let span = longest + 2 * reach + offset + COARSE + 2;
        let scratch = || vec![0.0; span];
        Self { reach, fine: scratch(), smooth: scratch(), weight: scratch(), old_fine: scratch(), old_smooth: scratch() }
    }

    /// The best start near `nominal` for a grain taking over from one that
    /// would continue from `continuation`, compared over `window` inner
    /// samples of input.
    pub(super) fn join(&mut self, ring: &Ring, continuation: f64, nominal: f64, window: usize) -> Join {
        self.find(ring, continuation, nominal, window, 0).0
    }

    /// [`Search::join`] with the coarse pass trying lags nearest `prefer`
    /// first rather than nearest the nominal start, so among periods that
    /// match as well the one nearest `prefer` is taken: the harmonizer's
    /// heads, which may only land later than their place, lean back
    /// towards it rather than wander half the reach late. `None` when the best match climbed onto an end of
    /// the reach: its peak lies past it, and a join there is not a whole
    /// number of periods on — a pitch error — so the caller searches again
    /// from the middle, where a period always fits either side.
    pub(super) fn join_leaning(&mut self, ring: &Ring, continuation: f64, nominal: f64, window: usize, prefer: i64) -> Option<Join> {
        let (join, edge) = self.find(ring, continuation, nominal, window, prefer);
        (!edge).then_some(join)
    }

    /// The search itself, and whether its best match is on an end of the
    /// reach.
    fn find(&mut self, ring: &Ring, continuation: f64, nominal: f64, window: usize, prefer: i64) -> (Join, bool) {
        let reach = self.reach as i64;
        if reach == 0 {
            return (Join { start: nominal, correlation: 1.0 }, false);
        }
        // Lags are counted from the continuation, so every candidate shares
        // its fraction: candidate `j` starts `centre + j` before it.
        let a = continuation.floor() as i64;
        let centre = (continuation - nominal).round() as i64;
        let window = window.max(COARSE) as i64;
        let first = a.min(a - centre - reach - 1);
        let last = (a + window).max(a - centre + reach + 1 + window);
        let len = (last - first) as usize;
        if len > self.fine.len() {
            // Past what the scratch was sized for, which the reach of the
            // readers rules out: join blind rather than read out of bounds.
            return (Join { start: nominal, correlation: 0.0 }, false);
        }
        let window = window as usize;

        // The mid channel over all of it, copied once, and its smoothed
        // twin by a running sum.
        for (i, at) in self.fine[..len].iter_mut().enumerate() {
            let index = first + i as i64;
            *at = ring.at(0, index) + ring.at(1, index);
        }
        let mut running = 0.0;
        for i in 0..len {
            running += self.fine[i];
            if i >= COARSE {
                running -= self.fine[i - COARSE];
            }
            self.smooth[i] = running;
        }
        if self.struck(len) {
            return (self.join_at(ring, continuation, nominal, window), false);
        }

        // The old grain's window, weighted by the taper once: every
        // candidate is compared against the same weighted copy.
        let old = (a - first) as usize;
        self.taper(window);
        for u in 0..window {
            self.old_fine[u] = self.weight[u] * self.fine[old + u];
            self.old_smooth[u] = self.weight[u] * self.smooth[old + u];
        }
        let at = |j: i64| (a - centre - j - first) as usize;
        let coarse = Pass::new(&self.old_smooth, &self.smooth, &self.weight, window, COARSE);
        let fine = Pass::new(&self.old_fine, &self.fine, &self.weight, window, 1);
        // Coarse: every COARSE-th lag, nearest first, on every COARSE-th
        // sample of the smoothed copy.
        let mut best = (0i64, f64::MIN);
        for j in nearest_first(reach / COARSE as i64, prefer / COARSE as i64).map(|k| k * COARSE as i64) {
            let c = coarse.score(at(j));
            if c > best.1 + MARGIN {
                best = (j, c);
            }
        }
        // Fine: from the coarse best, climb lag by lag to the top of its
        // peak at the full rate. No margin here: the margin chooses between
        // periods, and inside one peak it would lean every join towards the
        // nominal place — a steady lean, and so a pitch error.
        let mut best = (best.0, fine.score(at(best.0)));
        for step in [-1i64, 1] {
            loop {
                let j = best.0 + step;
                if j.abs() > reach {
                    break;
                }
                let c = fine.score(at(j));
                if c <= best.1 {
                    break;
                }
                best = (j, c);
            }
        }
        // Between samples: the vertex of the parabola through the best and
        // its neighbours, when both are within reach.
        let (j, peak) = best;
        let between = if j.abs() < reach {
            let (before, after) = (fine.score(at(j - 1)), fine.score(at(j + 1)));
            let curve = before - 2.0 * peak + after;
            if curve < 0.0 { (0.5 * (before - after) / curve).clamp(-0.5, 0.5) } else { 0.0 }
        } else {
            0.0
        };
        (Join { start: continuation - (centre + j) as f64 - between, correlation: peak.clamp(0.0, 1.0) }, j.abs() == reach)
    }

    /// The raised cosine over a window of `n`, into the weight scratch: by
    /// a rotation a sample, so no cosine is evaluated after the first.
    fn taper(&mut self, n: usize) {
        let step = std::f64::consts::TAU / n as f64;
        let (turn_cos, turn_sin) = (step.cos(), step.sin());
        let (mut c, mut s) = ((0.5 * step).cos(), (0.5 * step).sin());
        for w in &mut self.weight[..n] {
            *w = 0.5 - 0.5 * c;
            (c, s) = (c * turn_cos - s * turn_sin, s * turn_cos + c * turn_sin);
        }
    }

    /// Whether the first `len` samples of the copy hold a strike — a hit,
    /// a pluck, a click — rather than a sound that carries on: the loudest
    /// few milliseconds far above the average. A strike matches itself best
    /// where the new grain would read what the old one is reading, so a
    /// searched join holds the strike back or plays it twice; measured, a
    /// click train an octave down came out up to 11 ms off its place and
    /// anywhere from 13 dB down to 1.5 dB up. Joined at its nominal place
    /// instead, every click lands within a fraction of a millisecond, its
    /// level steady, and the strike itself covers the splice.
    fn struck(&self, len: usize) -> bool {
        let (mut loudest, mut total, mut blocks) = (0.0f64, 0.0f64, 0.0f64);
        for block in self.fine[..len].as_chunks::<STRIKE_BLOCK>().0 {
            let energy: f64 = block.iter().map(|v| v * v).sum();
            loudest = loudest.max(energy);
            total += energy;
            blocks += 1.0;
        }
        total > SILENT && loudest > STRIKE_CREST * total / blocks.max(1.0)
    }

    /// The match at a start chosen elsewhere: a join that is not searched
    /// for, measured so the crossfade's law still knows how well it fits.
    pub(super) fn join_at(&mut self, ring: &Ring, continuation: f64, start: f64, window: usize) -> Join {
        let a = continuation.floor() as i64;
        let b = a - (continuation - start).round() as i64;
        let n = window.min(self.fine.len() / 2);
        self.taper(n);
        for i in 0..n {
            self.old_fine[i] = self.weight[i] * (ring.at(0, a + i as i64) + ring.at(1, a + i as i64));
            self.fine[i] = ring.at(0, b + i as i64) + ring.at(1, b + i as i64);
        }
        let correlation = Pass::new(&self.old_fine, &self.fine, &self.weight, n, 1).score(0);
        Join { start, correlation: correlation.clamp(0.0, 1.0) }
    }
}

/// One pass of comparisons: the old window, already weighted, and its
/// energy, against candidates in a copy, every `stride`-th sample.
struct Pass<'a> {
    old: &'a [f64],
    copy: &'a [f64],
    weight: &'a [f64],
    n: usize,
    stride: usize,
    old_energy: f64,
}

impl<'a> Pass<'a> {
    fn new(old: &'a [f64], copy: &'a [f64], weight: &'a [f64], n: usize, stride: usize) -> Self {
        // The old window's energy under the taper: `Σ w·p² = Σ (w·p)²/w`,
        // where the weight is never zero (the taper is sampled between its
        // ends).
        let old_energy = (0..n).step_by(stride).map(|u| old[u] * old[u] / weight[u]).sum();
        Self { old, copy, weight, n, stride, old_energy }
    }

    /// The normalised correlation under the taper with the candidate whose
    /// window starts at `b` in the copy; zero where either is silence.
    #[inline]
    fn score(&self, b: usize) -> f64 {
        let (mut c, mut e) = (0.0, 0.0);
        let candidate = &self.copy[b..b + self.n];
        for u in (0..self.n).step_by(self.stride) {
            let q = candidate[u];
            c = self.old[u].mul_add(q, c);
            e = (self.weight[u] * q).mul_add(q, e);
        }
        let energy = self.old_energy * e;
        if energy < SILENT { 0.0 } else { c / energy.sqrt() }
    }
}

/// `p, p − 1, p + 1, p − 2, p + 2, …` within `±reach`: the lags, nearest
/// `prefer` first, every one of them once.
fn nearest_first(reach: i64, prefer: i64) -> impl Iterator<Item = i64> {
    let prefer = prefer.clamp(-reach, reach);
    (0..=4 * reach).map(move |i| prefer + if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 }).filter(move |k| k.abs() <= reach)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring holding `seconds` of a tone at `hz`, at 48 kHz.
    fn tone(hz: f64, seconds: f64) -> Ring {
        let mut ring = Ring::new(1 << 16);
        for i in 0..(seconds * 48_000.0) as usize {
            let v = (std::f64::consts::TAU * hz * i as f64 / 48_000.0).sin() * 0.4;
            ring.push(v, v);
        }
        ring
    }

    /// **A join on a tone lands a whole number of periods from the
    /// continuation**, to a hundredth of a sample, from low to high and
    /// wherever the nominal place falls: a join that leaned the same way
    /// every time would be a pitch error. (Measured before the climb: a
    /// margin inside the peak leaned joins up to nine samples towards the
    /// nominal place, and a 110 Hz tone an octave down came out 1.3 cents
    /// sharp.) The reach spans a period from 62.5 Hz up; 65 Hz is the
    /// lowest tone here.
    #[test]
    fn a_join_on_a_tone_is_a_whole_number_of_periods() {
        for hz in [65.0, 82.41, 110.0, 440.0, 3_000.0] {
            let ring = tone(hz, 1.0);
            let period = 96_000.0 / hz;
            let mut search = Search::new(768, 4_100, 2_800);
            let mut worst = 0.0f64;
            for k in 0..40 {
                let continuation = 40_000.0 + k as f64 * 37.37;
                let nominal = continuation - 300.0 - k as f64 * 13.1;
                let join = search.join(&ring, continuation, nominal, 3_000);
                let periods = (continuation - join.start) / period;
                let off = (periods - periods.round()) * period;
                worst = worst.max(off.abs());
                assert!((join.start - nominal).abs() <= 769.0, "{hz} Hz: the join left its reach");
            }
            println!("{hz} Hz: worst join {worst:.4} inner samples from a whole period");
            assert!(worst < 0.01, "{hz} Hz: a join landed {worst:.3} samples off a whole period");
        }
    }
}


