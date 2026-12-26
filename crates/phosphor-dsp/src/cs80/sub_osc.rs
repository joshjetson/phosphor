//! The sub oscillator: the instrument's one LFO (V [OM pp.13-14; SM 01]),
//! its five functions, and its depth levers to the VCOs, the filters and
//! the VCAs of every voice.
//!
//! It has no sample-and-hold and no delay (those are emulations' additions).
//! NOISE is a fresh random level every control tick, which SPEED does not
//! touch (V). EXT is left out: a track has no second input to give it.

use crate::noise::Noise;
use crate::synth::Wave;

/// The four periodic functions in the switch's order; the fifth is noise.
/// The picture draws them from this same list.
pub(super) const WAVES: [Wave; 4] = [Wave::Sine, Wave::SawDown, Wave::SawUp, Wave::Square];

#[derive(Debug, Clone)]
pub(super) struct SubOsc {
    phase: f64,
    noise: Noise,
}

impl SubOsc {
    pub(super) fn new() -> Self {
        Self { phase: 0.0, noise: Noise::new(0x5AB0_5C11) }
    }

    /// One control tick of `seconds` at `hz`: the level, −1..1, for
    /// function `function` (the panel's switch position).
    pub(super) fn tick(&mut self, function: usize, hz: f64, seconds: f64) -> f64 {
        self.phase = (self.phase + hz * seconds).fract();
        match WAVES.get(function) {
            Some(wave) => wave.at(self.phase, 0),
            None => self.noise.tick(),
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }
}
