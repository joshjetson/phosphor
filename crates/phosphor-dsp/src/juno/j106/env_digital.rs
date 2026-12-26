//! The Juno-106's envelope: a fourteen-bit number the voice CPU steps once
//! a tick.
//!
//! Nothing like the 60's capacitor. The attack is a straight line, a fixed
//! step a tick up to full scale. The decay multiplies the distance to the
//! sustain level by a fraction each tick, so it falls exponentially *toward*
//! sustain and its time does not depend on where sustain is; the release
//! does the same toward nothing. Both multiplies drop their low bytes (see
//! [`scale`]), which is what makes their tails straight lines.

use super::curves::{scale, ENV_FULL};

/// The four numbers the envelope reads, as bytes have become firmware
/// values: worked out when a slider moves, read once a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EnvSettings {
    pub(super) attack_step: u16,
    pub(super) decay_multiplier: u16,
    pub(super) sustain: u16,
    pub(super) release_multiplier: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Idle,
    Attack,
    /// Falling toward the sustain level, and then holding it.
    Decay,
    Release,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct DigitalEnv {
    pub(super) level: u16,
    pub(super) stage: Stage,
}

impl DigitalEnv {
    pub(super) const fn new() -> Self {
        Self { level: 0, stage: Stage::Idle }
    }

    /// A key down: the next tick climbs from wherever the level is, so a
    /// voice taken mid-release does not click to zero first.
    pub(super) fn key_on(&mut self) {
        self.stage = Stage::Attack;
    }

    pub(super) fn key_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }

    pub(super) fn kill(&mut self) {
        *self = Self::new();
    }

    pub(super) fn is_active(&self) -> bool {
        self.stage != Stage::Idle
    }

    /// Whether the key is still down: attack, decay or sustain.
    pub(super) fn is_held(&self) -> bool {
        matches!(self.stage, Stage::Attack | Stage::Decay)
    }

    /// One firmware tick.
    pub(super) fn tick(&mut self, s: &EnvSettings) -> u16 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level = self.level.saturating_add(s.attack_step).min(ENV_FULL);
                if self.level == ENV_FULL {
                    self.stage = Stage::Decay;
                }
            }
            // Toward sustain from either side: from above as the decay, and
            // from below when the sustain slider is pushed up under a held
            // note.
            Stage::Decay => {
                self.level = if self.level >= s.sustain {
                    s.sustain + scale(self.level - s.sustain, s.decay_multiplier)
                } else {
                    s.sustain - scale(s.sustain - self.level, s.decay_multiplier)
                };
            }
            Stage::Release => {
                self.level = scale(self.level, s.release_multiplier);
                if self.level == 0 {
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}
