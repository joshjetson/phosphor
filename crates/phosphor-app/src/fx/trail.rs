//! The last few seconds of a stage's gain reduction, read off its meter as
//! its panel is drawn.
//!
//! Kept by whoever draws the panel and nowhere else: it is a view of the
//! meter, not anything the song holds, and it costs the audio thread
//! nothing — the meter is already published every block. Shared by the
//! compressor's picture and the limiter's history, so the two trails read
//! the same way.

use std::sync::Arc;
use std::time::{Duration, Instant};

use phosphor_core::fx::GrMeter;

/// Readings a trail keeps: more than any panel draws across.
pub const TRAIL_LEN: usize = 512;

/// A ring of reductions, a reading every `step`.
#[derive(Debug, Clone)]
pub struct GrTrail {
    step: Duration,
    /// Which meter it is reading; another one starts it afresh.
    meter: usize,
    readings: [f32; TRAIL_LEN],
    head: usize,
    len: usize,
    last: Option<Instant>,
}

impl GrTrail {
    /// An empty trail taking a reading every `step`.
    #[must_use]
    pub const fn new(step: Duration) -> Self {
        Self { step, meter: 0, readings: [0.0; TRAIL_LEN], head: 0, len: 0, last: None }
    }

    /// How long one reading stands for.
    #[must_use]
    pub fn step(&self) -> Duration {
        self.step
    }

    /// Take the readings owed since the last frame, one a step, as decibels
    /// of reduction (positive).
    pub fn read(&mut self, meter: &Arc<GrMeter>, now: Instant) {
        let id = Arc::as_ptr(meter) as usize;
        if id != self.meter {
            *self = Self { meter: id, ..Self::new(self.step) };
        }
        let step = self.step.as_millis().max(1);
        let owed = self.last.map_or(1, |last| (now.saturating_duration_since(last).as_millis() / step) as usize);
        if owed == 0 {
            return;
        }
        let reduction = -meter.current_db();
        for _ in 0..owed.min(TRAIL_LEN) {
            self.readings[self.head] = reduction;
            self.head = (self.head + 1) % TRAIL_LEN;
            self.len = (self.len + 1).min(TRAIL_LEN);
        }
        // On by whole steps, the part of a step left over kept for the next
        // frame: a trail drawn at 30 frames a second still takes a reading
        // every step, not one a frame.
        self.last = Some(match self.last {
            Some(last) if owed < TRAIL_LEN => last + self.step * owed as u32,
            _ => now,
        });
    }

    /// Oldest first.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = f32> + '_ {
        let start = (self.head + TRAIL_LEN - self.len) % TRAIL_LEN;
        (0..self.len).map(move |i| self.readings[(start + i) % TRAIL_LEN])
    }

    /// The most reduction among the newest `count` readings: what a panel
    /// says beside the part of the trail it draws.
    #[must_use]
    pub fn deepest(&self, count: usize) -> f32 {
        self.iter().skip(self.len.saturating_sub(count)).fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trail takes one reading a step, however often it is drawn, keeps
    /// the newest, and starts afresh on another meter.
    #[test]
    fn the_trail_reads_on_time_not_on_frames() {
        let step = Duration::from_millis(25);
        let meter = Arc::new(GrMeter::new());
        let mut trail = GrTrail::new(step);
        let t0 = Instant::now();
        trail.read(&meter, t0);
        trail.read(&meter, t0 + Duration::from_millis(5));
        assert_eq!(trail.len, 1, "a frame inside a step took a reading");
        trail.read(&meter, t0 + step * 4);
        assert_eq!(trail.len, 5);
        trail.read(&meter, t0 + step * 4000);
        assert_eq!(trail.iter().len(), TRAIL_LEN);
        assert_eq!(trail.deepest(10), 0.0);
        let other = Arc::new(GrMeter::new());
        trail.read(&other, t0);
        assert_eq!(trail.len, 1, "another meter's trail carried on from this one's");
    }
}
