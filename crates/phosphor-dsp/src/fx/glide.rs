//! A control that arrives rather than jumps.
//!
//! Shared by the effects whose controls are smoothed per sample — the tape's
//! gains, the vintage sampler's gains and corners — so that "how a knob
//! glides" is written once. Moved here out of the tape unchanged.

/// How long a smoothed control takes to arrive, in seconds.
pub(crate) const SMOOTH_SECONDS: f64 = 0.015;

/// Below this a smoother chasing zero *is* zero, so that a control asked for
/// nothing gives nothing rather than a millionth of something.
const SMOOTH_SNAP: f64 = 1.0e-6;

/// A one-pole smoother chasing a target.
#[derive(Clone, Copy, Default)]
pub(crate) struct Smoother {
    pub(crate) value: f64,
    pub(crate) target: f64,
}

impl Smoother {
    pub(crate) fn snap(&mut self, value: f64) {
        self.value = value;
        self.target = value;
    }

    #[inline]
    pub(crate) fn advance(&mut self, a: f64) -> f64 {
        self.value += a * (self.target - self.value);
        if self.target == 0.0 && self.value.abs() < SMOOTH_SNAP {
            self.value = 0.0;
        }
        self.value
    }

    /// A linear ramp rather than a one-pole, for a control that has to
    /// *arrive* rather than approach: a path that is either in the signal or
    /// bypassed, where "asymptotically bypassed" is not bypassed.
    #[inline]
    pub(crate) fn advance_linear(&mut self, step: f64) -> f64 {
        if self.value < self.target {
            self.value = (self.value + step).min(self.target);
        } else if self.value > self.target {
            self.value = (self.value - step).max(self.target);
        }
        self.value
    }
}
