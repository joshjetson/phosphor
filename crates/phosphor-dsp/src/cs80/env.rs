//! The two envelopes of every channel voice, one generator for both.
//!
//! The VCF envelope is IL-AL-A-D-R (V [OM pp.24-25]): it starts at the
//! initial level, rises in A to the attack level, falls in D to rest at the
//! cutoff the HPF and LPF levers set, holds, and returns in R to the initial
//! level. The VCA envelope is a plain ADSR (V [SM 52], IG00159): from
//! nothing to full, down to the sustain level, back to nothing. Both are the
//! same three targets — where it starts, where the attack goes, where it
//! rests — so one generator plays both, given its [`Levels`].
//!
//! Every segment is a capacitor charging toward an aim past its target,
//! the house curve every pictured envelope runs ([`RC_CURVE`]): the attack
//! aims past the peak and stops there after its time; a fall aims a little
//! past its target and lands on it after its time. No measurement of the
//! IG00152/IG00159's own curve was found, so the CS-80 takes the house
//! curve (E). A segment's start is wherever the envelope was, so a key
//! struck again rises from where it fell to, as a capacitor does.

use crate::synth::{Attack, Fall, RC_CURVE};

/// The house attack's aim and time constants. A curve with a straight
/// attack would fail to build here rather than play wrongly.
const ATTACK: (f64, f64) = match RC_CURVE.attack {
    Attack::Charge { aim, constants } => (aim, constants),
    Attack::Linear => panic!("the house curve charges its attack"),
};

/// The envelope's three targets, live: a lever moved while a note sounds
/// moves the target the envelope is heading for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Levels {
    /// Where it waits before a key and returns to after one.
    pub(super) start: f64,
    /// Where the attack goes.
    pub(super) peak: f64,
    /// Where it holds while the key is down.
    pub(super) rest: f64,
}

/// How close to the end a segment's progress counts as there.
const PROGRESS_SLACK: f64 = 1e-9;

/// One segment's step: the aim (in the segment's own 0..1 progress) and
/// the per-step factor that charges toward it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    aim: f64,
    factor: f64,
}

impl Step {
    /// A segment taking `seconds` at `rate` steps a second.
    fn new(seconds: f64, rate: f64, aim: f64, constants: f64) -> Self {
        let steps = (seconds * rate).max(1.0);
        Self { aim, factor: (-constants / steps).exp() }
    }
}

/// The steps for one envelope's three times, worked once a block for a
/// channel: every voice on the channel shares them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rates {
    attack: Step,
    decay: Step,
    release: Step,
}

impl Rates {
    /// The steps for these times, for a generator ticked `rate` times a
    /// second.
    pub(super) fn new(attack: f64, decay: f64, release: f64, rate: f64) -> Self {
        let fall = |seconds: f64, curve: Fall| Step::new(seconds, rate, 1.0 + curve.undershoot, curve.constants);
        Self {
            attack: Step::new(attack, rate, ATTACK.0, ATTACK.1),
            decay: fall(decay, RC_CURVE.decay),
            release: fall(release, RC_CURVE.release),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Hold,
    Release,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Env {
    stage: Stage,
    /// Where the current segment began; `None` for an attack from rest,
    /// which starts at the start level as the levers set it when the
    /// attack's first step runs.
    from: Option<f64>,
    /// How far through it, 0 to 1.
    progress: f64,
    /// The last level worked out.
    level: f64,
}

impl Env {
    pub(super) const fn new() -> Self {
        Self { stage: Stage::Idle, from: None, progress: 0.0, level: 0.0 }
    }

    /// A key down: the attack from wherever the envelope is.
    pub(super) fn gate_on(&mut self) {
        self.begin(Stage::Attack);
    }

    /// The key up: the release from wherever the envelope is.
    pub(super) fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.begin(Stage::Release);
        }
    }

    /// Whether the envelope has returned to its start and stopped.
    pub(super) fn is_idle(&self) -> bool {
        self.stage == Stage::Idle
    }

    /// Whether a step would only set the level it stands at: waiting at
    /// its start, or holding. Nothing moves until a gate moves it.
    pub(super) fn is_still(&self) -> bool {
        matches!(self.stage, Stage::Idle | Stage::Hold)
    }

    fn begin(&mut self, stage: Stage) {
        self.from = (self.stage != Stage::Idle).then_some(self.level);
        self.stage = stage;
        self.progress = 0.0;
    }

    /// One step: the level now. `release` is the release the voice is
    /// using (the channel's own, or the sustain lever's longer one).
    #[inline]
    pub(super) fn tick(&mut self, levels: &Levels, rates: &Rates, release: Option<&Rates>) -> f64 {
        let (step, to) = match self.stage {
            Stage::Idle => {
                self.level = levels.start;
                return self.level;
            }
            Stage::Hold => {
                self.level = levels.rest;
                return self.level;
            }
            Stage::Attack => (rates.attack, levels.peak),
            Stage::Decay => (rates.decay, levels.rest),
            Stage::Release => (release.unwrap_or(rates).release, levels.start),
        };
        self.progress = step.aim + (self.progress - step.aim) * step.factor;
        // A segment is timed to land on 1.0 on its last step, but `exp`
        // rounds differently from one platform's maths library to the
        // next, so the last step can fall a few ulps short. The margin is
        // far below anything heard and keeps a segment's length the same
        // on every machine.
        if self.progress >= 1.0 - PROGRESS_SLACK {
            self.level = to;
            match self.stage {
                Stage::Attack => self.begin(Stage::Decay),
                Stage::Decay => self.stage = Stage::Hold,
                _ => self.stage = Stage::Idle,
            }
        } else {
            let from = *self.from.get_or_insert(levels.start);
            self.level = from + (to - from) * self.progress;
        }
        self.level
    }
}
