//! The vocoder's tests, each file one question: does the engine do what
//! the plan measured ([`engine`]), is every word heard ([`words`]), does it
//! keep the house's rules ([`rules`]), and what it costs ([`cost`]).

mod cost;
mod engine;
mod level;
mod rules;
mod sounds;
mod speech;
mod words;

use super::*;
use crate::blit::BlitOsc;

pub(super) const FS: f64 = 48_000.0;

/// A vocoder at the factory settings with `edits` made, its glides landed.
pub(super) fn vocoder(edits: &[(usize, f32)]) -> Vocoder {
    let mut v = Vocoder::new(FS);
    for &(index, value) in edits {
        v.set_param_natural(index, value);
    }
    v.snap();
    v.reset();
    v
}

/// `voice` vocoding `carrier`, the voice as the slot's key and the carrier
/// as the strip's own sound, in blocks of `block`: the left and right out.
pub(super) fn run(v: &mut Vocoder, voice: &[f32], carrier: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
    let frames = voice.len().min(carrier.len());
    let (mut out_l, mut out_r) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    let mut at = 0;
    while at < frames {
        let n = block.min(frames - at);
        let mut l = carrier[at..at + n].to_vec();
        let mut r = l.clone();
        let key = &voice[at..at + n];
        v.process(&mut l, &mut r, Some((key, key)));
        out_l.extend_from_slice(&l);
        out_r.extend_from_slice(&r);
        at += n;
    }
    (out_l, out_r)
}

/// The two channels summed to mono.
pub(super) fn mono((l, r): (Vec<f32>, Vec<f32>)) -> Vec<f32> {
    l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect()
}

/// A band-limited saw chord on `notes` (MIDI), each at `amplitude`.
pub(super) fn saw_chord(notes: &[f64], amplitude: f64, frames: usize) -> Vec<f32> {
    let mut oscillators: Vec<BlitOsc> = notes.iter().map(|_| BlitOsc::new(FS)).collect();
    (0..frames)
        .map(|_| {
            let mut sum = 0.0;
            for (osc, &note) in oscillators.iter_mut().zip(notes) {
                sum += osc.tick(carrier::note_hz(note)).0;
            }
            (amplitude * sum) as f32
        })
        .collect()
}

/// A sine at `hz` and `amplitude`.
pub(super) fn sine(hz: f64, amplitude: f64, frames: usize) -> Vec<f32> {
    (0..frames).map(|n| (amplitude * (std::f64::consts::TAU * hz * n as f64 / FS).sin()) as f32).collect()
}

/// RMS in dBFS.
pub(super) fn rms_db(x: &[f32]) -> f64 {
    20.0 * crate::testkit::rms(x).max(1e-12).log10()
}
