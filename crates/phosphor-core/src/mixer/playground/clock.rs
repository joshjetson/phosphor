//! The playground's clock, kept the way the transport keeps its own: whole
//! ticks and a carried fraction, moved by integer arithmetic, so a launch
//! lands on the very frame its bar does however the blocks fall — a sum of
//! floating-point steps drifts by a frame now and then, and a frame early
//! or late is a different sample in an export than in playback.

use crate::transport::Transport;

use super::super::audio_clips::Clock;

/// A point on the clock: whole ticks, and the fraction carried in units
/// of `1 / (6000 · rate)` of a tick — the transport's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Mark {
    pub tick: i64,
    pub residual: u64,
}

impl Mark {
    pub fn at(tick: i64) -> Self {
        Self { tick, residual: 0 }
    }

    /// The point `ticks` later (earlier, negative), at `rate`: whole ticks
    /// moved as integers, only the fraction as a float, so a mark a long
    /// way into a set keeps every bit of where it was.
    pub fn shifted(self, ticks: f64, rate: u32) -> Self {
        let unit = 6000 * u64::from(rate.max(1));
        let whole = ticks.floor();
        let carried = self.residual + ((ticks - whole) * unit as f64) as u64;
        Self { tick: self.tick + whole as i64 + (carried / unit) as i64, residual: carried % unit }
    }
}

/// The clock at the top of a block, and the tempo it runs at in it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Now {
    pub mark: Mark,
    pub centibpm: u32,
    pub rate: u32,
}

impl Now {
    fn clock(self) -> Clock<'static> {
        Clock::Steady(self.centibpm)
    }

    /// Ticks a frame.
    pub fn per_frame(self) -> f64 {
        f64::from(self.centibpm) * Transport::PPQ as f64 / (6000.0 * f64::from(self.rate.max(1)))
    }

    /// Ticks from `start` to now, with the fraction: where a loop that
    /// began at `start` is.
    pub fn since(self, start: Mark) -> f64 {
        let unit = 6000.0 * f64::from(self.rate.max(1));
        (self.mark.tick - start.tick) as f64 + (self.mark.residual as f64 - start.residual as f64) / unit
    }

    /// The clock `frames` frames on.
    pub fn after(self, frames: u64) -> Mark {
        let (tick, residual) = self.clock().advance(self.mark.tick, self.mark.residual, frames, self.rate, None);
        Mark { tick, residual }
    }

    /// The first frame at or past tick `target`; none when it has passed.
    pub fn frames_to(self, target: i64) -> u64 {
        self.clock().frames_until(self.mark.tick, self.mark.residual, target, self.rate)
    }

    /// The first frame at or past `at`, to the fraction of a tick: none
    /// when it has passed.
    pub fn frames_to_mark(self, at: Mark) -> u64 {
        let ticks = -self.since(at);
        if ticks <= 0.0 { 0 } else { (ticks / self.per_frame().max(f64::MIN_POSITIVE)).ceil() as u64 }
    }

    /// The next multiple of `quantum` ticks at or after now — now itself
    /// only when the clock sits exactly on one.
    pub fn next_multiple(self, quantum: i64) -> i64 {
        let q = quantum.max(1);
        let on = self.mark.tick.rem_euclid(q) == 0 && self.mark.residual == 0;
        if on { self.mark.tick } else { (self.mark.tick.div_euclid(q) + 1) * q }
    }

    /// The last multiple of `quantum` ticks at or before now.
    pub fn last_multiple(self, quantum: i64) -> i64 {
        let q = quantum.max(1);
        self.mark.tick.div_euclid(q) * q
    }
}
