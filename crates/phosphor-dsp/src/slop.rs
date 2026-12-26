//! An analog oscillator's drift: a slow random walk, one per oscillator.
//!
//! Two properties matter and both are in the word *drift*: it has to move
//! slowly enough that it reads as a tuning rather than as a vibrato, and no
//! two oscillators anywhere in an instrument may ever move together. A
//! one-pole filter on held white noise gives the first; a per-oscillator,
//! per-voice seed gives the second.
//!
//! Moved here out of the Prophet-6 unchanged, so it renders bit for bit as it
//! did, and the CS-80's sixteen oscillators drift by the same walk.

use crate::noise::Noise;

/// How fast the drift moves, in hertz. Slow enough to read as tuning.
pub(crate) const SLOP_HZ: f64 = 0.7;

/// How often the walk takes a new random target, in hertz.
///
/// Fixed in *time* rather than in samples, so that the sequence of targets is
/// the same at 44.1 kHz and at 96 kHz and the drift is a property of the
/// instrument rather than of the audio device. That is what lets the
/// Prophet-6's `the_pitch_is_the_same_at_every_sample_rate` hold to a tenth
/// of a percent with slop running.
pub(crate) const SLOP_UPDATE_HZ: f64 = 40.0;

/// What the one-pole's output has to be multiplied by to reach ±1.
///
/// A 0.7 Hz one-pole fed from a 40 Hz sample-and-hold averages about nine
/// independent values, so its rms is a third of its input's and the walk would
/// otherwise wander at a third of the depth the knob asks for.
const SLOP_GAIN: f64 = 4.0;

/// One oscillator's walk.
#[derive(Debug, Clone)]
pub(crate) struct Slop {
    pub(crate) noise: Noise,
    target: f64,
    value: f64,
    phase: f64,
}

impl Slop {
    pub(crate) fn new(seed: u32) -> Self {
        Self { noise: Noise::new(seed), target: 0.0, value: 0.0, phase: 0.0 }
    }

    /// The drift, −1…+1, to be multiplied by the depth. `step` is
    /// [`SLOP_UPDATE_HZ`] over the rate it is ticked at, `coefficient` the
    /// one-pole's at [`SLOP_HZ`] at that rate.
    #[inline]
    pub(crate) fn tick(&mut self, step: f64, coefficient: f64) -> f64 {
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
            self.target = self.noise.tick();
        }
        self.value += coefficient * (self.target - self.value);
        (self.value * SLOP_GAIN).clamp(-1.0, 1.0)
    }

    pub(crate) fn reset(&mut self) {
        self.value = 0.0;
        self.target = 0.0;
        self.phase = 0.0;
    }
}
