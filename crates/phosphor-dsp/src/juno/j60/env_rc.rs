//! The Juno-60's analog envelope and its VCA gate: RC curves.

// ── ADSR envelope ──
//
// One envelope per voice, shared by the filter and the amplifier, as on the
// instrument. Every segment is a capacitor charging towards something, which
// is why none of them are straight lines:
//
// * attack charges towards 1.58 and the stage ends when it passes 1.0, so the
//   segment is the first time-constant of an exponential — measured on the
//   real thing as (1-e^-x)/0.632, which is the same curve;
// * decay and release charge towards slightly past their target and stop when
//   they reach it, which is 3.5 time constants across the segment. That is the
//   measured shape, and it is what makes the slider's number the time the
//   segment actually takes.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum EnvStage { Idle, Attack, Decay, Sustain, Release }

/// 1/(1-e^-1): the attack aims here so that it arrives at 1.0 after exactly
/// one time constant.
const ATTACK_AIM: f64 = 1.581_976_706_869_326;
/// Time constants spanned by a decay or release segment, measured.
const ENV_CONSTANTS: f64 = 3.5;
/// How far past its target a decay or release aims so that it arrives after
/// `ENV_CONSTANTS` of them: e^-3.5 / (1 - e^-3.5).
const ENV_UNDERSHOOT: f64 = 0.031_144_869_855_006_6;

#[derive(Debug, Clone)]
pub(super) struct JunoEnvelope {
    pub(super) stage: EnvStage,
    pub(super) level: f64,
    aim: f64,
    attack: f64, decay: f64, pub(super) sustain: f64, release: f64,
    /// Per-sample coefficients for the three timed segments, recomputed only
    /// when a slider moves. The exponential in `env_rate` is not something to
    /// evaluate six times a sample for an answer that changes when a finger
    /// does.
    rates: [f64; 3],
    sample_rate: f64,
}

/// One-pole coefficient for a segment of `seconds` spanning `constants` time
/// constants. Saturates at 1.0, so a zero-length segment is a jump.
fn env_rate(seconds: f64, constants: f64, sr: f64) -> f64 {
    if seconds <= 0.0 { return 1.0; }
    (1.0 - (-constants / (seconds * sr)).exp()).min(1.0)
}

impl JunoEnvelope {
    pub(super) fn new(sr: f64) -> Self {
        let mut env = Self { stage: EnvStage::Idle, level: 0.0, aim: 0.0,
               attack: 0.01, decay: 0.3, sustain: 0.7, release: 0.2,
               rates: [0.0; 3], sample_rate: sr };
        env.retime();
        env
    }

    fn retime(&mut self) {
        let sr = self.sample_rate;
        self.rates = [
            env_rate(self.attack, 1.0, sr),
            env_rate(self.decay, ENV_CONSTANTS, sr),
            env_rate(self.release, ENV_CONSTANTS, sr),
        ];
    }

    /// Follow the three time sliders. A no-op unless one of them moved, which
    /// is what keeps the exponentials off the per-sample path.
    pub(super) fn set_times(&mut self, attack: f64, decay: f64, release: f64) {
        if attack != self.attack || decay != self.decay || release != self.release {
            self.attack = attack;
            self.decay = decay;
            self.release = release;
            self.retime();
        }
    }

    pub(super) fn trigger(&mut self) {
        self.stage = EnvStage::Attack;
        self.aim = ATTACK_AIM;
    }

    pub(super) fn release_env(&mut self) {
        if self.stage != EnvStage::Idle {
            self.stage = EnvStage::Release;
            self.aim = -ENV_UNDERSHOOT * self.level;
        }
    }

    pub(super) fn kill(&mut self) { self.stage = EnvStage::Idle; self.level = 0.0; }
    pub(super) fn is_active(&self) -> bool { self.stage != EnvStage::Idle }
    pub(super) fn is_held(&self) -> bool {
        matches!(self.stage, EnvStage::Attack | EnvStage::Decay | EnvStage::Sustain)
    }

    pub(super) fn enter_decay(&mut self) {
        self.stage = EnvStage::Decay;
        self.aim = self.sustain - ENV_UNDERSHOOT * (self.level - self.sustain);
    }

    pub(super) fn tick(&mut self) -> f64 {
        match self.stage {
            EnvStage::Idle => 0.0,
            EnvStage::Attack => {
                self.level += self.rates[0] * (self.aim - self.level);
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.enter_decay();
                    if self.level <= self.sustain {
                        self.level = self.sustain;
                        self.stage = EnvStage::Sustain;
                    }
                }
                self.level
            }
            EnvStage::Decay => {
                self.level += self.rates[1] * (self.aim - self.level);
                if self.level <= self.sustain {
                    self.level = self.sustain;
                    self.stage = EnvStage::Sustain;
                }
                self.level
            }
            EnvStage::Sustain => self.sustain,
            EnvStage::Release => {
                self.level += self.rates[2] * (self.aim - self.level);
                if self.level <= 0.0 {
                    self.level = 0.0;
                    self.stage = EnvStage::Idle;
                }
                self.level
            }
        }
    }
}

// ── VCA gate ──
//
// The VCA's other position bypasses the envelope and follows the key. It is
// not a hard switch on the instrument either: the gate measures 3 ms up and
// 6 ms down, which is exactly enough to keep the edges out of the speakers.

const GATE_ATTACK: f64 = 0.003;
const GATE_RELEASE: f64 = 0.006;

#[derive(Debug, Clone)]
pub(super) struct JunoGate {
    level: f64,
    /// Fixed by the hardware, so both coefficients are settled at init.
    rates: [f64; 2],
}

impl JunoGate {
    pub(super) fn new(sr: f64) -> Self {
        Self {
            level: 0.0,
            rates: [
                env_rate(GATE_ATTACK, ENV_CONSTANTS, sr),
                env_rate(GATE_RELEASE, ENV_CONSTANTS, sr),
            ],
        }
    }

    pub(super) fn tick(&mut self, held: bool) -> f64 {
        let (aim, rate) = if held { (1.0, self.rates[0]) } else { (0.0, self.rates[1]) };
        self.level += rate * (aim - self.level);
        self.level
    }

    pub(super) fn reset(&mut self) { self.level = 0.0; }
}
