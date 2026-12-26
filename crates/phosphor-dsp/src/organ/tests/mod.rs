//! The organ's tests, one file per part, and what they share.

mod bank;
mod click;
mod keys;
mod leslie;
mod manuals;
mod percussion;
mod preamp;
mod scanner;
mod tonewheel;

use phosphor_plugin::{MidiEvent, Plugin};

use super::{B3Organ, PARAM_COUNT, P_LEAKAGE, P_LEVEL, P_ROTOR};

/// The rate every test renders at.
pub(super) const RATE: f64 = 48_000.0;

/// The block the tests render in, and the one the engine defaults to.
const BLOCK: usize = 128;

/// A note-on or note-off, `(frame, status, note, velocity)`.
pub(super) type Event = (usize, u8, u8, u8);

/// An organ at `RATE` on `params`, its leakage off so a wheel is only itself
/// and its Leslie bypassed — a plain wire — so what is measured is the
/// organ; the Leslie's own tests turn it back on.
pub(super) fn organ_with(params: [f32; PARAM_COUNT]) -> B3Organ {
    let mut organ = B3Organ::new();
    organ.init(RATE, BLOCK);
    for (index, value) in params.iter().enumerate() {
        organ.set_parameter(index, *value);
    }
    organ.set_parameter(P_LEAKAGE, 0.0);
    organ.set_parameter(P_ROTOR, 1.0);
    // Ten decibels down, so a chord stays under the output's saturator and
    // what is measured is the organ, not the bounding stage.
    organ.set_parameter(P_LEVEL, 0.0);
    // Settled on that panel, as a session loads, rather than fading the
    // cabinet out over the first notes as a player's switch would.
    organ.settle();
    organ
}

/// Render `frames` of the left channel, in blocks, with `events` at their
/// frames.
pub(super) fn render(organ: &mut B3Organ, events: &[Event], frames: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames);
    let (mut left, mut right) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    let mut start = 0;
    while start < frames {
        let len = BLOCK.min(frames - start);
        let block: Vec<MidiEvent> = events
            .iter()
            .filter(|(at, ..)| (start..start + len).contains(at))
            .map(|&(at, status, data1, data2)| MidiEvent { sample_offset: (at - start) as u32, status, data1, data2 })
            .collect();
        let mut outputs: [&mut [f32]; 2] = [&mut left[..len], &mut right[..len]];
        organ.process(&[], &mut outputs, &block);
        out.extend_from_slice(&left[..len]);
        start += len;
    }
    out
}

/// A key held from the start, on channel 1.
pub(super) fn held(note: u8) -> Event {
    (0, 0x90, note, 100)
}

pub(super) fn ms(milliseconds: f64) -> usize {
    (milliseconds * RATE / 1000.0) as usize
}

/// The energy above about 4 kHz: four one-pole high-passes in a row, so a
/// tone a decade below is 80 dB down and what is summed is a click or a
/// step, not the organ.
pub(super) fn treble_energy(x: &[f32]) -> f64 {
    energy_above(x, 4_000.0)
}

/// The energy above `hz`, by the same four high-passes.
pub(super) fn energy_above(x: &[f32], hz: f64) -> f64 {
    let a = crate::filter::OnePole::coefficient(hz, RATE);
    let mut stages = [crate::filter::OnePole::default(); 4];
    x.iter()
        .map(|&v| stages.iter_mut().fold(f64::from(v), |signal, stage| stage.high(signal, a)))
        .map(|high| high * high)
        .sum()
}
