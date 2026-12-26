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

/// Control ticks a switch thrown under a sounding note fades across — a
/// table swapped, an oscillator or a filter switched in or out, a source
/// moved: 128 samples, 2.7 ms at 48 kHz, long enough that no step is
/// heard and short enough to feel at once.
pub const FADE_TICKS: usize = 8;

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

/// A share, 0 to 1, that moves to a new target in a straight line across
/// [`FADE_TICKS`] ticks: how present a switched source or filter is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Fade {
    share: Ramp,
    target: f32,
    ticks_left: usize,
}

impl Fade {
    /// Head for `target`: across the fade from where it stands, or — on a
    /// note's first tick (`snap`) — there at once.
    pub fn set(&mut self, target: f32, snap: bool) {
        if snap {
            *self = Self { share: Ramp::at(target), target, ticks_left: 0 };
        } else if target != self.target {
            self.target = target;
            self.ticks_left = FADE_TICKS;
        }
    }

    /// One tick on, `samples` long: an equal step of the way that is left,
    /// and exactly there on the last.
    pub fn tick(&mut self, samples: usize) {
        if self.ticks_left == 0 {
            self.share.land(self.target);
            return;
        }
        let value = self.share.value;
        self.share.aim(value + (self.target - value) / self.ticks_left as f32, samples);
        self.ticks_left -= 1;
    }

    /// Moving this tick.
    #[must_use]
    pub fn fading(&self) -> bool {
        self.share.step != 0.0
    }

    /// Present at all: there, or still on the way out.
    #[must_use]
    pub fn present(&self) -> bool {
        self.target > 0.0 || self.share.value > 0.0
    }

    /// The next sample's share.
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.share.next()
    }
}
