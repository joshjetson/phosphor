//! What stands in a slot whose instrument or effect cannot be made: a
//! plugin that is not installed, would not load, or crashed last time, and
//! a name a newer Phosphor wrote.
//!
//! The rule is the one missing samples already follow: the thing keeps its
//! place. A track whose synth is missing is still a track — its clips, its
//! mix and the plugin's saved state all stay, and saving the song writes
//! them back exactly — it just makes no sound. An effect that is missing
//! passes the audio through untouched, so the rest of the chain is heard
//! as it would be with that slot bypassed.
//!
//! The stand-ins hold nothing. Everything worth keeping is in the mirror —
//! the track's `synth_params` and plugin slot, the effect's `params` — which
//! is what a session is written from; the engine's copy only has to keep
//! the slot's position so the slots after it line up.

use phosphor_core::fx::{Effect, FxContext, FxParamInfo};
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

/// The name both stand-ins answer to. The session names the slot through
/// its mirror, never through this.
pub const NAME: &str = "missing";

/// A silent instrument.
#[derive(Debug, Default)]
pub struct MissingInstrument;

impl Plugin for MissingInstrument {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: NAME.to_string(),
            version: String::new(),
            author: String::new(),
            category: PluginCategory::Instrument,
        }
    }

    fn init(&mut self, _sample_rate: f64, _max_buffer_size: usize) {}

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], _midi: &[MidiEvent]) {
        for channel in outputs.iter_mut() {
            channel.fill(0.0);
        }
    }

    fn parameter_count(&self) -> usize {
        0
    }

    fn parameter_info(&self, _index: usize) -> Option<ParameterInfo> {
        None
    }

    fn get_parameter(&self, _index: usize) -> f32 {
        0.0
    }

    fn set_parameter(&mut self, _index: usize, _value: f32) {}

    fn reset(&mut self) {}
}

/// An effect that leaves the audio as it found it.
#[derive(Debug, Default)]
pub struct MissingEffect;

impl Effect for MissingEffect {
    fn name(&self) -> &'static str {
        NAME
    }

    fn init(&mut self, _sample_rate: f64, _max_buffer_size: usize) {}

    fn process(&mut self, _left: &mut [f32], _right: &mut [f32], _ctx: &FxContext<'_>) {}

    fn reset(&mut self) {}

    fn parameter_count(&self) -> usize {
        0
    }

    fn parameter_info(&self, _index: usize) -> Option<FxParamInfo> {
        None
    }

    fn get_parameter(&self, _index: usize) -> f32 {
        0.0
    }

    fn set_parameter(&mut self, _index: usize, _value: f32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_instrument_is_silent_whatever_it_is_played() {
        let mut synth = MissingInstrument;
        let mut left = [0.5f32; 8];
        let mut right = [0.5f32; 8];
        let note = MidiEvent { sample_offset: 0, status: 0x90, data1: 60, data2: 100 };
        synth.process(&[], &mut [&mut left, &mut right], &[note]);
        assert!(left.iter().chain(&right).all(|&s| s == 0.0));
    }

    #[test]
    fn a_missing_effect_passes_the_audio_through() {
        let mut fx = MissingEffect;
        let mut left = [0.25f32, -0.5, 1.0];
        let mut right = [0.1f32, 0.2, 0.3];
        fx.process(&mut left, &mut right, &FxContext::bare(48_000.0));
        assert_eq!(left, [0.25, -0.5, 1.0]);
        assert_eq!(right, [0.1, 0.2, 0.3]);
    }
}
