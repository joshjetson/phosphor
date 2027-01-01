//! The wavetable synth, played: what it renders, its unison law, its
//! modulation, its filter, its voices, its bank and its pictures — and that
//! none of it allocates on the audio path.

mod bank;
mod curves;
mod filter;
mod labels;
mod modulation;
mod pictures;
mod presets;
mod realtime;
mod render;
mod resting;
mod routing;
mod sources;
mod switching;
mod unison;
mod voices;
mod warps;

use phosphor_plugin::{MidiEvent, Plugin};

use super::WavetableSynth;

pub(super) const SR: f64 = 48_000.0;
pub(super) const BLOCK: usize = 128;

pub(super) fn on(note: u8, velocity: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0x90, data1: note, data2: velocity }
}

pub(super) fn off(note: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0x80, data1: note, data2: 0 }
}

pub(super) fn cc(number: u8, value: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0xB0, data1: number, data2: value }
}

/// A synth at `SR`, its panel set by `panel` (index, knob), the tables its
/// selectors name delivered.
pub(super) fn synth(panel: &[(usize, f32)]) -> WavetableSynth {
    let mut synth = WavetableSynth::new();
    synth.init(SR, BLOCK);
    for &(index, value) in panel {
        synth.set_parameter(index, value);
    }
    synth.deliver_factory_tables();
    synth
}

/// `frames` of stereo, in blocks of `block`, each event placed in the block
/// its frame falls in.
pub(super) fn render_blocks(synth: &mut WavetableSynth, events: &[(usize, MidiEvent)], frames: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    let mut start = 0;
    while start < frames {
        let len = block.min(frames - start);
        let in_block: Vec<MidiEvent> = events
            .iter()
            .filter(|(at, _)| (start..start + len).contains(at))
            .map(|&(at, e)| MidiEvent { sample_offset: (at - start) as u32, ..e })
            .collect();
        let (l, r) = (&mut left[start..start + len], &mut right[start..start + len]);
        let mut outs: [&mut [f32]; 2] = [l, r];
        synth.process(&[], &mut outs, &in_block);
        start += len;
    }
    (left, right)
}

/// `frames` of stereo in blocks of [`BLOCK`].
pub(super) fn render(synth: &mut WavetableSynth, events: &[(usize, MidiEvent)], frames: usize) -> (Vec<f32>, Vec<f32>) {
    render_blocks(synth, events, frames, BLOCK)
}

/// `seconds` in frames at [`SR`].
pub(super) fn frames(seconds: f64) -> usize {
    (seconds * SR) as usize
}

/// The largest move from one sample to the next: what a step shows as.
pub(super) fn steepest(x: &[f32]) -> f32 {
    x.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0, f32::max)
}
