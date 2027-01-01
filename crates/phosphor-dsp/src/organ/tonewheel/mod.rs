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
//! is part of the sound of every real generator, less what the tuned filter
//! on each of the upper wheels takes off it ([`tuned_filter`]).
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

/// The first wheel with a tuned filter on its output. From wheel 44 up each
/// generator feeds the busbars through a filter resonant at the wheel's own
/// frequency — a tuned transformer on 44-48, a transformer and capacitor on
/// 49-91 — that "emphasizes the fundamental and suppresses harmonics"
/// (V: service manual); below 44 a resistance wire shunts the generator
/// and nothing is tuned.
const TUNED_FIRST: usize = 44;

/// How sharp those filters are (E: the manual gives the parts, not the
/// response; two is a coil-and-capacitor's modest Q, taking a wheel's own
/// second harmonic down 10 dB).
const TUNED_Q: f64 = 2.0;

/// What wheel `n`'s tuned filter leaves of its bin partner `partner`, as a
/// gain: one where the wheel has no filter.
///
/// This is why the leakage that is heard is a faint tone four octaves *up*.
/// A low wheel, untuned, passes the whistle of the high wheel in its bin;
/// a high wheel's filter, tuned four octaves above its partner, all but
/// stops the hum it picks up — and the top seven, which pair with wheels 42
/// to 48 at twelve times their frequency, have filters on both sides of the
/// pair. Without this, every C played with the 5⅓′ bar out carried wheel
/// 87's D at 4.7 kHz, a tritone off the note, as loud as any leak.
///
/// The pair turn on one gear, so their frequencies stand as their teeth.
fn tuned_filter(n: usize, partner: usize) -> f32 {
    if n < TUNED_FIRST {
        return 1.0;
    }
    let ratio = f64::from(gears::teeth_of(partner)) / f64::from(gears::teeth_of(n));
    let detune = TUNED_Q * (ratio - 1.0 / ratio);
    (1.0 / (1.0 + detune * detune).sqrt()) as f32
}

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

    /// How much of its bin partner each wheel picks up, as a gain: `gain`
    /// as it leaks into the pickup, less what the wheel's tuned filter
    /// takes off it on the way out.
    pub(crate) fn set_leakage(&mut self, gain: f32) {
        for n in 1..=WHEELS {
            let partner = self.partner[n];
            self.leak[n] = if partner == n { 0.0 } else { gain * tuned_filter(n, partner) };
        }
    }

    /// Back to the moment the motor started: every render from here is the
    /// same render.
    pub(crate) fn reset(&mut self) {
        self.gear_phase = [0.0; GEARS];
    }

    /// Turn the shafts one sample. Every wheel's place is read off them.
    #[inline]
    fn turn(&mut self) {
        for (phase, step) in self.gear_phase.iter_mut().zip(&self.gear_step) {
            *phase += step;
            if *phase >= 1.0 {
                *phase -= 1.0;
            }
        }
    }

    /// Turn the shafts `frames` samples without reading a wheel: the motor
    /// runs while nothing is played, exactly as it runs under [`Self::tick`],
    /// so the next key finds every wheel where it would have been.
    pub(crate) fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.turn();
        }
    }

    /// Turn the generator one sample and read every wheel.
    #[inline]
    pub(crate) fn tick(&mut self) -> &Wheels {
        self.turn();
        for n in 1..=WHEELS {
            let turns = self.teeth[n] * self.gear_phase[self.gear[n]] + self.mounted[n];
            self.phase[n] = turns - turns.floor();
        }
        for n in 1..MANUAL_FIRST {
            self.raw[n] = shapes::read(&self.complex, self.phase[n]);
        }
        for n in MANUAL_FIRST..=WHEELS {
            self.raw[n] = shapes::read(&self.sine, self.phase[n]);
        }
        for n in 1..=WHEELS {
            self.out[n] = self.raw[n] + self.leak[n] * self.raw[self.partner[n]];
        }
        &self.out
    }
}
