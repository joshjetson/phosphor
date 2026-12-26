//! A note on the Init patch: pitched where it should be, silent when it
//! should be, the same every time and however it is cut into blocks.

use super::{frames, off, on, render, render_blocks, synth, SR};
use crate::testkit::{crossing_hz, peak, rms};
use crate::wavetable::curves::note_hz;
use crate::wavetable::panel::{osc, osc_param, OCTAVES};
use crate::wavetable::tests::BLOCK;

#[test]
fn a_note_sounds_at_its_pitch_and_stops() {
    let mut s = synth(&[]);
    let (left, right) = render(&mut s, &[(0, on(69, 100, 0)), (frames(0.5), off(69, 0))], frames(0.8));
    let held = &left[frames(0.1)..frames(0.45)];
    assert!(rms(held) > 0.005, "the note is all but silent: {}", rms(held));
    let hz = crossing_hz(held, SR);
    assert!((hz - 440.0).abs() < 0.05, "A4 played at {hz} Hz");
    // Released for 15 ms; well after, nothing.
    assert_eq!(peak(&left[frames(0.6)..]), 0.0, "the release left a tail");
    assert_eq!(left[frames(0.1)..frames(0.45)], right[frames(0.1)..frames(0.45)], "one voice of unison centred is mono");
}

#[test]
fn the_octave_and_semitone_selectors_move_the_pitch() {
    let mut s = synth(&[(osc_param(0, osc::OCT), crate::switch::knob_for(4, OCTAVES)), (osc_param(0, osc::SEMI), crate::switch::knob_for(19, 25))]);
    let (left, _) = render(&mut s, &[(0, on(57, 100, 0))], frames(0.3));
    let hz = crossing_hz(&left[frames(0.05)..], SR);
    let want = note_hz(57.0 + 12.0 + 7.0);
    assert!((hz / want - 1.0).abs() < 1e-4, "{hz} against {want}");
}

/// Two renders of the same notes are the same to the bit, and so is one cut
/// into blocks of a different size: the ticks are the instrument's own.
#[test]
fn renders_repeat_whatever_the_block_size() {
    let events = [(100, on(60, 90, 0)), (3_000, on(64, 70, 0)), (9_000, off(60, 0)), (20_000, off(64, 0))];
    let render_with = |block: usize| {
        let mut s = synth(&[]);
        render_blocks(&mut s, &events, 30_000, block)
    };
    let reference = render_with(BLOCK);
    assert_eq!(reference, render_with(BLOCK), "two renders differ");
    for block in [1, 37, 64, 512] {
        assert_eq!(reference, render_with(block), "a render in blocks of {block} differs");
    }
}
