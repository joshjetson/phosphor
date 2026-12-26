//! The control tick: every sixteen samples the modulation is worked out
//! afresh, and between ticks every value it sets is slid in a straight
//! line, so nothing steps.
//!
//! Sixteen samples is 3 kHz at 48 kHz — fast enough for an envelope's
//! attack to be a curve rather than a corner — and the matrix, envelopes
//! and LFOs cost a sixteenth of what they would per sample. Ableton's
//! Wavetable runs its modulation every 32 samples when its high-quality
//! switch is off. The ticks are counted from the instrument's own start,
//! never from a block's, so the same notes render the same whatever the
//! block size.

/// Samples a control tick.
pub const TICK: usize = 16;

/// A value slid across a tick toward the one the tick worked out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ramp {
    pub value: f32,
    step: f32,
}

impl Ramp {
    /// Standing at `value`.
    #[must_use]
    pub const fn at(value: f32) -> Self {
        Self { value, step: 0.0 }
    }

    /// Slide to `target` over the `samples` left in this tick.
    pub fn aim(&mut self, target: f32, samples: usize) {
        self.step = if samples > 0 { (target - self.value) / samples as f32 } else { 0.0 };
        if samples == 0 {
            self.value = target;
        }
    }

    /// The next sample's value.
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.value += self.step;
        self.value
    }

    /// Land exactly on `target`, as the tick ends: no rounding carried.
    pub fn land(&mut self, target: f32) {
        self.value = target;
        self.step = 0.0;
    }
}
