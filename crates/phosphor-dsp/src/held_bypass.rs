//! The bypass of an effect that declares a fixed delay.
//!
//! The mix holds every other path back by an effect's declared delay,
//! bypassed or not, so a bypass never moves a track in time. The effect
//! must then keep that delay while off: bypassed, it plays its input held
//! back by exactly the delay, and the switch crosses over in the mixer's
//! own fade. The saturator and the vintage sampler share this one.

use crate::frame_delay::FrameDelay;
use crate::glide::Smoother;

/// How long the switch takes to cross over: the mixer's own fade.
const BYPASS_SECONDS: f64 = 0.008;

/// The input held back by a fixed delay, and how far in the effect is.
pub(crate) struct HeldBypass {
    held: FrameDelay,
    /// 1 in the signal, 0 bypassed; linear, so the switch lands.
    engaged: Smoother,
    step: f64,
}

impl HeldBypass {
    /// A bypass holding the input back `delay` samples, engaged.
    pub(crate) fn new(delay: usize) -> Self {
        Self { held: FrameDelay::new(delay), engaged: Smoother { value: 1.0, target: 1.0 }, step: 1.0 }
    }

    pub(crate) fn set_rate(&mut self, sample_rate: f64) {
        self.step = 1.0 / (BYPASS_SECONDS * sample_rate);
    }

    pub(crate) fn set_bypassed(&mut self, bypassed: bool) {
        self.engaged.target = if bypassed { 0.0 } else { 1.0 };
    }

    /// Land the switch where it is going: a session load.
    pub(crate) fn snap(&mut self) {
        self.engaged.snap(self.engaged.target);
    }

    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }

    /// Whether the input it holds back is all silence.
    pub(crate) fn is_silent(&self) -> bool {
        self.held.is_silent()
    }

    /// `frames` frames of silence while [`Self::is_silent`]: the switch
    /// goes on across as [`Self::tick`] moves it, and silence held back is
    /// silence.
    pub(crate) fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.engaged.advance_linear(self.step);
        }
    }

    /// One frame: `input` goes in, and the effect's `out` for it comes
    /// back, crossed with the held input as far as the switch has gone.
    /// Engaged, `out` itself, bit for bit.
    #[inline]
    pub(crate) fn tick(&mut self, input: [f32; 2], out: [f64; 2]) -> [f64; 2] {
        let held = self.held.next(input).map(f64::from);
        let engaged = self.engaged.advance_linear(self.step);
        if engaged >= 1.0 {
            return out;
        }
        if engaged == 0.0 {
            return held;
        }
        [(out[0] - held[0]).mul_add(engaged, held[0]), (out[1] - held[1]).mul_add(engaged, held[1])]
    }
}
