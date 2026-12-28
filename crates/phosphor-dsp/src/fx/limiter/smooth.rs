//! The gain's smoothing: two moving averages in a row, whose combined reach
//! is the look-ahead window and no longer.
//!
//! That is the whole guarantee (Signalsmith's construction): every value
//! the two boxes average was the window's minimum over a stretch that
//! includes the sample the result is applied to, so the average can be no
//! higher than that sample allows. Two boxes rather than one turn the
//! attack from a straight ramp into an S, with no corner for the ear to
//! hear as a click and nothing past the window to overshoot with.
//!
//! The sums run in f64 and are worked out afresh at fixed intervals, so
//! rounding cannot drift through an hour of limiting; and a box full of
//! exact ones is exactly one, so a limiter that has let go is transparent
//! to the bit.

/// How often the running sums are worked out afresh, in samples: a power of
/// two, so the check is a mask.
const RESUM_EVERY: u64 = 1 << 16;

/// One moving average over the last `len` values.
#[derive(Debug, Clone)]
pub(super) struct BoxAverage {
    ring: Box<[f64]>,
    len: usize,
    at: usize,
    sum: f64,
    /// How many values in the box are under one.
    under: usize,
}

impl BoxAverage {
    /// Room for up to `most` values.
    pub(super) fn new(most: usize) -> Self {
        Self { ring: vec![1.0; most.max(1)].into_boxed_slice(), len: 1, at: 0, sum: 1.0, under: 0 }
    }

    /// Averaging the last `len` of `history` (oldest first), which must hold
    /// at least that many. Real-time safe: no allocation, `len` steps.
    pub(super) fn fill(&mut self, len: usize, history: &[f64]) {
        self.len = len.clamp(1, self.ring.len());
        self.at = 0;
        let recent = &history[history.len() - self.len..];
        self.ring[..self.len].copy_from_slice(recent);
        self.resum();
    }

    /// Every value one, `len` long.
    pub(super) fn clear(&mut self, len: usize) {
        self.len = len.clamp(1, self.ring.len());
        self.ring[..self.len].fill(1.0);
        self.at = 0;
        self.resum();
    }

    fn resum(&mut self) {
        let values = &self.ring[..self.len];
        self.under = values.iter().filter(|&&v| v < 1.0).count();
        self.sum = values.iter().sum();
    }

    /// One value in, the average out. `clock` is the limiter's sample count,
    /// which decides when the sum is worked out afresh — the same samples
    /// whatever blocks the audio comes in.
    #[inline]
    pub(super) fn next(&mut self, v: f64, clock: u64) -> f64 {
        let old = std::mem::replace(&mut self.ring[self.at], v);
        self.at = if self.at + 1 == self.len { 0 } else { self.at + 1 };
        self.under = self.under + usize::from(v < 1.0) - usize::from(old < 1.0);
        if self.under == 0 {
            self.sum = self.len as f64;
            return 1.0;
        }
        if clock & (RESUM_EVERY - 1) == 0 {
            self.resum();
        } else {
            self.sum += v - old;
        }
        self.sum / self.len as f64
    }
}

/// Lengths of two boxes whose combined reach is `support` samples: the
/// first takes the larger half.
#[must_use]
pub(super) fn split(support: usize) -> (usize, usize) {
    let first = (support + 2) / 2;
    (first, support + 1 - first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two boxes reach exactly the support they were split from.
    #[test]
    fn the_split_reaches_the_support() {
        for support in 1..400 {
            let (a, b) = split(support);
            assert!(a >= 1 && b >= 1);
            assert_eq!(a + b - 1, support);
        }
    }

    /// The average is the mean of the last `len` values, and a box of ones
    /// is exactly one again however much rounding went through it.
    #[test]
    fn it_averages_and_comes_back_to_exactly_one() {
        let mut b = BoxAverage::new(16);
        b.clear(5);
        let mut last = 0.0;
        for (clock, v) in [0.9, 0.1, 0.7, 0.3, 0.33].into_iter().enumerate() {
            last = b.next(v, clock as u64 + 1);
        }
        assert!((last - (0.9 + 0.1 + 0.7 + 0.3 + 0.33) / 5.0).abs() < 1e-12);
        for clock in 0..5 {
            last = b.next(1.0, 10 + clock);
        }
        assert_eq!(last, 1.0);
    }
}
