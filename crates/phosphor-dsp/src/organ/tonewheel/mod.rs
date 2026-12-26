//! The tone generator: 91 wheels turning all the time, whether a key is down
//! or not, each one's signal read every sample.
//!
//! The wheels are phase-locked through their gears, as on the real
//! generator. Twelve shaft phases advance, one per gear; a wheel's phase is
//! its gear's phase times its teeth, plus the angle it was mounted at. So
//! every frequency is exact by construction, two wheels on one gear keep the
//! same phase relation for ever, and tuning the organ — which on the
//! instrument is the motor's speed — scales the twelve shaft speeds and
//! nothing else.
//!
//! Each wheel also picks up a faint copy of the wheel that shares its
//! compartment, four octaves away ([`gears::bin_partner`]): the leakage that
//! is part of the sound of every real generator.
//!
//! Cost per sample is fixed: twelve additions, then for each of 91 wheels a
//! multiply-add, a fractional part and an interpolated table read, then 91
//! multiply-adds for the leakage. Keys held change none of it.

pub(crate) mod gears;
mod shapes;

use gears::{bin_partner, gear_hz, gear_of, teeth_of, GEARS, MANUAL_FIRST, WHEELS};
use shapes::Cycle;

use crate::noise::white_noise;

/// Every wheel's signal this sample, indexed by wheel number: slot 0 is no
/// wheel and stays silent, so wheel `n` is `wheels[n]` as the service manual
/// numbers it.
pub(crate) type Wheels = [f32; WHEELS + 1];

pub(crate) struct ToneGenerator {
    /// Each gear's shaft position, in turns, 0 ≤ phase < 1.
    gear_phase: [f64; GEARS],
    /// How far each gear's shaft turns in a sample.
    gear_step: [f64; GEARS],
    /// Each wheel's gear and teeth, and the angle it was mounted at.
    gear: [usize; WHEELS + 1],
    teeth: [f64; WHEELS + 1],
    mounted: [f64; WHEELS + 1],
    /// Each wheel's bin partner (itself where it has none) and how much of
    /// the partner it picks up (zero where it has none).
    partner: [usize; WHEELS + 1],
    leak: [f32; WHEELS + 1],
    sine: Box<Cycle>,
    complex: Box<Cycle>,
    /// This sample's wheel positions, in turns, and their signals before
    /// and after leakage.
    phase: [f64; WHEELS + 1],
    raw: Wheels,
    out: Wheels,
}

impl ToneGenerator {
    pub(crate) fn new() -> Self {
        let mut generator = Self {
            gear_phase: [0.0; GEARS],
            gear_step: [0.0; GEARS],
            gear: [0; WHEELS + 1],
            teeth: [0.0; WHEELS + 1],
            mounted: [0.0; WHEELS + 1],
            partner: std::array::from_fn(|n| n),
            leak: [0.0; WHEELS + 1],
            sine: shapes::sine(),
            complex: shapes::complex(),
            phase: [0.0; WHEELS + 1],
            raw: [0.0; WHEELS + 1],
            out: [0.0; WHEELS + 1],
        };
        for n in 1..=WHEELS {
            generator.gear[n] = gear_of(n);
            generator.teeth[n] = f64::from(teeth_of(n));
            // Where on its shaft each wheel was fixed: arbitrary on the
            // instrument, fixed here by a seed so every render is the same.
            generator.mounted[n] = 0.5 * (white_noise(0x7ee1_0000 + n as u64) + 1.0);
            generator.partner[n] = bin_partner(n).unwrap_or(n);
        }
        generator
    }

    /// Run the shafts for `sample_rate`, `tune` times the 60 Hz organ's
    /// speed.
    pub(crate) fn set_speed(&mut self, sample_rate: f64, tune: f64) {
        for (step, g) in self.gear_step.iter_mut().zip(0..) {
            *step = gear_hz(g) * tune / sample_rate;
        }
    }

    /// How much of its bin partner each wheel picks up, as a gain.
    pub(crate) fn set_leakage(&mut self, gain: f32) {
        for n in 1..=WHEELS {
            self.leak[n] = if self.partner[n] == n { 0.0 } else { gain };
        }
    }

    /// Back to the moment the motor started: every render from here is the
    /// same render.
    pub(crate) fn reset(&mut self) {
        self.gear_phase = [0.0; GEARS];
    }

    /// Turn the generator one sample and read every wheel.
    #[inline]
    pub(crate) fn tick(&mut self) -> &Wheels {
        for (phase, step) in self.gear_phase.iter_mut().zip(&self.gear_step) {
            *phase += step;
            if *phase >= 1.0 {
                *phase -= 1.0;
            }
        }
        for n in 1..=WHEELS {
            let turns = self.teeth[n].mul_add(self.gear_phase[self.gear[n]], self.mounted[n]);
            self.phase[n] = turns - turns.floor();
        }
        for n in 1..MANUAL_FIRST {
            self.raw[n] = shapes::read(&self.complex, self.phase[n]);
        }
        for n in MANUAL_FIRST..=WHEELS {
            self.raw[n] = shapes::read(&self.sine, self.phase[n]);
        }
        for n in 1..=WHEELS {
            self.out[n] = self.leak[n].mul_add(self.raw[self.partner[n]], self.raw[n]);
        }
        &self.out
    }
}
