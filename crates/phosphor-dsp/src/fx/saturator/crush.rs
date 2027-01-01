//! The crush: a shorter word and a slower clock, after the curve.
//!
//! Its aliasing is the point, so it is made to sound deliberate rather
//! than accidental. The clock is the vintage sampler's ([`Converter`]): each
//! word is sampled at the exact fractional instant the crush's clock ticks
//! and each step of the staircase goes in as a band-limited step, so what
//! folds is exactly what an ideal sampler at that rate folds — images in
//! tune with the clock — and never the beat between the clock and the
//! host's grid, which an integer hold adds as tones in tune with nothing.
//! There is no filter in front: that would be a clean converter, not a
//! crusher. The word is rounded mid-tread, so silence stays silence rather
//! than toggling a level, and its length is continuous, so a lane can
//! sweep it.
//!
//! With the clock at the top of its travel the words are taken sample by
//! sample and held back by the converter's own delay ([`Line`]), so the
//! timing never moves when the clock comes in; the two ways cross over in
//! 20 ms.

use crate::clock_kernel::{Kernel, REACH};
use crate::sample_clock::{Converter, Line};
use crate::word::quantize_steps;

/// How long the clock takes to come in or go out.
pub(super) const CLOCK_FADE_SECONDS: f64 = 0.020;

/// The converter's delay, in samples at the rate it runs at: what the
/// unclocked way is held back by so the two line up.
pub(super) const DELAY: f64 = 2.0 * REACH as f64;

/// One channel's crush.
pub(super) struct Crush {
    clocked: Converter,
    held: Line,
    /// Whether the converter has run since it was last cleared.
    running: bool,
}

impl Crush {
    pub(super) fn new() -> Self {
        Self { clocked: Converter::new(), held: Line::new(), running: false }
    }

    pub(super) fn clear(&mut self) {
        self.clocked.clear();
        self.held.clear();
        self.running = false;
    }

    /// One sample at the oversampled rate: `step` the clock's advance a
    /// sample (its rate over the oversampled one), `steps` the word's
    /// levels a unit or `None` for no rounding, `clock` how far in the
    /// clock is, 0 to 1.
    #[inline]
    pub(super) fn tick(&mut self, x: f64, step: f64, steps: Option<f64>, clock: f64, kernel: &Kernel) -> f64 {
        let word = steps.map_or(x, |s| quantize_steps(x, s));
        let unclocked = self.held.tick(word, DELAY, kernel);
        if !self.engage(clock) {
            return unclocked;
        }
        let clocked = self.clocked.tick(x, step, steps, kernel);
        (clocked - unclocked).mul_add(clock, unclocked)
    }

    /// Whether the clock is in at `clock`; a clock gone out is cleared when
    /// it stops, so it comes back from silence rather than from a stale
    /// history.
    #[inline]
    fn engage(&mut self, clock: f64) -> bool {
        if clock <= 0.0 {
            if self.running {
                self.clocked.clear();
                self.running = false;
            }
            return false;
        }
        self.running = true;
        true
    }

    /// Whether both ways hold nothing: silence in is silence out.
    pub(super) fn is_silent(&self) -> bool {
        self.held.is_silent() && self.clocked.is_silent()
    }

    /// One sample of silence while [`Self::is_silent`]: the clock, if it is
    /// in, turns as [`Self::tick`] turns it.
    #[inline]
    pub(super) fn idle(&mut self, step: f64, clock: f64) {
        if self.engage(clock) {
            self.clocked.idle(step);
        }
    }
}
