//! Level gates: whether a signal is there at all.
//!
//! Two of them. The voice gate keeps room noise from holding the bands
//! open — the synth hissing along to the air conditioning — and closes
//! every band's target when the voice falls under the `gate` threshold.
//! The carrier gate keeps the consonants and the hiss out while nothing is
//! being played: the microKORG's HPF gate, the VP-330's carrier detector.
//!
//! Each follows the signal's power, opens at its threshold and closes
//! 6 dB under it, so a level sitting on the line does not chatter; its
//! gain then rises and falls at its own times, so opening and closing are
//! fades, not steps.

use super::follow::one_pole;

/// How far under its threshold a gate closes, dB.
const HYSTERESIS_DB: f64 = 6.0;

/// One gate's times and threshold, at one rate.
#[derive(Debug, Clone, Copy)]
pub(super) struct GateSettings {
    /// The power follower's coefficient.
    power: f64,
    /// The gain's coefficients, opening and closing.
    open: f64,
    close: f64,
    /// Opening and closing powers.
    on: f64,
    off: f64,
}

impl GateSettings {
    /// A gate on the power over `window_s`, opening above `threshold_db`
    /// in `open_s` and closing in `close_s`.
    pub(super) fn new(threshold_db: f64, window_s: f64, (open_s, close_s): (f64, f64), fs: f64) -> Self {
        let on = 10f64.powf(threshold_db / 10.0);
        Self {
            power: f64::from(one_pole(window_s, fs)),
            open: f64::from(one_pole(open_s, fs)),
            close: f64::from(one_pole(close_s, fs)),
            on,
            off: on * 10f64.powf(-HYSTERESIS_DB / 10.0),
        }
    }
}

/// One gate's state.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct LevelGate {
    power: f64,
    open: bool,
    gain: f64,
}

impl LevelGate {
    /// One sample of the signal: the gate's gain, 0 shut to 1 open.
    #[inline]
    pub(super) fn tick(&mut self, x: f64, s: &GateSettings) -> f64 {
        // The mean square: a threshold in dBFS reads the signal's RMS.
        self.power += s.power * (x * x - self.power);
        if self.open {
            self.open = self.power >= s.off;
        } else {
            self.open = self.power > s.on;
        }
        let (target, c) = if self.open { (1.0, s.open) } else { (0.0, s.close) };
        self.gain += c * (target - self.gain);
        // Shut at −80 dB: the last step is far under anything heard, and a
        // gate that reaches exactly zero lets the vocoder idle.
        if !self.open && self.gain < 1.0e-4 {
            self.gain = 0.0;
        }
        self.gain
    }

    /// The gain, as it last was.
    pub(super) fn gain(&self) -> f64 {
        self.gain
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Zero a power decayed below `floor`.
    pub(super) fn flush_below(&mut self, floor: f64) {
        if self.power < floor {
            self.power = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over its threshold it opens, under it by less than 6 dB it stays
    /// open, and further under it closes, each as a fade.
    #[test]
    fn it_opens_and_closes_with_hysteresis() {
        let fs = 48_000.0;
        let s = GateSettings::new(-40.0, 0.005, (0.001, 0.050), fs);
        let mut gate = LevelGate::default();
        let sine = |db: f64, n: usize| 10f64.powf(db / 20.0) * std::f64::consts::SQRT_2 * (n as f64 * 0.1).sin();
        let run = |db: f64, gate: &mut LevelGate| {
            let mut g = 0.0;
            for n in 0..24_000 {
                g = gate.tick(sine(db, n), &s);
            }
            g
        };
        assert!(run(-30.0, &mut gate) > 0.99, "a level over the threshold did not open it");
        assert!(run(-43.0, &mut gate) > 0.99, "3 dB under, it closed: no hysteresis");
        assert!(run(-50.0, &mut gate) == 0.0, "10 dB under, it stayed open");
        assert!(run(-43.0, &mut gate) == 0.0, "3 dB under, it opened from shut");
    }
}
