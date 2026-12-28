//! The clock's record: where the bucket-brigade's clock was at every sample,
//! and the inverse — at what instant it reached a given tick.
//!
//! A bucket-brigade line is a queue of a fixed number of stages moved one
//! stage per tick of a clock that a control voltage sets. A sample's delay
//! is therefore not a number anyone sets: it is the time the clock took to
//! tick the queue's length after the sample went in. Keeping the clock's
//! phase Φ — ticks since an arbitrary origin — at every sample turns that
//! into a lookup: the sample that leaves at phase Φ entered at the instant
//! the phase was Φ minus the queue's length.

/// The clock's phase at every sample of a ring, and the newest sample's
/// place in it.
pub(super) struct Clock {
    /// Φ at the end of each sample, in ticks; strictly increasing, since the
    /// clock never stops.
    phase: Vec<f64>,
    mask: usize,
    /// The absolute index of the newest entry. Every index here is
    /// absolute and wraps; only distances from this one are compared.
    newest: usize,
}

/// Once the phase passes this it is brought back by [`REBASE`], so an
/// instance left running for days keeps a microtick of resolution: at 2³²
/// an `f64` resolves 2⁻²⁰ of a tick. Subtracting a power of two from
/// values of that size is exact, so every tick keeps its whole number.
const REBASE_ABOVE: f64 = 4_294_967_296.0;
const REBASE: f64 = 2_147_483_648.0;

impl Clock {
    /// A record `len` samples long — a power of two. Allocates, once.
    pub(super) fn new(len: usize) -> Self {
        debug_assert!(len.is_power_of_two());
        Self { phase: vec![0.0; len], mask: len - 1, newest: 0 }
    }

    /// Forget the past: the record reads as a clock that has always run at
    /// `step` ticks a sample, its newest entry at index `newest` and phase
    /// zero. Bounded — one pass over the ring — and only ever called from a
    /// reset.
    pub(super) fn reset(&mut self, newest: usize, step: f64) {
        self.newest = newest;
        for back in 0..=self.mask {
            self.phase[newest.wrapping_sub(back) & self.mask] = -(back as f64) * step;
        }
    }

    /// Advance by one sample at `step` ticks per sample, and answer the
    /// phase at the start and at the end of it.
    #[inline]
    pub(super) fn advance(&mut self, step: f64) -> (f64, f64) {
        let before = self.at(self.newest);
        self.newest = self.newest.wrapping_add(1);
        let mut after = before + step;
        if after > REBASE_ABOVE {
            // Once every quarter of an hour at the fastest clock: one pass
            // over the ring, bounded, and inaudible since every distance
            // between two entries stays exactly what it was.
            self.phase.iter_mut().for_each(|p| *p -= REBASE);
            after -= REBASE;
            self.phase[self.newest & self.mask] = after;
            return (before - REBASE, after);
        }
        self.phase[self.newest & self.mask] = after;
        (before, after)
    }

    /// The phase at absolute index `index`, which must be inside the ring.
    #[inline]
    pub(super) fn at(&self, index: usize) -> f64 {
        self.phase[index & self.mask]
    }

    /// The instant the clock reached phase `target`: the index `m` with
    /// Φ(m) ≤ target < Φ(m + 1), and how far between the two the phase
    /// crossed it, the clock being steady within a sample.
    ///
    /// `guess` is where the last search for this reader landed. Targets
    /// only ever move forward, so the answer is almost always the guess or
    /// the sample after it: one or two comparisons. A clock that has just
    /// jumped is followed by galloping — steps of 1, 2, 4… — and then
    /// halving, so the worst case is twice the ring's log₂, 28 comparisons,
    /// and the cost per sample is bounded whatever the control voltage did.
    #[inline]
    pub(super) fn find(&self, guess: usize, target: f64) -> (usize, f64) {
        let last = self.mask - 1;
        let oldest = self.newest.wrapping_sub(last);
        let phase = |offset: usize| self.phase[oldest.wrapping_add(offset) & self.mask];
        let mut offset = guess.wrapping_sub(oldest);
        if offset > last {
            offset = 0;
        }
        let offset = offset.min(last - 1);
        // Bracket: the answer lies in lo..hi, Φ(lo) ≤ target and either
        // hi is past the end or Φ(hi) > target.
        let (mut lo, mut hi);
        if phase(offset) <= target {
            lo = offset;
            let mut stride = 1;
            loop {
                let probe = lo + stride;
                if probe >= last {
                    hi = last;
                    break;
                }
                if phase(probe) <= target {
                    lo = probe;
                    stride *= 2;
                } else {
                    hi = probe;
                    break;
                }
            }
        } else {
            hi = offset;
            let mut stride = 1;
            loop {
                if hi <= stride {
                    // Older than the ring remembers: the oldest entry is
                    // the best there is. Never reached while the delay is
                    // held inside the ring, as the line holds it.
                    if phase(0) > target {
                        return (oldest, 0.0);
                    }
                    lo = 0;
                    break;
                }
                let probe = hi - stride;
                if phase(probe) <= target {
                    lo = probe;
                    break;
                }
                hi = probe;
                stride *= 2;
            }
        }
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if phase(mid) <= target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (a, b) = (phase(lo), phase(lo + 1));
        let frac = ((target - a) / (b - a)).clamp(0.0, 1.0);
        (oldest.wrapping_add(lo), frac)
    }
}
