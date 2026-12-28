//! Letting go: the gain recovering after the window's minimum has let it
//! up, in the style's shape.
//!
//! Worked in decibels (natural-log gain), because that is how a reduction
//! is heard: a release that recovers in gain rather than in decibels comes
//! back from 12 dB in a third of the time it takes from 3, and on a bass
//! that is several decibels more distortion (measured, the fastest style's
//! 30 Hz harmonics at 6 dB of reduction: −21.9 dB in gain, −23 in decibels).
//! That costs a logarithm and an exponential a sample while the limiter is
//! working, and nothing at all while it is not.
//!
//! The follower never rises above what the window asks for, which is what
//! keeps the limiter's promise through the release: the smoothing after it
//! only averages values that are each low enough.

use super::styles::Recovery;

/// Within this of no reduction is no reduction (in natural-log gain, about
/// a hundred-millionth of a decibel): the follower lands on exactly one, so
/// a limiter that has let go passes its input to the bit.
const LANDED: f64 = -1.0e-9;

#[derive(Debug, Clone, Copy)]
pub(super) struct Release {
    /// The gain now, as a natural log: zero or under.
    now: f64,
    /// The reduction the music has been asking for lately: the level the
    /// auto release lets go to quickly.
    slow: f64,
    /// Per-sample pull of each stage, from the house's one-pole definition.
    fast_a: f64,
    slow_a: f64,
    recovery: Recovery,
}

impl Release {
    pub(super) fn new() -> Self {
        Self { now: 0.0, slow: 0.0, fast_a: 0.0, slow_a: 0.0, recovery: Recovery::Fixed }
    }

    /// The shape and times to let go with: `release_ms` for the quick stage,
    /// the style's slow time for the rest. Real-time safe.
    pub(super) fn set(&mut self, recovery: Recovery, release_ms: f32, sample_rate: f64) {
        use super::super::compressor::one_pole;
        self.recovery = recovery;
        self.fast_a = one_pole(f64::from(release_ms) / 1000.0, sample_rate);
        if let Recovery::Auto { slow_ms } = recovery {
            self.slow_a = one_pole(f64::from(slow_ms) / 1000.0, sample_rate);
        }
    }

    pub(super) fn clear(&mut self) {
        self.now = 0.0;
        self.slow = 0.0;
    }

    /// Hold the gain at or under `limit`: after a change of style, when the
    /// new window asks for less than the follower holds.
    pub(super) fn cap(&mut self, limit: f64) {
        self.now = self.now.min(log_gain(limit));
    }

    /// One sample: `held` is the window's minimum, the most gain any sample
    /// it covers allows. Answers the gain, linear.
    #[inline]
    pub(super) fn next(&mut self, held: f64) -> f64 {
        let auto = matches!(self.recovery, Recovery::Auto { .. });
        if held >= 1.0 && self.now == 0.0 && (!auto || self.slow == 0.0) {
            return 1.0;
        }
        let h = log_gain(held);
        let towards = if auto {
            self.slow = self.slow_a.mul_add(self.slow - h, h);
            if self.slow > LANDED {
                self.slow = 0.0;
            }
            // Quickly up to the level lately asked for; past it, only as
            // fast as that level itself recovers.
            self.slow.max(self.now)
        } else {
            0.0
        };
        let now = self.fast_a.mul_add(self.now - towards, towards).min(h);
        self.now = if now > LANDED { 0.0 } else { now };
        if self.now == 0.0 { 1.0 } else { self.now.exp() }
    }
}

/// A gain as a natural log, no reduction being exactly zero.
fn log_gain(gain: f64) -> f64 {
    if gain >= 1.0 { 0.0 } else { gain.max(f64::MIN_POSITIVE).ln() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The follower never rises over what the window allows, comes down at
    /// once, and lands on exactly one when nothing is asked of it.
    #[test]
    fn it_follows_down_at_once_and_lands_on_one() {
        for recovery in [Recovery::Fixed, Recovery::Auto { slow_ms: 2000.0 }] {
            let mut r = Release::new();
            r.set(recovery, 100.0, 48_000.0);
            assert!((r.next(0.25) - 0.25).abs() < 1e-15, "down at once");
            let mut last = 0.25;
            for _ in 0..48_000 * 60 {
                let e = r.next(1.0);
                assert!(e >= last && e <= 1.0, "it rose past the window or fell");
                last = e;
            }
            assert_eq!(last, 1.0, "{recovery:?} never landed");
        }
    }

    /// Fixed lets go at its time constant in decibels: a 12 dB reduction is
    /// down to 12/e dB after one release time, whatever its depth.
    #[test]
    fn fixed_lets_go_at_its_time_in_decibels() {
        let mut r = Release::new();
        r.set(Recovery::Fixed, 100.0, 48_000.0);
        let start = 10f64.powf(-12.0 / 20.0);
        r.next(start);
        let mut e = 0.0;
        for _ in 0..4_800 {
            e = r.next(1.0);
        }
        let db = 20.0 * e.log10();
        assert!((db + 12.0 / std::f64::consts::E).abs() < 0.01, "{db}");
    }
}
