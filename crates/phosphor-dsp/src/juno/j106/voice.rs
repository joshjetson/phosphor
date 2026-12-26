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
use super::super::ramp::Ramp;
use super::firmware::Cv;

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
    /// Voice number `index` of the six.
    pub(super) fn new(index: usize) -> Self {
        Self {
            dco: JunoDco::for_voice(index).with_polarity(Polarity::Rising),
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
            self.dco.reload_at_reset(cv.pitch_hz, sr);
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
        self.vca.value()
    }
}
