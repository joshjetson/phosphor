//! Resting: with nothing sounding the sampler is not run, and sounds the
//! same to the bit for it — after a hit, an audition and a phrase played
//! through a child, whether that child rests with it or not.

use std::sync::Arc;

use phosphor_plugin::sample::{PadConfig, PadLayer, PadPhrase, PhraseEvent, PreviewLayer, PreviewMode};
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginInfo};

use super::tests::{sine_pcm, SR};
use super::{Sampler, PAD_BASE_NOTE, P_LEVEL};
use crate::rest_check::{frames, note, rests_alike, Step, MAX_BLOCK};
use crate::rhodes::RhodesPiano;

/// The pad that plays a sample, and the one that plays a phrase.
const HIT: u8 = 60;
const PHRASE: u8 = 62;

/// A child that never says it is at rest: the sampler has to keep running
/// it until it is over, and rest only then.
struct Restless(RhodesPiano);

impl Plugin for Restless {
    fn info(&self) -> PluginInfo {
        self.0.info()
    }
    fn init(&mut self, sample_rate: f64, max_buffer_size: usize) {
        self.0.init(sample_rate, max_buffer_size);
    }
    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        self.0.process(inputs, outputs, midi_events);
    }
    fn parameter_count(&self) -> usize {
        self.0.parameter_count()
    }
    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        self.0.parameter_info(index)
    }
    fn get_parameter(&self, index: usize) -> f32 {
        self.0.get_parameter(index)
    }
    fn set_parameter(&mut self, index: usize, value: f32) {
        self.0.set_parameter(index, value);
    }
    fn reset(&mut self) {
        self.0.reset();
    }
}

fn layer() -> PadLayer {
    PadLayer::from_pcm(sine_pcm(0.5, frames(0.1, SR)))
}

/// A sampler with a sample on one pad and, played through `child`, a
/// phrase holding a note for a fifth of a second on another.
fn sampler(child: Box<dyn Plugin>) -> Sampler {
    let mut s = Sampler::new();
    s.init(SR, MAX_BLOCK);
    s.set_sampler_pad(HIT - PAD_BASE_NOTE, &PadConfig::for_key(HIT), &[layer()]);
    let mut child = child;
    child.init(SR, MAX_BLOCK);
    s.set_sampler_child(Some(child));
    let held = frames(0.2, SR) as u64;
    let events = vec![
        PhraseEvent { frame: 0, status: 0x90, data1: 64, data2: 100 },
        PhraseEvent { frame: held, status: 0x80, data1: 64, data2: 0 },
    ];
    s.set_sampler_pad(PHRASE - PAD_BASE_NOTE, &PadConfig::for_key(PHRASE), &[]);
    s.set_sampler_phrases(PHRASE - PAD_BASE_NOTE, &[PadPhrase::from_events(Arc::from(events), held + 1)]);
    s
}

/// A hit, an audition, a phrase, a knob turned in the silence and a hit
/// struck in the middle of a block: how many frames rested.
fn played(child: fn() -> Box<dyn Plugin>) -> usize {
    let audition = |p: &mut dyn Plugin| {
        p.set_sampler_preview(Some(&PreviewLayer { config: PadConfig::for_key(HIT), layer: layer(), mode: PreviewMode::Once }));
    };
    let louder = |p: &mut dyn Plugin| p.set_parameter(P_LEVEL, 1.0);
    rests_alike(
        &mut sampler(child()),
        &mut sampler(child()),
        &[
            Step::Play(frames(0.2, SR), vec![note(true, HIT, 17)]),
            Step::Play(frames(1.5, SR), vec![]),
            Step::Touch(&audition),
            Step::Play(frames(1.5, SR), vec![]),
            Step::Play(frames(2.0, SR), vec![note(true, PHRASE, 40)]),
            Step::Touch(&louder),
            Step::Play(frames(0.3, SR), vec![]),
            Step::Play(frames(1.0, SR), vec![note(true, HIT, 250)]),
        ],
    )
}

#[test]
fn the_sampler_rests_after_its_hits_its_audition_and_its_phrases() {
    let with_resting_child = played(|| Box::new(RhodesPiano::new()));
    let with_restless_child = played(|| Box::new(Restless(RhodesPiano::new())));
    assert!(with_restless_child > 0, "the sampler never rested");
    // A child that rests lets the sampler rest while the child is still
    // being rendered, before it is over.
    assert!(
        with_resting_child > with_restless_child,
        "a resting child rested {with_resting_child} frames, a restless one {with_restless_child}"
    );
}
