//! The Juno-60's analog LFO: a triangle, held then faded in after a key.

// ── LFO ──

#[derive(Debug, Clone)]
pub(super) struct JunoLfo {
    phase: f64,
    pub(super) rate: f64,
    pub(super) hold: f64,
    pub(super) fade: f64,
    pub(super) elapsed: f64,
    level: f64,
}

impl JunoLfo {
    pub(super) fn new() -> Self {
        Self { phase: 0.0, rate: 1.0, hold: 0.0, fade: 0.0, elapsed: 0.0, level: 1.0 }
    }

    /// Restart the delay. Called on the first key of a phrase, not on every
    /// note: on the instrument the delay runs from the gate going high, so a
    /// second note added to a held chord does not reset the vibrato.
    pub(super) fn trigger_delay(&mut self) {
        self.elapsed = 0.0;
        self.level = if self.hold + self.fade <= 0.0 { 1.0 } else { 0.0 };
    }

    /// Returns triangle LFO output (-1..1), through the delay.
    pub(super) fn tick(&mut self, sr: f64) -> f64 {
        self.phase += self.rate / sr;
        if self.phase >= 1.0 { self.phase -= 1.0; }
        if self.level < 1.0 {
            self.elapsed += 1.0 / sr;
            self.level = ((self.elapsed - self.hold) / self.fade.max(1e-6)).clamp(0.0, 1.0);
        }
        self.wave() * self.level
    }

    /// The triangle itself, -1..1, not held back by the delay: what the
    /// bender lever's push brings in.
    pub(super) fn wave(&self) -> f64 {
        if self.phase < 0.5 { 4.0 * self.phase - 1.0 } else { 3.0 - 4.0 * self.phase }
    }
}
