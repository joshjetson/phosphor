//! No slice clicks: every edge, start and end, of a chop of held chords —
//! the hardest case, every cut in the middle of sustained tones — played
//! through the sampler engine as the app ships the pads.
//!
//! A click is a corner in the waveform: the second difference of the
//! output spikes where a hard cut jumps from silence to the middle of a
//! wave. Each slice's edges are compared with its own body: the edges'
//! sharpest corner may not be sharper than the music's own.

use std::path::PathBuf;
use std::sync::Arc;

use super::land::{land, Feel};
use super::plan::{ChopMode, ChopPlan};
use super::testkit::{self, chords, Voicing};
use super::Band;
use crate::sampler::{LayerState, SamplerState};

const RATE: f32 = 48_000.0;

/// The sharpest corner in `out[from..to]`: its largest second difference.
fn sharpest(out: &[f32], from: usize, to: usize) -> f32 {
    (from.max(1)..to.min(out.len() - 1)).map(|n| (out[n + 1] - 2.0 * out[n] + out[n - 1]).abs()).fold(0.0, f32::max)
}

/// Chop the legato progression `mode`'s way, land it, and play each key
/// alone: the sharpest corner at its two edges against the sharpest in
/// its body, worst over every slice.
fn worst_edge(mode: ChopMode) -> f32 {
    let pcm = Arc::new(chords(RATE, Voicing::Legato).0);
    let mut plan = ChopPlan::new(LayerState::from_wav(PathBuf::from("pads.wav"), Arc::clone(&pcm))).unwrap();
    plan.mode = mode;
    plan.band = Band::Pitch;
    plan.slices = 11;
    plan.redetect();
    let slices = plan.slices();
    assert!(slices.len() > 5, "{mode:?} cut {} slices", slices.len());
    let mut state = SamplerState::new();
    let first = SamplerState::pad_of_note(36).unwrap();
    let src = LayerState::from_wav(PathBuf::from("pads.wav"), Arc::clone(&pcm));
    let landing = land(&mut state, &src, &slices, first, Feel::Break).unwrap();
    let mut engine = testkit::engine_for(&state, landing.first..landing.first + landing.count, RATE);
    let edge = (RATE * 0.003) as usize;
    let mut worst = 0.0f32;
    for (key, &(start, end)) in slices.iter().enumerate() {
        let length = (end - start) as usize;
        if length < 4 * edge {
            continue;
        }
        // A beat of silence after, for the engine's end fade to finish.
        let out = testkit::play(&mut engine, &[(0, SamplerState::note_of_pad(first + key))], length + 4_800);
        let body = sharpest(&out, edge, length - edge).max(1e-6);
        let edges = sharpest(&out, 0, edge).max(sharpest(&out, length - edge, length + edge));
        worst = worst.max(edges / body);
    }
    worst
}

/// Cut where the chords change, and cut blind into equal pieces wherever
/// the waves happen to be: neither edge is sharper than the music.
#[test]
fn no_slice_edge_is_sharper_than_the_music() {
    for mode in [ChopMode::Transient, ChopMode::Equal] {
        let worst = worst_edge(mode);
        eprintln!("{mode:?}: the sharpest edge is {worst:.2} of the sharpest body");
        assert!(worst <= 1.0, "{mode:?}: an edge clicks, {worst:.2} times the music's sharpest corner");
    }
}
