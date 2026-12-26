//! A control value moving in a straight line from one control tick's value
//! to the next, as the Juno-106's voltages leave its CPU through
//! sample-and-holds and their RC filters.

/// A value moving in a straight line toward the one the last tick set.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ramp {
    value: f64,
    target: f64,
    step: f64,
}

impl Ramp {
    pub(super) const fn at(value: f64) -> Self {
        Self { value, target: value, step: 0.0 }
    }

    /// Head for `target` over one tick, from where the last tick left it.
    /// `per_sample` is one over the samples in a tick.
    pub(super) fn retarget(&mut self, target: f64, per_sample: f64) {
        self.value = self.target;
        self.target = target;
        self.step = (target - self.value) * per_sample;
    }

    /// The next sample's value, never past the target: a tick need not be a
    /// whole number of samples, so the last one is cut short.
    #[inline]
    pub(super) fn next(&mut self) -> f64 {
        self.value += self.step;
        self.value = if self.step >= 0.0 { self.value.min(self.target) } else { self.value.max(self.target) };
        self.value
    }

    /// Where it is now, for the tests that watch a ramp.
    #[cfg(test)]
    pub(super) fn value(&self) -> f64 {
        self.value
    }

    pub(super) fn is_resting_at_zero(&self) -> bool {
        self.value == 0.0 && self.target == 0.0
    }
}
