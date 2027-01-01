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

/// A control that arrives exactly, in a fixed time, from wherever it was:
/// a straight line to each new target, `samples` long. For a stage that
/// must land on its identity value to the bit so it can step out of the
/// path — a one-pole only approaches, and a fixed-step ramp takes longer
/// the further it goes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ramp {
    pub(crate) value: f64,
    target: f64,
    step: f64,
}

impl Ramp {
    pub(crate) const fn at(value: f64) -> Self {
        Self { value, target: value, step: 0.0 }
    }

    /// Head for `target`, arriving in `samples`.
    pub(crate) fn aim(&mut self, target: f64, samples: f64) {
        if target != self.target {
            self.target = target;
            self.step = (target - self.value).abs() / samples.max(1.0);
        }
    }

    /// Straight there.
    pub(crate) fn snap(&mut self) {
        self.value = self.target;
    }

    /// Whether it has arrived.
    pub(crate) fn settled(&self) -> bool {
        self.value == self.target
    }

    #[inline]
    pub(crate) fn next(&mut self) -> f64 {
        if self.value < self.target {
            self.value = (self.value + self.step).min(self.target);
        } else if self.value > self.target {
            self.value = (self.value - self.step).max(self.target);
        }
        self.value
    }
}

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

    /// Whether [`Smoother::advance`] at `a` would leave it where it is: at
    /// its target, or so close that the step rounds to nothing — either way
    /// it will never move again until the target does. Tried on a copy, so
    /// the answer is exact.
    pub(crate) fn is_still(&self, a: f64) -> bool {
        let mut next = *self;
        next.advance(a);
        next.value.to_bits() == self.value.to_bits()
    }

    /// [`Smoother::advance`] at `a`, `frames` times over, for an effect at
    /// rest whose glides still move. Stops at the first step that changes
    /// nothing: the step depends on the value and the target alone, so
    /// every one after it would change nothing too, and the value ends
    /// exactly where `frames` steps would have left it.
    pub(crate) fn settle(&mut self, a: f64, frames: usize) {
        for _ in 0..frames {
            let before = self.value.to_bits();
            if self.advance(a).to_bits() == before {
                return;
            }
        }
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
