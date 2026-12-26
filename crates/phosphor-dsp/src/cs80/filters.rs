//! One channel voice's two filters: the IG00156 high-pass, then the
//! IG00156 low-pass, each a two-pole state-variable filter with its own
//! resonance (V [SM 41; JH]); together a band-pass (V [OM p.20]). The order
//! high-pass first is E [CS].
//!
//! The filters are the crate's unvoiced state-variable filter: Haible's
//! analysis finds the CS-80's distortion-free and capped short of
//! oscillation (the Q law in `curves.rs` holds the cap). The corners are
//! worked out at the control rate and slid across it a sample at a time, so
//! a sweep is smooth and no `tan` runs per sample.

use std::f64::consts::PI;

use crate::filter::{Svf, SvfCoeffs};

/// The highest corner a filter is asked for, as a fraction of the sample
/// rate: the prewarp's `tan` runs away at Nyquist.
const CORNER_CEILING: f64 = 0.45;

/// The lowest corner, in hertz: below the audio band, the filter's state
/// would ring down for seconds.
const CORNER_FLOOR_HZ: f64 = 5.0;

/// The prewarped corner (`tan(π·hz/sr)`) a filter runs for a corner asked
/// at `hz`, held inside the floor and the ceiling — what the voice plays
/// and what the picture draws.
pub(super) fn prewarped(hz: f64, sr: f64) -> f64 {
    (PI * hz.clamp(CORNER_FLOOR_HZ, CORNER_CEILING * sr) / sr).tan()
}

/// One filter's prewarped corner and damping, sliding toward a target.
#[derive(Debug, Clone, Copy, Default)]
struct Slide {
    g: f64,
    step: f64,
    damping: f64,
}

impl Slide {
    /// Head for `hz` with resonance `q` over the next `steps` samples.
    fn aim(&mut self, hz: f64, q: f64, sr: f64, steps: f64) {
        self.step = (prewarped(hz, sr) - self.g) / steps;
        self.damping = 1.0 / q;
    }

    /// Land on `hz` now, with no slide: a fresh note's first corner.
    fn set(&mut self, hz: f64, q: f64, sr: f64) {
        self.aim(hz, q, sr, 1.0);
        self.g += self.step;
        self.step = 0.0;
    }

    #[inline]
    fn next(&mut self) -> SvfCoeffs {
        self.g += self.step;
        SvfCoeffs::from_g(self.g, self.damping)
    }
}

/// The two filters' corners in hertz and their resonances as Q.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Corners {
    pub(super) high_hz: f64,
    pub(super) high_q: f64,
    pub(super) low_hz: f64,
    pub(super) low_q: f64,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Filters {
    high: Svf,
    low: Svf,
    high_slide: Slide,
    low_slide: Slide,
}

impl Filters {
    /// Slide to `corners` over the next `steps` samples.
    pub(super) fn aim(&mut self, corners: &Corners, sr: f64, steps: f64) {
        self.high_slide.aim(corners.high_hz, corners.high_q, sr, steps);
        self.low_slide.aim(corners.low_hz, corners.low_q, sr, steps);
    }

    /// Be at `corners` now: where a note's first sample starts.
    pub(super) fn set(&mut self, corners: &Corners, sr: f64) {
        self.high_slide.set(corners.high_hz, corners.high_q, sr);
        self.low_slide.set(corners.low_hz, corners.low_q, sr);
    }

    /// One sample through the high-pass and then the low-pass.
    #[inline]
    pub(super) fn tick(&mut self, x: f64) -> f64 {
        let high = self.high.tick_with(x, self.high_slide.next()).2;
        self.low.tick_with(high, self.low_slide.next()).0
    }

    /// Zero whatever has rung down to nothing, so an idle voice never
    /// fills with subnormal numbers.
    pub(super) fn settle(&mut self) {
        self.high.flush_below(1e-20);
        self.low.flush_below(1e-20);
    }
}
