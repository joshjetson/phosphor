//! The band levels: each analysis band's envelope, followed, gated and
//! held.
//!
//! The envelope is the length of the band's quadrature pair — no ripple
//! to smooth — so the follower is only the shape of the voice in time: a
//! one-pole that rises at `attack` and falls at `releas`. A closed voice
//! gate makes every target zero; `hold` freezes the levels where they were,
//! crossfading to the frozen copy over 15 ms so neither engaging nor
//! letting go steps.

use super::params::MAX_BANDS;

/// How long the hold takes to engage or let go, seconds.
pub(super) const HOLD_FADE_S: f64 = 0.015;

/// A one-pole's coefficient for a time constant of `seconds` at `fs`.
#[must_use]
pub(super) fn one_pole(seconds: f64, fs: f64) -> f32 {
    if seconds <= 0.0 {
        return 1.0;
    }
    (1.0 - (-1.0 / (seconds * fs)).exp()) as f32
}

/// Every band's level.
#[derive(Debug, Clone)]
pub(super) struct Followers {
    env: [f32; MAX_BANDS],
    held: [f32; MAX_BANDS],
    /// How far the hold is in, 0 following to 1 held.
    hold: f32,
    /// A hold that took nothing — engaged on silence, or switched on
    /// across a stop or a reload — still catching the next sound.
    catching: bool,
}

/// What a band level under counts as nothing to hold.
const NOTHING: f32 = 1.0e-6;

impl Followers {
    pub(super) fn new() -> Self {
        Self { env: [0.0; MAX_BANDS], held: [0.0; MAX_BANDS], hold: 0.0, catching: false }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

    /// One sample: each band's envelope `√(I² + Q²)`, times the voice
    /// gate's `gate`, followed at `rise` and `fall`.
    #[inline]
    pub(super) fn run(&mut self, i: &[f32; MAX_BANDS], q: &[f32; MAX_BANDS], gate: f32, (rise, fall): (f32, f32), lanes: usize) {
        for ((env, i), q) in self.env[..lanes].iter_mut().zip(&i[..lanes]).zip(&q[..lanes]) {
            let target = (i * i + q * q).sqrt() * gate;
            let c = if target > *env { rise } else { fall };
            *env += c * (target - *env);
        }
    }

    /// Move the hold `step` towards `on`, taking a copy of the levels the
    /// moment it starts to engage from fully let go — so engaging again
    /// while it is still letting go keeps the copy it had, and never steps.
    ///
    /// A copy of nothing — the hold switched on in a silence, or kept on
    /// across a stop, a panic or a reload, which clear the levels — would
    /// hold silence for good. Such a hold catches the next sound instead:
    /// each band keeps the loudest it reaches, until the loudest band has
    /// fallen to half its peak, the first syllable held whole. Bounded work
    /// a band, and only while catching.
    #[inline]
    pub(super) fn steer_hold(&mut self, on: bool, step: f32) {
        if on && self.hold == 0.0 {
            self.held = self.env;
            self.catching = self.held.iter().all(|&l| l < NOTHING);
        }
        if on && self.catching {
            let (mut held_top, mut env_top) = (0.0f32, 0.0f32);
            for (held, &env) in self.held.iter_mut().zip(&self.env) {
                *held = held.max(env);
                held_top = held_top.max(*held);
                env_top = env_top.max(env);
            }
            self.catching = held_top < NOTHING || env_top > 0.5 * held_top;
        }
        if !on {
            self.catching = false;
        }
        self.hold = if on { (self.hold + step).min(1.0) } else { (self.hold - step).max(0.0) };
    }

    /// The levels heard: following, held, or between the two.
    #[inline]
    pub(super) fn levels(&self, out: &mut [f32; MAX_BANDS], lanes: usize) {
        if self.hold == 0.0 {
            out[..lanes].copy_from_slice(&self.env[..lanes]);
            return;
        }
        let h = self.hold;
        for ((o, e), k) in out[..lanes].iter_mut().zip(&self.env[..lanes]).zip(&self.held[..lanes]) {
            *o = e + h * (k - e);
        }
    }

    /// Whether the hold is in, and whether what it holds is nothing.
    pub(super) fn holding(&self) -> (bool, bool) {
        (self.hold > 0.0, self.held.iter().all(|&l| l < NOTHING))
    }

    /// Whether every level, followed and held, is below `floor`.
    pub(super) fn below(&self, floor: f32) -> bool {
        self.env.iter().all(|&e| e < floor) && (self.hold == 0.0 || self.held.iter().all(|&e| e < floor))
    }

    /// Zero the levels decayed below `floor`.
    pub(super) fn flush_below(&mut self, floor: f32) {
        for env in &mut self.env {
            if *env < floor {
                *env = 0.0;
            }
        }
    }
}
