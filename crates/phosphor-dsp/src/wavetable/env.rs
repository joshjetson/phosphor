//! The envelopes: delay, attack, hold, decay, sustain, release, each
//! moving segment bent by its curve.
//!
//! Stepped once a control tick, the voice ramping between ticks. Each step
//! lands the level exactly where the segment's closed form puts it at that
//! moment — the time a stage overran by is carried into the next — so the
//! times on the panel are the times the voice runs to the tick, however the
//! ticks fall. A new key starts the attack from wherever the level is, so a
//! retriggered note never clicks to zero first.

use super::curves::power_scale;

/// One envelope's settings in their units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Times {
    pub delay: f64,
    pub attack: f64,
    pub hold: f64,
    pub decay: f64,
    /// The sustain level, 0..1.
    pub sustain: f64,
    pub release: f64,
    /// The attack's and the falls' power-curve exponents (see
    /// [`super::curves::curve_bend`]).
    pub attack_bend: f64,
    pub fall_bend: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Delay,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
}

#[derive(Debug, Clone, Copy)]
pub struct Envelope {
    stage: Stage,
    level: f64,
    /// Where the moving segment started from: the level a retriggered
    /// attack climbs from, and the level a release falls from.
    from: f64,
    /// Samples into the stage: counted whole, so a stage ends on the sample
    /// its time puts it at and not a rounding later.
    elapsed: f64,
}

impl Default for Envelope {
    fn default() -> Self {
        Self { stage: Stage::Idle, level: 0.0, from: 0.0, elapsed: 0.0 }
    }
}

impl Envelope {
    /// A key: the delay, then the attack from the level now.
    pub fn gate_on(&mut self) {
        self.stage = Stage::Delay;
        self.from = self.level;
        self.elapsed = 0.0;
    }

    /// The key let go: the release from the level now, from any stage.
    pub fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
            self.from = self.level;
            self.elapsed = 0.0;
        }
    }

    /// Silent and still, at once.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.stage == Stage::Idle
    }

    /// Whether the key is still down: any stage short of the release.
    #[must_use]
    pub fn is_held(&self) -> bool {
        !matches!(self.stage, Stage::Idle | Stage::Release)
    }

    #[must_use]
    pub fn level(&self) -> f64 {
        self.level
    }

    /// `samples` on at `sample_rate`, at the settings `t`: the level then.
    pub fn advance(&mut self, t: &Times, samples: usize, sample_rate: f64) -> f64 {
        self.elapsed += samples as f64;
        // Each pass either settles in a stage or moves past one whose time
        // is up, carrying what is left over; seven stages bound it.
        for _ in 0..7 {
            let seconds = match self.stage {
                Stage::Idle | Stage::Sustain => break,
                Stage::Delay => t.delay,
                Stage::Attack => t.attack,
                Stage::Hold => t.hold,
                Stage::Decay => t.decay,
                Stage::Release => t.release,
            };
            let length = seconds * sample_rate;
            if self.elapsed < length {
                break;
            }
            self.elapsed -= length;
            self.stage = match self.stage {
                Stage::Delay => Stage::Attack,
                Stage::Attack => Stage::Hold,
                Stage::Hold => Stage::Decay,
                Stage::Decay => Stage::Sustain,
                _ => Stage::Idle,
            };
        }
        let x = |seconds: f64| if seconds > 0.0 { (self.elapsed / (seconds * sample_rate)).min(1.0) } else { 1.0 };
        self.level = match self.stage {
            Stage::Idle => 0.0,
            Stage::Delay => self.from,
            Stage::Attack => self.from + (1.0 - self.from) * power_scale(x(t.attack), t.attack_bend),
            Stage::Hold => 1.0,
            Stage::Decay => 1.0 - (1.0 - t.sustain) * power_scale(x(t.decay), t.fall_bend),
            Stage::Sustain => t.sustain,
            Stage::Release => self.from * (1.0 - power_scale(x(t.release), t.fall_bend)),
        };
        self.level
    }
}
