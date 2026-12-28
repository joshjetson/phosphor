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
//!
//! # The same cost at any rate, spread over time
//!
//! The span and the stretch compared are spans of time, so at twice the
//! rate a search held twice the samples, its coarse pass twice the lags of
//! twice the length: four times the work, and at 192 kHz sixteen, into
//! blocks a quarter as long. So the search reads every `step`-th inner
//! sample, `step` being the rate over 48 kHz: its copy always holds the
//! 96 kHz a 48 kHz session's does, and a search is the same work at every
//! rate. (What a session above 48 kHz holds over 48 kHz folds down into
//! that copy unfiltered, which moves where a match is judged by nothing an
//! ear hears.) And it need not all be done in one sample: a join's place
//! is known ahead, so [`Search::begin`] sets one going and
//! [`Search::advance`] does an even share a sample until it is due —
//! [`Search::finish`] does whatever is left then — so a search costs the
//! same share of every block it spans, at any rate.

use super::ring::Ring;

/// Copy samples between the lags (and the samples) of the coarse pass,
/// and the box the coarse pass's copy is smoothed over.
const COARSE: usize = 16;
/// How much better a farther lag must match to be taken over a nearer one.
/// Wide enough that the coarse grid's own error — a peak sampled up to
/// half a coarse step off its top — cannot choose a farther period over a
/// nearer one that matches as well.
const MARGIN: f64 = 0.05;
/// Below this energy a window is silence, and matches nothing.
const SILENT: f64 = 1.0e-20;
/// The strike detector's block: 4 ms of the copy — longer than the beat
/// between the partials of a chord, so a sound that carries on reads
/// steady block to block whatever its harmony; a millisecond block took a
/// bass under a chord for a strike.
const STRIKE_BLOCK: usize = 384;
/// Running sums a comparison keeps at once.
const LANES: usize = 4;
/// How far above the average block the loudest must be to be a strike.
const STRIKE_CREST: f64 = 6.0;
/// Fine comparisons a climb and its parabola are budgeted for: a climb
/// starts within about half a coarse step of its peak, so it takes that
/// many steps up, one each way that fails, and the parabola's two. One
/// that takes longer is finished when its join is due.
const CLIMB_BUDGET: usize = COARSE;

/// A join: where the new grain starts, and how well it matches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Join {
    pub(super) start: f64,
    /// The normalised correlation at the join, 0 to 1: what the crossfade's
    /// gain law reads.
    pub(super) correlation: f64,
}

/// The scratch a search works in, sized once for the longest search there
/// will be, and the search under way.
pub(super) struct Search {
    /// How far either side of the nominal start a join may move, in inner
    /// samples.
    reach: usize,
    /// Inner samples between the copy's samples.
    step: usize,
    /// The mid channel over everything a search compares, every `step`-th
    /// inner sample.
    fine: Vec<f64>,
    /// The same, box-smoothed over [`COARSE`] samples, for the coarse pass.
    smooth: Vec<f64>,
    /// The raised cosine over the window being compared.
    weight: Vec<f64>,
    /// The old grain's window in each copy, weighted by it.
    old_fine: Vec<f64>,
    old_smooth: Vec<f64>,
    /// The coarse pass's score at every coarse lag, nearest the far end
    /// first.
    scores: Vec<f64>,
    job: Option<Job>,
}

/// One search, part done. Lags and lengths are in copy samples.
#[derive(Debug, Clone, Copy)]
struct Job {
    continuation: f64,
    nominal: f64,
    /// The stretch compared, in inner samples and in copy samples.
    window_inner: usize,
    window: usize,
    prefer: i64,
    reach: i64,
    /// The continuation's whole inner sample, the nominal start's lag from
    /// it, and where the copy starts from it.
    a: i64,
    centre: i64,
    first: i64,
    len: usize,
    /// The old window's energy under the taper, coarse and fine.
    energy: (f64, f64),
    /// Work allowed each call to [`Search::advance`], and what has been
    /// allowed and not yet spent: a comparison is done whole, so one that
    /// costs more than a call's share waits until enough has gathered,
    /// and the work stays even across the calls rather than coming in
    /// bursts a comparison long.
    budget: usize,
    credit: usize,
    stage: Stage,
}

/// Where a search has got to.
#[derive(Debug, Clone, Copy)]
enum Stage {
    Copy(usize),
    Smooth(usize, f64),
    /// The next block, the loudest block's energy, all of it, and how many.
    Struck(usize, f64, f64, f64),
    /// A strike found: its join, measured but not searched for, to make.
    Strike,
    /// The next sample of the taper, its rotation, and the energies so far.
    Weigh(usize, f64, f64, f64, f64),
    Coarse(usize),
    /// Every coarse lag scored: the one to climb from, and its first fine
    /// comparison, to make.
    Choose,
    /// Which way the climb goes, and the best lag and score so far.
    Climb(i64, i64, f64),
    Done(Join),
}

impl Search {
    /// Room for a search of `reach` either side, over windows up to
    /// `longest` inner samples, whose nominal start may sit up to `offset`
    /// from the continuation, reading every inner sample. Allocates.
    #[cfg(test)]
    pub(super) fn new(reach: usize, longest: usize, offset: usize) -> Self {
        Self::decimated(reach, longest, offset, 1)
    }

    /// The same, reading every `step`-th inner sample. Allocates.
    pub(super) fn decimated(reach: usize, longest: usize, offset: usize, step: usize) -> Self {
        let step = step.max(1);
        let span = (longest + 2 * reach + offset).div_ceil(step) + 2 * COARSE + 4;
        let scratch = || vec![0.0; span];
        let lags = 2 * (reach / step / COARSE) + 1;
        Self {
            reach,
            step,
            fine: scratch(),
            smooth: scratch(),
            weight: scratch(),
            old_fine: scratch(),
            old_smooth: scratch(),
            scores: vec![0.0; lags],
            job: None,
        }
    }

    /// The best start near `nominal` for a grain taking over from one that
    /// would continue from `continuation`, compared over `window` inner
    /// samples of input.
    pub(super) fn join(&mut self, ring: &Ring, continuation: f64, nominal: f64, window: usize) -> Join {
        self.begin(continuation, nominal, window, 0, 1);
        self.finish(ring).unwrap_or(Join { start: nominal, correlation: 0.0 })
    }

    /// Set a search going for the join [`Search::join`] would make — but
    /// among periods that match as well taking the one nearest `prefer`
    /// inner samples of lag rather than nearest the nominal start — to be
    /// finished within `lead` calls of [`Search::advance`]. Any search
    /// under way is dropped.
    ///
    /// Leaning (a `prefer` other than none) chooses among the coarse
    /// pass's peaks that match within the margin of the best the one
    /// nearest `prefer` whose top is inside the reach, so the climb can
    /// reach it: the harmonizer's heads, which may only land later than
    /// their place, lean back towards it rather than wander half the
    /// reach late.
    pub(super) fn begin(&mut self, continuation: f64, nominal: f64, window: usize, prefer: i64, lead: usize) {
        let step = self.step as i64;
        let reach = self.reach as i64 / step;
        // Lags are counted from the continuation, so every candidate shares
        // its fraction: candidate `j` starts `step × (centre + j)` before it.
        let a = continuation.floor() as i64;
        let centre = ((continuation - nominal) / step as f64).round() as i64;
        let window_inner = window;
        let window = (window / self.step).max(COARSE);
        let first = (-centre - reach - 1).min(0);
        let last = (window as i64).max(-centre + reach + 1 + window as i64);
        let len = (last - first) as usize;
        let coarse_lags = self.scores.len();
        let work = 4 * len + coarse_lags * (window / COARSE + 1) + (CLIMB_BUDGET + 2) * window;
        let stage = if len > self.fine.len() {
            // Past what the scratch was sized for, which the reach of the
            // readers rules out: join blind rather than read out of bounds.
            Stage::Done(Join { start: nominal, correlation: 0.0 })
        } else {
            Stage::Copy(0)
        };
        self.job = Some(Job {
            continuation,
            nominal,
            window_inner,
            window,
            prefer: prefer / step,
            reach,
            a,
            centre,
            first,
            len,
            energy: (0.0, 0.0),
            budget: work.div_ceil(lead.max(1)),
            credit: 0,
            stage,
        });
    }

    /// Whether a search is set going and not yet taken.
    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Drop the search under way.
    pub(super) fn cancel(&mut self) {
        self.job = None;
    }

    /// One call's share of the search under way.
    #[inline]
    pub(super) fn advance(&mut self, ring: &Ring) {
        if let Some(job) = self.job {
            if !matches!(job.stage, Stage::Done(_)) {
                self.work(ring, job.budget);
            }
        }
    }

    /// Whatever is left of the search under way, and what it found; `None`
    /// when none was set going.
    pub(super) fn finish(&mut self, ring: &Ring) -> Option<Join> {
        self.work(ring, usize::MAX);
        match self.job.take()?.stage {
            Stage::Done(found) => Some(found),
            _ => None,
        }
    }

    /// Move the search under way on by `budget` more units of work, and
    /// whatever was allowed before and not spent: a sample copied,
    /// smoothed, weighed or tested for a strike, or a sample of a
    /// comparison.
    fn work(&mut self, ring: &Ring, budget: usize) {
        let Some(mut job) = self.job else { return };
        let budget = job.credit.saturating_add(budget);
        let step = self.step as i64;
        let mut spent = 0usize;
        let at = |job: &Job, j: i64| (-job.centre - j - job.first) as usize;
        loop {
            // Every step spends no more than it needs, which it is only
            // taken with — what keeps a sample's share a share.
            debug_assert!(spent <= budget, "a search spent {spent} of {budget} in {:?}", job.stage);
            // What the next step costs at most: a sample, a strike block, a
            // coarse comparison, a strike's join or the climb's first
            // comparison, or a climb's comparison with its parabola's two.
            let need = match job.stage {
                Stage::Copy(_) | Stage::Smooth(..) | Stage::Weigh(..) => 1,
                Stage::Struck(..) => STRIKE_BLOCK,
                Stage::Coarse(_) => job.window / COARSE + 1,
                Stage::Strike | Stage::Choose => job.window,
                Stage::Climb(..) => 3 * job.window,
                Stage::Done(_) => usize::MAX,
            };
            if need > budget - spent {
                break;
            }
            job.stage = match job.stage {
                Stage::Copy(i) => {
                    let end = job.len.min(i.saturating_add(budget - spent));
                    for (k, out) in self.fine[i..end].iter_mut().enumerate() {
                        let index = job.a + step * (job.first + (i + k) as i64);
                        *out = ring.at(0, index) + ring.at(1, index);
                    }
                    spent += end - i;
                    if end == job.len { Stage::Smooth(0, 0.0) } else { Stage::Copy(end) }
                }
                Stage::Smooth(i, mut running) => {
                    let end = job.len.min(i.saturating_add(budget - spent));
                    for k in i..end {
                        running += self.fine[k];
                        if k >= COARSE {
                            running -= self.fine[k - COARSE];
                        }
                        self.smooth[k] = running;
                    }
                    spent += end - i;
                    if end == job.len { Stage::Struck(0, 0.0, 0.0, 0.0) } else { Stage::Smooth(end, running) }
                }
                Stage::Struck(block, mut loudest, mut total, mut blocks) => {
                    let whole = job.len / STRIKE_BLOCK;
                    let end = whole.min(block + (budget - spent) / STRIKE_BLOCK);
                    for b in block..end {
                        let energy: f64 = self.fine[b * STRIKE_BLOCK..(b + 1) * STRIKE_BLOCK].iter().map(|v| v * v).sum();
                        loudest = loudest.max(energy);
                        total += energy;
                        blocks += 1.0;
                    }
                    spent += (end - block) * STRIKE_BLOCK;
                    if end < whole {
                        Stage::Struck(end, loudest, total, blocks)
                    } else if total > SILENT && loudest > STRIKE_CREST * total / blocks.max(1.0) {
                        // A strike matches itself best where the new grain
                        // would read what the old one is reading, so a
                        // searched join holds the strike back or plays it
                        // twice; measured, a click train an octave down came
                        // out up to 11 ms off its place and anywhere from 13
                        // dB down to 1.5 dB up. Joined unsearched instead —
                        // at the lag leant towards, the nominal place for
                        // tape — every click lands within a fraction of a
                        // millisecond, its level steady, and the strike
                        // itself covers the splice.
                        Stage::Strike
                    } else {
                        let turn = std::f64::consts::TAU / job.window as f64;
                        Stage::Weigh(0, (0.5 * turn).cos(), (0.5 * turn).sin(), 0.0, 0.0)
                    }
                }
                Stage::Strike => {
                    let place = job.nominal - (job.prefer * step) as f64;
                    spent += job.window;
                    Stage::Done(self.join_at(ring, job.continuation, place, job.window_inner))
                }
                Stage::Weigh(u, mut c, mut s, mut coarse, mut fine) => {
                    // The old grain's window, weighted by the taper once:
                    // every candidate is compared against the same weighted
                    // copy. The taper by a rotation a sample, so no cosine
                    // is evaluated after the first.
                    let turn = std::f64::consts::TAU / job.window as f64;
                    let (turn_cos, turn_sin) = (turn.cos(), turn.sin());
                    let old = (-job.first) as usize;
                    let end = job.window.min(u.saturating_add(budget - spent));
                    for k in u..end {
                        let w = 0.5 - 0.5 * c;
                        (c, s) = (c * turn_cos - s * turn_sin, s * turn_cos + c * turn_sin);
                        self.weight[k] = w;
                        self.old_fine[k] = w * self.fine[old + k];
                        self.old_smooth[k] = w * self.smooth[old + k];
                        // The old window's energy under the taper:
                        // `Σ w·p² = Σ (w·p)²/w`, the weight never zero
                        // (the taper is sampled between its ends).
                        fine += self.old_fine[k] * self.old_fine[k] / w;
                        if k % COARSE == 0 {
                            coarse += self.old_smooth[k] * self.old_smooth[k] / w;
                        }
                    }
                    spent += end - u;
                    if end == job.window {
                        job.energy = (coarse, fine);
                        Stage::Coarse(0)
                    } else {
                        Stage::Weigh(end, c, s, coarse, fine)
                    }
                }
                Stage::Coarse(index) => {
                    // Every COARSE-th lag, on every COARSE-th sample of the
                    // smoothed copy.
                    let lags = (job.reach / COARSE as i64) as usize;
                    let pass = Pass { old: &self.old_smooth, copy: &self.smooth, weight: &self.weight, n: job.window, stride: COARSE, old_energy: job.energy.0 };
                    let per = job.window / COARSE + 1;
                    let end = (2 * lags + 1).min(index + (budget - spent) / per);
                    for (i, score) in self.scores[index..end].iter_mut().enumerate() {
                        let k = (index + i) as i64 - lags as i64;
                        *score = pass.score(at(&job, k * COARSE as i64));
                    }
                    spent += (end - index) * per;
                    if end < 2 * lags + 1 { Stage::Coarse(end) } else { Stage::Choose }
                }
                Stage::Choose => {
                    let lags = job.reach / COARSE as i64;
                    let j = choose(&self.scores, lags, job.prefer / COARSE as i64) * COARSE as i64;
                    let fine = Pass { old: &self.old_fine, copy: &self.fine, weight: &self.weight, n: job.window, stride: 1, old_energy: job.energy.1 };
                    spent += job.window;
                    Stage::Climb(-1, j, fine.score(at(&job, j)))
                }
                Stage::Climb(dir, j, best) => {
                    // From the coarse best, climb lag by lag to the top of
                    // its peak at the full rate. No margin here: the margin
                    // chooses between periods, and inside one peak it would
                    // lean every join towards the nominal place — a steady
                    // lean, and so a pitch error.
                    let fine = Pass { old: &self.old_fine, copy: &self.fine, weight: &self.weight, n: job.window, stride: 1, old_energy: job.energy.1 };
                    let next = j + dir;
                    let c = if next.abs() > job.reach { f64::MIN } else { fine.score(at(&job, next)) };
                    spent += job.window;
                    if c > best {
                        Stage::Climb(dir, next, c)
                    } else if dir < 0 {
                        Stage::Climb(1, j, best)
                    } else {
                        // Between samples: the vertex of the parabola
                        // through the best and its neighbours, when both are
                        // within reach.
                        let between = if j.abs() < job.reach {
                            let (before, after) = (fine.score(at(&job, j - 1)), fine.score(at(&job, j + 1)));
                            spent += 2 * job.window;
                            let curve = before - 2.0 * best + after;
                            if curve < 0.0 { (0.5 * (before - after) / curve).clamp(-0.5, 0.5) } else { 0.0 }
                        } else {
                            0.0
                        };
                        let start = job.continuation - step as f64 * ((job.centre + j) as f64 + between);
                        Stage::Done(Join { start, correlation: best.clamp(0.0, 1.0) })
                    }
                }
                Stage::Done(found) => {
                    job.stage = Stage::Done(found);
                    break;
                }
            };
        }
        job.credit = budget - spent;
        self.job = Some(job);
    }

    /// The match at a start chosen elsewhere: a join that is not searched
    /// for, measured so the crossfade's law still knows how well it fits.
    pub(super) fn join_at(&mut self, ring: &Ring, continuation: f64, start: f64, window: usize) -> Join {
        let step = self.step as i64;
        let a = continuation.floor() as i64;
        let b = a - (continuation - start).round() as i64;
        let n = (window / self.step).min(self.fine.len() / 2).max(1);
        let turn = std::f64::consts::TAU / n as f64;
        let (turn_cos, turn_sin) = (turn.cos(), turn.sin());
        let (mut c, mut s) = ((0.5 * turn).cos(), (0.5 * turn).sin());
        for i in 0..n {
            let w = 0.5 - 0.5 * c;
            (c, s) = (c * turn_cos - s * turn_sin, s * turn_cos + c * turn_sin);
            let (p, q) = (a + step * i as i64, b + step * i as i64);
            self.weight[i] = w;
            self.old_fine[i] = w * (ring.at(0, p) + ring.at(1, p));
            self.fine[i] = ring.at(0, q) + ring.at(1, q);
        }
        let old_energy = (0..n).map(|u| self.old_fine[u] * self.old_fine[u] / self.weight[u]).sum();
        let correlation = Pass { old: &self.old_fine, copy: &self.fine, weight: &self.weight, n, stride: 1, old_energy }.score(0);
        Join { start, correlation: correlation.clamp(0.0, 1.0) }
    }
}

/// The coarse lag, in coarse steps from the nominal start, a climb starts
/// from, given every coarse lag's score (`scores[k + lags]` for lag `k`).
///
/// With no lean, the nearest the nominal start that no farther one beats
/// by the margin. Leaning towards `prefer`, only peaks whose top is
/// inside the span are taken — a match on an end is not a whole number of
/// periods on — and of those within the margin of the best of them, the
/// nearest `prefer`; with none, the unleaning rule.
fn choose(scores: &[f64], lags: i64, prefer: i64) -> i64 {
    let score = |k: i64| scores[(k + lags) as usize];
    if prefer != 0 {
        // A coarse peak right beside an end may have its top past it, so
        // the peaks taken are two coarse steps inside.
        let peaks = || (2 - lags..lags - 1).filter(|&k| score(k) >= score(k - 1) && score(k) >= score(k + 1));
        let top = peaks().map(score).fold(f64::MIN, f64::max);
        if let Some(k) = peaks().filter(|&k| score(k) >= top - MARGIN).min_by_key(|&k| (k - prefer).abs()) {
            return k;
        }
    }
    let mut best = (0i64, f64::MIN);
    for k in nearest_first(lags, 0) {
        if score(k) > best.1 + MARGIN {
            best = (k, score(k));
        }
    }
    best.0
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

impl Pass<'_> {
    /// The normalised correlation under the taper with the candidate whose
    /// window starts at `b` in the copy; zero where either is silence.
    /// Summed four ways at once: one running sum waits on the last add
    /// every sample, and four keep the multiplier busy — most of a search
    /// is these sums.
    #[inline]
    fn score(&self, b: usize) -> f64 {
        let (mut c, mut e) = ([0.0f64; LANES], [0.0f64; LANES]);
        let candidate = &self.copy[b..b + self.n];
        if self.stride == 1 {
            let (old, old_rest) = self.old[..self.n].as_chunks::<LANES>();
            let (q, q_rest) = candidate.as_chunks::<LANES>();
            let (w, w_rest) = self.weight[..self.n].as_chunks::<LANES>();
            for ((old, q), w) in old.iter().zip(q).zip(w) {
                for l in 0..LANES {
                    c[l] = old[l].mul_add(q[l], c[l]);
                    e[l] = (w[l] * q[l]).mul_add(q[l], e[l]);
                }
            }
            for ((old, q), w) in old_rest.iter().zip(q_rest).zip(w_rest) {
                c[0] = old.mul_add(*q, c[0]);
                e[0] = (w * q).mul_add(*q, e[0]);
            }
        } else {
            for (i, u) in (0..self.n).step_by(self.stride).enumerate() {
                let (l, q) = (i % LANES, candidate[u]);
                c[l] = self.old[u].mul_add(q, c[l]);
                e[l] = (self.weight[u] * q).mul_add(q, e[l]);
            }
        }
        let (c, e): (f64, f64) = (c.iter().sum(), e.iter().sum());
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

    /// **A search spread thin finds what one done at once finds**, and
    /// never spends more than it is allowed: on a tone, on noise and on a
    /// strike, reading every inner sample and every fourth, leaning and
    /// not, done a little at a time over many calls — as few as one unit
    /// a call — and then finished, it lands exactly where the same search
    /// in one call lands. (The debug build checks every call's spending.)
    #[test]
    fn a_search_spread_thin_finds_the_same_and_keeps_its_budget() {
        let mut noise_state = 9u32;
        let mut ring = Ring::new(1 << 17);
        for i in 0..96_000usize {
            noise_state = noise_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (f64::from(noise_state >> 8) / f64::from(1u32 << 23) - 1.0) * 0.1;
            let tone = (std::f64::consts::TAU * 97.0 * i as f64 / 48_000.0).sin() * 0.3;
            let strike = if i % 12_000 < 40 { 0.9 } else { 0.0 };
            ring.push(tone + noise + strike, tone - noise + strike);
        }
        for step in [1usize, 4] {
            for prefer in [0i64, -1_000] {
                for at in [60_000.0, 71_990.3, 84_123.7, 95_000.5] {
                    let (continuation, nominal) = (at + 3_000.0, at + 3_000.0 - 700.0 - step as f64 * 3.3);
                    let mut whole = Search::decimated(1_200, 3_000, 2_000, step);
                    whole.begin(continuation, nominal, 2_400, prefer, 1);
                    let once = whole.finish(&ring).expect("a search");
                    for lead in [5usize, 300, 100_000_000] {
                        let mut spread = Search::decimated(1_200, 3_000, 2_000, step);
                        spread.begin(continuation, nominal, 2_400, prefer, lead);
                        for _ in 0..lead.min(2_000) {
                            spread.advance(&ring);
                        }
                        let thin = spread.finish(&ring).expect("a search");
                        assert_eq!(thin, once, "step {step}, lean {prefer}, at {at}, over {lead} calls");
                    }
                }
            }
        }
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
