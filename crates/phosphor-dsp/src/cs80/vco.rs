//! One channel voice's oscillator: the IG00153 VCO and the IG00158
//! waveshaper after it (V [SM 42]).
//!
//! The VCO is a ramp, linear in volts; the waveshaper makes everything else
//! from it — the inverted sawtooth, the pulse (a comparator on the ramp,
//! 50 % to 90 %), and the sine, shaped from a triangle and "not 100 % pure"
//! (E [GX p.27]). There are no level sliders for the sawtooth and the pulse,
//! only an on/off switch each; the sine has its own level, after the
//! filters.

use crate::blep::poly_blep;

/// The two waveforms the switches pick, at equal level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shapes {
    pub(super) saw: bool,
    pub(super) square: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Vco {
    phase: f64,
}

impl Vco {
    /// A ramp starting `phase` (0..1) through its cycle: the sixteen
    /// oscillators start spread, so a chord does not strike in phase.
    pub(super) const fn new(phase: f64) -> Self {
        Self { phase }
    }

    /// One sample at `dt` cycles a sample and the pulse's `duty`: the
    /// switched waveforms' sum and the sine.
    ///
    /// The pulse's average is taken off, as the coupling capacitor after the
    /// comparator takes it: a 90 % pulse would otherwise push a step of
    /// direct current into the filters with every note.
    #[inline]
    pub(super) fn tick(&mut self, dt: f64, duty: f64, shapes: Shapes) -> (f64, f64) {
        let t = self.phase;
        let mut out = 0.0;
        if shapes.saw {
            // The waveshaper's sawtooth falls; its reset is a step up.
            out += 1.0 - 2.0 * t + poly_blep(t, dt);
        }
        if shapes.square {
            let mut pulse = if t < duty { 1.0 } else { -1.0 };
            pulse += poly_blep(t, dt);
            pulse -= poly_blep((t - duty).rem_euclid(1.0), dt);
            out += pulse - (2.0 * duty - 1.0);
        }
        // The triangle from the ramp, rounded toward a sine by the shaper's
        // soft knee: a cubic that leaves about a percent of third harmonic.
        let triangle = 1.0 - 4.0 * (t - 0.5).abs();
        let sine = 1.5 * triangle - 0.5 * triangle * triangle * triangle;

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        (out * 0.5, sine)
    }
}
