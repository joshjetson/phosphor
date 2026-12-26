//! The ring modulator: one for the instrument (V [OM pp.17-18; ADJ p.19]).
//!
//! A balanced modulator — sum and difference, the input itself cancelled —
//! on the two channels' sum (E [GX p.31; SOS]), with its own oscillator
//! and an attack/decay envelope that pushes the oscillator's speed up and
//! lets it fall back. The envelope is mono and starts again only when a key
//! is struck with every key up (E [GX; SOS]). MODULATION is how much of the
//! ring's output replaces the dry sum.

use std::f64::consts::TAU;

use super::curves;
use super::env::{Env, Levels, Rates};
use super::panel::*;

/// The envelope's three targets: from nothing to full and back to nothing.
const AD: Levels = Levels { start: 0.0, peak: 1.0, rest: 0.0 };

/// The ring's levers, read once a block.
#[derive(Debug, Clone, Copy)]
pub(super) struct RingPanel {
    pub(super) amount: f64,
    speed_hz: f64,
    depth_octaves: f64,
    rates: Rates,
}

impl RingPanel {
    pub(super) fn read(p: &[f32; PARAM_COUNT], sr: f64) -> Self {
        let k = |index: usize| f64::from(p[index]);
        let decay = curves::fall_seconds(k(P_RING_DECAY));
        Self {
            amount: k(P_RING_MOD),
            speed_hz: curves::speed_hz(k(P_RING_SPEED), curves::FAST_TOP_HZ),
            depth_octaves: curves::RING_DEPTH_OCTAVES * k(P_RING_DEPTH),
            rates: Rates::new(curves::ring_attack_seconds(k(P_RING_ATTACK)), decay, decay, sr),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Ring {
    phase: f64,
    env: Env,
}

impl Ring {
    pub(super) const fn new() -> Self {
        Self { phase: 0.0, env: Env::new() }
    }

    /// A key struck with every key up: the speed envelope starts again.
    pub(super) fn trigger(&mut self) {
        self.env.gate_on();
    }

    /// One sample of the sum through the ring. Untouched when MODULATION is
    /// down, at the cost of the envelope's step alone; the envelope keeps
    /// running, so turning the ring up mid-note finds it where it would be.
    #[inline]
    pub(super) fn process(&mut self, x: f64, panel: &RingPanel, sr: f64) -> f64 {
        let env = self.env.tick(&AD, &panel.rates, None);
        if panel.amount <= 0.0 {
            return x;
        }
        let hz = panel.speed_hz * (panel.depth_octaves * env).exp2();
        self.phase = (self.phase + hz / sr).fract();
        let ring = x * (TAU * self.phase).sin();
        x + panel.amount * (ring - x)
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }
}
