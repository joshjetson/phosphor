//! The DCO: one ramp per voice, its pulse comparator and its sub flip-flop,
//! and the mixer that follows them.

// ── PolyBLEP ──

#[inline]
fn poly_blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

// ── DCO ──
//
// One ramp per voice, reset by the divider. On a Juno-6/60 the reset is a PNP
// transistor fired on the falling edge of the clock and the integrator charges
// positive, so the ramp is a *falling* sawtooth; the pulse is a comparator on
// that same ramp, so it is phase-locked to it and its edge lands wherever the
// threshold crosses; the sub is a D-type flip-flop on the clock, so it is
// exactly half the frequency and in phase with the reset.

#[derive(Debug, Clone)]
pub(super) struct JunoDco {
    phase: f64,
    sub_phase: bool, // flip-flop for sub-oscillator
    freq: f64,
    dt: f64,
}

impl JunoDco {
    pub(super) fn new() -> Self {
        Self { phase: 0.0, sub_phase: false, freq: 440.0, dt: 0.01 }
    }

    pub(super) fn set_freq(&mut self, freq: f64, sr: f64) {
        self.freq = freq.clamp(0.1, sr * 0.45);
        self.dt = self.freq / sr;
    }

    /// Returns (saw, pulse, sub_osc).
    pub(super) fn tick(&mut self, pulse_width: f64) -> (f64, f64, f64) {
        let dt = self.dt;
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.sub_phase = !self.sub_phase; // divide by 2
        }
        let t = self.phase;

        // Sawtooth: falling, 1 down to -1 across the period
        let saw = 1.0 - 2.0 * t + poly_blep(t, dt);

        // Pulse: the comparator threshold on the same ramp
        let pw = pulse_width.clamp(0.05, 0.95);
        let mut pulse = if t < pw { 1.0 } else { -1.0 };
        pulse += poly_blep(t, dt);
        pulse -= poly_blep((t - pw).rem_euclid(1.0), dt);

        // Sub-oscillator: square wave, one octave down
        let sub = if self.sub_phase { 1.0 } else { -1.0 };

        (saw, pulse, sub)
    }
}

// ── Mixer ──

/// The DCO mixer: two switches and two faders, the same four on both
/// instruments.
#[derive(Debug, Clone, Copy)]
pub(super) struct MixLevels {
    pub(super) saw: bool,
    pub(super) pulse: bool,
    pub(super) sub: f64,
    pub(super) noise: f64,
}

impl MixLevels {
    /// One sample of the mix, from the DCO's `(saw, pulse, sub)` and the
    /// shared noise.
    #[inline]
    pub(super) fn mix(&self, (saw, pulse, sub): (f64, f64, f64), noise: f64) -> f64 {
        let mut mixed = 0.0;
        let mut weight = 0.0;
        if self.saw { mixed += saw; weight += 1.0; }
        if self.pulse { mixed += pulse; weight += 1.0; }
        mixed += sub * self.sub;
        weight += self.sub;
        mixed += noise * self.noise;
        weight += self.noise;
        // Scale so that adding a source raises the level rather than the peak.
        if weight > 1.0 { mixed /= weight.sqrt(); }
        mixed
    }
}
