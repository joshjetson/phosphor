//! The synth's envelope and ladder filter as closed forms, for drawing.
//!
//! A panel that draws an envelope or a filter curve should draw the one the
//! voice runs, not a textbook sketch of one. These are the same arithmetic
//! as [`super::Envelope`] and [`super::Ladder`], solved for a time or a
//! frequency instead of stepped a sample at a time, and the tests below hold
//! each one against the running code. Pure functions: nothing here touches
//! a voice or the audio thread.

use super::{ATTACK_AIM, ENV_CONSTANTS, ENV_UNDERSHOOT, LADDER_RES_MAX};

/// An envelope's four settings: three times in seconds and a sustain level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvShape {
    pub attack: f64,
    pub decay: f64,
    pub sustain: f64,
    pub release: f64,
}

impl EnvShape {
    /// The shape four panel sliders (attack, decay, sustain, release, each
    /// 0..1) give, through the instrument's own tapers.
    #[must_use]
    pub fn from_sliders(sliders: [f32; 4]) -> Self {
        let t = super::env_times(sliders);
        Self { attack: t.attack, decay: t.decay, sustain: t.sustain, release: t.release }
    }

    /// The level `t` seconds after the key went down, for a key held
    /// `gate` seconds. Each segment is the one-pole charge the voice runs:
    /// the attack aims past 1.0 and stops there after one time constant;
    /// decay and release aim a little past their targets and arrive after
    /// [`ENV_CONSTANTS`] of them, so the slider's time is the segment's.
    #[must_use]
    pub fn level(&self, gate: f64, t: f64) -> f64 {
        if t < 0.0 {
            return 0.0;
        }
        if t <= gate {
            return self.held(t);
        }
        let from = self.held(gate);
        let since = t - gate;
        if self.release <= 0.0 || since >= self.release {
            return 0.0;
        }
        let aim = -ENV_UNDERSHOOT * from;
        (aim + (from - aim) * (-ENV_CONSTANTS * since / self.release).exp()).max(0.0)
    }

    /// The level while the key is held.
    fn held(&self, t: f64) -> f64 {
        if t < self.attack {
            return ATTACK_AIM * (1.0 - (-t / self.attack).exp());
        }
        let since = t - self.attack;
        let s = self.sustain;
        if s >= 1.0 {
            return 1.0;
        }
        if self.decay <= 0.0 || since >= self.decay {
            // A sustain of zero ends the note at the bottom of the decay.
            return s.max(0.0);
        }
        let aim = s - ENV_UNDERSHOOT * (1.0 - s);
        (aim + (1.0 - aim) * (-ENV_CONSTANTS * since / self.decay).exp()).max(s)
    }
}

/// The ladder's small-signal response at `hz`, in decibels, for a corner at
/// `corner_hz` and a resonance of 0..1, at the sample rate it runs at.
///
/// The exact linear response of the four topology-preserving one-poles and
/// the loop round them, the loop closed through the last stage's state as
/// the voice closes it — so the bass loss that comes up with the resonance
/// and the bilinear pull to zero at Nyquist are both in the picture. The
/// saturators are left out: they are unity for a signal small enough to
/// draw a response from.
#[must_use]
pub fn ladder_response_db(hz: f64, corner_hz: f64, resonance: f64, sample_rate: f64) -> f64 {
    let g = (std::f64::consts::PI * corner_hz.min(sample_rate * 0.49) / sample_rate).tan();
    let gg = g / (1.0 + g);
    let k = resonance.clamp(0.0, 1.0) * LADDER_RES_MAX;
    let w = std::f64::consts::TAU * hz / sample_rate;
    let z = (w.cos(), w.sin());
    let pole = (z.0 - (1.0 - 2.0 * gg), z.1);
    // One stage: gg (z + 1) / (z − p). Its state, as the loop reads it at
    // the top of a sample: 2 gg / (z − p) of the stage's input.
    let stage = c_div((gg * (z.0 + 1.0), gg * z.1), pole);
    let state = c_div((2.0 * gg, 0.0), pole);
    let g2 = c_mul(stage, stage);
    let g3 = c_mul(g2, stage);
    let g4 = c_mul(g3, stage);
    let loop_gain = c_mul(state, g3);
    let h = c_div(g4, (1.0 + k * loop_gain.0, k * loop_gain.1));
    10.0 * (h.0 * h.0 + h.1 * h.1).max(1e-30).log10()
}

fn c_mul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn c_div(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let d = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

#[cfg(test)]
mod tests {
    use super::super::{EnvTimes, Envelope, Ladder};
    use super::*;

    /// The closed form against the envelope the voice runs, sample by
    /// sample, through a key held and let go mid-decay and one let go
    /// mid-attack.
    #[test]
    fn the_drawn_envelope_is_the_running_envelope() {
        let sr = 48_000.0;
        for (shape, gate) in [
            (EnvShape { attack: 0.05, decay: 0.3, sustain: 0.6, release: 0.4 }, 0.2),
            (EnvShape { attack: 0.2, decay: 0.1, sustain: 0.3, release: 0.25 }, 0.1),
            (EnvShape { attack: 0.01, decay: 0.2, sustain: 0.0, release: 0.1 }, 0.5),
        ] {
            let mut env = Envelope::new(sr);
            env.set_times(EnvTimes { attack: shape.attack, decay: shape.decay, sustain: shape.sustain, release: shape.release });
            env.trigger();
            let n = ((gate + shape.release + 0.1) * sr) as usize;
            let gate_n = (gate * sr) as usize;
            for i in 0..n {
                if i == gate_n {
                    env.release_env();
                }
                let running = env.tick();
                let drawn = shape.level(gate_n as f64 / sr, (i + 1) as f64 / sr);
                assert!((running - drawn).abs() < 0.01, "{shape:?} sample {i}: running {running}, drawn {drawn}");
            }
        }
    }

    /// The closed form against the ladder itself, fed a sine small enough
    /// that its saturators are unity: within a fraction of a decibel from
    /// the bass to well past the corner, with and without resonance.
    #[test]
    fn the_drawn_filter_is_the_running_filter() {
        let sr = 48_000.0;
        let corner = 1_000.0;
        // The ladder is asked for its corner by slider; find the slider that
        // lands on 1 kHz.
        let slider = (0..=10_000).map(|i| f64::from(i) / 10_000.0).min_by(|a, b| {
            (super::super::cutoff_hz(*a) - corner).abs().total_cmp(&(super::super::cutoff_hz(*b) - corner).abs())
        });
        let slider = slider.unwrap();
        let corner = super::super::cutoff_hz(slider);
        for resonance in [0.0, 0.5, 0.8] {
            for hz in [60.0, 300.0, 1_000.0, 2_000.0, 6_000.0] {
                let mut ladder = Ladder::new();
                let amp = 1e-4;
                let total = (sr * 0.5) as usize;
                let mut peak = 0.0f64;
                for i in 0..total {
                    let x = amp * (std::f64::consts::TAU * hz * i as f64 / sr).sin();
                    let y = ladder.process(x, slider, resonance, sr);
                    if i > total / 2 {
                        peak = peak.max(y.abs());
                    }
                }
                let measured = 20.0 * (peak / amp).log10();
                let drawn = ladder_response_db(hz, corner, resonance, sr);
                assert!((measured - drawn).abs() < 0.3, "res {resonance} at {hz} Hz: measured {measured:.2}, drawn {drawn:.2}");
            }
        }
    }
}
