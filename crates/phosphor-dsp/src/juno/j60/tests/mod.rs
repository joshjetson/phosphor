//! The Juno-60's tests, by subject, and the helpers they share.

use super::*;

mod bender;
mod chorus;
mod dco;
mod envelope;
mod filter;
mod guard;
mod lfo;
mod panel;
mod pictures;
mod render;

fn note_on(note: u8, vel: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0x90, data1: note, data2: vel }
}
fn note_off(note: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0x80, data1: note, data2: 0 }
}
fn cc(cc_num: u8, val: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0xB0, data1: cc_num, data2: val }
}

fn process_buffers(synth: &mut Juno60Synth, events: &[MidiEvent], count: usize) -> Vec<f32> {
    let mut all = Vec::new();
    let mut out = vec![0.0f32; 64];
    synth.process(&[], &mut [&mut out], events);
    all.extend_from_slice(&out);
    for _ in 1..count {
        out.fill(0.0);
        synth.process(&[], &mut [&mut out], &[]);
        all.extend_from_slice(&out);
    }
    all
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().map(|v| v.abs()).fold(0.0f32, f32::max)
}
