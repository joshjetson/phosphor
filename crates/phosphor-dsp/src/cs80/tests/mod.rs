//! The CS-80's tests, one file per concern, and the helpers they share.

mod assign;
mod bank;
mod control_rate;
mod curves;
mod filters;
mod envelopes;
mod levels_print;
mod library;
mod panel;
mod pictures;
mod render;
mod resting;
mod ring_chorus;
mod touch;
mod vco;

use phosphor_plugin::{MidiEvent, Plugin};

use super::*;

pub(super) const RATE: f64 = 48_000.0;
pub(super) const BLOCK: usize = 128;

/// A fresh instrument at the test rate on `params`.
pub(super) fn cs80(params: [f32; PARAM_COUNT]) -> Cs80 {
    let mut synth = Cs80::new();
    synth.init(RATE, BLOCK);
    synth.params = params;
    synth
}

/// A plain panel to measure on: the default patch with everything that
/// moves a sound on its own put still — no drift, no chorus, no touch.
pub(super) fn still() -> [f32; PARAM_COUNT] {
    let mut p = PARAM_DEFAULTS;
    p[P_DRIFT] = 0.0;
    p[P_CHORUS] = 0.0;
    for c in 0..CHANNELS {
        for offset in [C_INITIAL_BR, C_INITIAL_LV, C_AFTER_BR, C_AFTER_LV, C_IL, C_AL, C_PWM] {
            p[ch(c, offset)] = 0.0;
        }
    }
    p
}

/// A MIDI event at `seconds`.
pub(super) fn at(seconds: f64, status: u8, data1: u8, data2: u8) -> (usize, [u8; 3]) {
    ((seconds * RATE) as usize, [status, data1, data2])
}

/// `seconds` of the instrument playing `events`, as (left, right).
pub(super) fn render(synth: &mut Cs80, events: &[(usize, [u8; 3])], seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let frames = (seconds * RATE) as usize;
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    let mut start = 0;
    while start < frames {
        let len = BLOCK.min(frames - start);
        let block: Vec<MidiEvent> = events
            .iter()
            .filter(|(frame, _)| (start..start + len).contains(frame))
            .map(|&(frame, [status, data1, data2])| MidiEvent { sample_offset: (frame - start) as u32, status, data1, data2 })
            .collect();
        let (l, r) = (&mut left[start..start + len], &mut right[start..start + len]);
        synth.process(&[], &mut [l, r], &block);
        start += len;
    }
    (left, right)
}

/// One note held for `held` seconds of `seconds`, left channel.
pub(super) fn note(params: [f32; PARAM_COUNT], key: u8, velocity: u8, held: f64, seconds: f64) -> Vec<f32> {
    let mut synth = cs80(params);
    render(&mut synth, &[at(0.0, 0x90, key, velocity), at(held, 0x80, key, 0)], seconds).0
}
