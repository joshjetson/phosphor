//! One Juno-106 voice: the shared DCO with its ramp rising, the mixer and
//! the IR3109 ladder, played by the voltages the firmware sets once a tick.
//!
//! The analog voltages — the VCA, the cutoff and the pulse width — leave
//! the CPU through sample-and-holds and RC filters, so each moves in a
//! straight line from one tick's value to the next. That is why the
//! quickest attack is a 4.2 ms ramp, the 106's well-known click, and why a
//! fast envelope or LFO sweep is heard in steps. The pitch is not a voltage
//! at all: the divider is loaded with a new count, which it takes at its
//! next reset, so pitch moves in steps and only ever at a cycle's start.

use super::super::dco::{JunoDco, MixLevels, Polarity};
use super::super::ladder::{gain_for, ringing_at, Ladder};
use super::firmware::Cv;

/// A voltage moving in a straight line toward the value the last tick set.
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

    /// The next sample's value, never past the target: a tick is not a
    /// whole number of samples, so the last one is cut short.
    #[inline]
    pub(super) fn next(&mut self) -> f64 {
        self.value += self.step;
        self.value = if self.step >= 0.0 { self.value.min(self.target) } else { self.value.max(self.target) };
        self.value
    }

    fn is_resting_at_zero(&self) -> bool {
        self.value == 0.0 && self.target == 0.0
    }
}

#[derive(Debug, Clone)]
pub(super) struct Voice {
    dco: JunoDco,
    ladder: Ladder,
    vca: Ramp,
    /// The ladder's integrator gain, ramped rather than the cutoff, so a
    /// sample costs an add and not a `tan`.
    gain: Ramp,
    width: Ramp,
}

impl Voice {
    pub(super) fn new() -> Self {
        Self {
            dco: JunoDco::new().with_polarity(Polarity::Rising),
            ladder: Ladder::new(),
            vca: Ramp::at(0.0),
            gain: Ramp::at(0.0),
            width: Ramp::at(0.5),
        }
    }

    /// Nothing coming out and nothing on its way.
    pub(super) fn is_quiet(&self) -> bool {
        self.vca.is_resting_at_zero()
    }

    /// Take a tick's voltages. A voice starting from silence takes its pitch
    /// at once rather than at the end of the cycle it was resting in, and
    /// starts its filter ringing if the resonance is up far enough.
    pub(super) fn follow(&mut self, cv: &Cv, resonance: f64, sr: f64, per_sample: f64) {
        if self.is_quiet() && cv.vca > 0.0 {
            self.dco.set_freq(cv.pitch_hz, sr);
            self.ladder.start(resonance);
        } else {
            self.dco.reload_at_reset(cv.pitch_hz.clamp(0.1, sr * 0.45) / sr);
        }
        self.vca.retarget(cv.vca, per_sample);
        self.gain.retarget(gain_for(ringing_at(cv.cutoff_hz, resonance, sr), sr), per_sample);
        self.width.retarget(cv.pulse_width, per_sample);
    }

    /// One sample, mono, before the high-pass and the chorus.
    #[inline]
    pub(super) fn process(&mut self, levels: &MixLevels, noise: f64, resonance: f64) -> f64 {
        let mixed = levels.mix(self.dco.tick(self.width.next()), noise);
        let filtered = self.ladder.process(mixed, self.gain.next(), resonance);
        filtered * self.vca.next()
    }

    pub(super) fn kill(&mut self) {
        self.ladder.reset();
        self.vca = Ramp::at(0.0);
    }

    /// The VCA's level this sample, for tests that watch the ramp.
    #[cfg(test)]
    pub(super) fn vca(&self) -> f64 {
        self.vca.value
    }
}
