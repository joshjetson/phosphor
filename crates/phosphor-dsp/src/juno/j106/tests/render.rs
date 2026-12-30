//! The instrument played: what comes out of `Juno106Synth`.

use phosphor_plugin::{MidiEvent, Plugin};

use crate::switch::knob_for;

use super::super::*;

pub(super) const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;

pub(super) fn note_on(note: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0x90, data1: note, data2: 100 }
}

pub(super) fn synth(edits: &[(usize, f32)]) -> Juno106Synth {
    let mut s = Juno106Synth::new();
    s.init(RATE, BLOCK);
    for &(index, value) in edits {
        s.set_parameter(index, value);
    }
    s
}

/// `seconds` of the left channel, with `events` in the first block.
pub(super) fn render(s: &mut Juno106Synth, events: &[MidiEvent], seconds: f64) -> Vec<f32> {
    let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut out = Vec::new();
    let blocks = (seconds * RATE) as usize / BLOCK;
    for block in 0..blocks {
        let events = if block == 0 { events } else { &[] };
        s.process(&[], &mut [&mut left, &mut right], events);
        out.extend_from_slice(&left);
    }
    out
}

pub(super) fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// Frequency of a steady tone by its rising zero crossings, between the
/// first and the last, over at least a few hundred milliseconds.
pub(super) fn frequency(samples: &[f32]) -> f64 {
    let ups: Vec<usize> = (1..samples.len()).filter(|&i| samples[i - 1] <= 0.0 && samples[i] > 0.0).collect();
    (ups.len() - 1) as f64 * RATE / (ups[ups.len() - 1] - ups[0]) as f64
}

fn slider(byte: u8) -> f32 {
    f32::from(byte) / 127.0
}

#[test]
fn silence_with_no_input() {
    let mut s = synth(&[]);
    assert!(render(&mut s, &[], 0.1).iter().all(|&v| v == 0.0));
}

#[test]
fn every_factory_patch_speaks_and_stays_finite() {
    for (patch, label) in PATCH_LABELS[..FACTORY_COUNT].iter().enumerate() {
        let mut s = synth(&[(P_PATCH, patch_knob(patch))]);
        let out = render(&mut s, &[note_on(60, 0), note_on(64, 0)], 2.0);
        assert!(out.iter().all(|v| v.is_finite()), "{label} is not finite");
        assert!(peak(&out) > 1e-3, "{label} is silent: peak {}", peak(&out));
        assert!(peak(&out) < 1.0, "{label} reaches full scale");
    }
}

/// No factory patch leaves the instrument off centre: a held chord's mean,
/// over the second it sustains, against the loudest the patch gets. Before
/// the pulse was coupled into the filter, B33 LUTE sat 0.72 off centre
/// against a peak of 0.79 — its note was a DC level with a little sound on
/// it — and 72 of the 128 carried an offset.
#[test]
fn no_factory_patch_carries_an_offset() {
    let chord = [48, 55, 60, 64, 67].map(|note| note_on(note, 0));
    for (patch, label) in PATCH_LABELS.iter().enumerate() {
        let mut s = synth(&[(P_PATCH, patch_knob(patch))]);
        let out = render(&mut s, &chord, 1.5);
        let held = &out[(0.5 * RATE) as usize..];
        let mean = held.iter().map(|&v| f64::from(v)).sum::<f64>() / held.len() as f64;
        // A twentieth: a second of a chord whose lowest note is 65 Hz
        // leaves a part cycle in any mean.
        assert!(mean.abs() <= 0.05 * f64::from(peak(&out)), "{label}: held {mean:.4} off centre, peak {}", peak(&out));
    }
}

#[test]
fn the_self_oscillating_patches_speak_at_once() {
    // A31 Clock Chimes and B41 Resonant Rise sit at full resonance; the
    // filter is the sound, and it has to ring from the first tick.
    for patch in [16usize, 88] {
        let mut s = synth(&[(P_PATCH, patch_knob(patch))]);
        let out = render(&mut s, &[note_on(72, 0)], 0.15);
        assert!(peak(&out) > 1e-3, "{} is silent in its first 150 ms", PATCH_LABELS[patch]);
    }
}

/// The panel the service manual's VCF test sets: the filter alone,
/// self-oscillating, with full keyboard follow.
fn ringing_filter(key_follow: f32) -> Juno106Synth {
    synth(&[
        (P_SAW, knob_for(0, 2)),
        (P_PULSE, knob_for(0, 2)),
        (P_SUB, 0.0),
        (P_NOISE, 0.0),
        (P_RESO, 1.0),
        (P_CUTOFF, slider(49)),
        (P_KEY_FOLLOW, key_follow),
        (P_ENV_MOD, 0.0),
        (P_VCF_LFO, 0.0),
        (P_HPF, knob_for(1, 4)),
        (P_CHORUS, knob_for(0, 4)),
        (P_ATTACK, 0.0),
        (P_SUSTAIN, 1.0),
    ])
}

#[test]
fn the_self_oscillation_tracks_the_keys() {
    let pitch = |key_follow: f32, note: u8| {
        let out = render(&mut ringing_filter(key_follow), &[note_on(note, 0)], 1.0);
        frequency(&out[out.len() / 2..])
    };
    // The plan's tolerance is 3%; the ladder's loop delay is cancelled
    // (see `ringing_at`), so it is held to 1% here, a sixth of a semitone.
    let (c4, c6) = (pitch(1.0, 60), pitch(1.0, 84));
    assert!((c4 / 248.0 - 1.0).abs() < 0.01, "C4 rings at {c4:.1} Hz, the manual says 248");
    assert!((c6 / 992.0 - 1.0).abs() < 0.01, "C6 rings at {c6:.1} Hz, the manual says 992");
    let (low, high) = (pitch(0.0, 48), pitch(0.0, 84));
    assert!((low / high - 1.0).abs() < 0.01, "without keyboard follow the pitch moved: {low:.1} to {high:.1} Hz");
}

#[test]
fn the_sub_is_an_octave_down_and_the_saw_rises() {
    let open = [(P_CUTOFF, 1.0), (P_RESO, 0.0), (P_ENV_MOD, 0.0), (P_HPF, knob_for(1, 4)), (P_CHORUS, knob_for(0, 4)), (P_RANGE, knob_for(1, 3)), (P_DCO_LFO, 0.0)];
    let mut sub = open.to_vec();
    sub.extend([(P_SAW, knob_for(0, 2)), (P_PULSE, knob_for(0, 2)), (P_SUB, 1.0), (P_NOISE, 0.0)]);
    let out = render(&mut synth(&sub), &[note_on(69, 0)], 0.6);
    let hz = frequency(&out[out.len() / 2..]);
    assert!((hz - 220.0).abs() < 1.0, "the sub plays {hz:.1} Hz under A440");
    // A rising ramp spends its period going up: far more samples step up
    // than down.
    let mut saw = open.to_vec();
    saw.extend([(P_SAW, knob_for(1, 2)), (P_PULSE, knob_for(0, 2)), (P_SUB, 0.0), (P_NOISE, 0.0)]);
    let out = render(&mut synth(&saw), &[note_on(45, 0)], 0.6);
    let tail = &out[out.len() / 2..];
    let ups = tail.windows(2).filter(|w| w[1] > w[0]).count();
    assert!(ups > tail.len() * 3 / 4, "the sawtooth does not rise: {ups} of {} samples step up", tail.len());
}

#[test]
fn the_quickest_attack_is_one_tick_of_ramp() {
    // The clicky 106 onset: nothing until the CPU's next pass, then a
    // straight line to full over exactly one tick — and never faster.
    let mut s = synth(&[(P_ATTACK, 0.0), (P_SUSTAIN, 1.0), (P_VCA_MODE, knob_for(0, 2))]);
    let tick = super::super::curves::TICK_SECONDS * RATE;
    let mut levels = Vec::new();
    s.handle(&note_on(60, 0), Assign::Poly1);
    let mut scratch = [0.0f32; 1];
    for _ in 0..(3.0 * tick) as usize {
        s.process(&[], &mut [&mut scratch], &[]);
        levels.push(s.voices[0].vca());
    }
    let start = levels.iter().position(|&v| v > 0.0).unwrap();
    assert!(start as f64 <= tick, "the first tick came after {start} samples");
    // A straight line from nothing that would reach full scale in exactly
    // one tick: one tick's worth of samples, each a tick's share higher.
    for k in 0..tick as usize - 1 {
        let line = (k + 1) as f64 / tick;
        assert!((levels[start + k] - line).abs() < 1e-9, "sample {k} of the attack is at {}, the line at {line}", levels[start + k]);
    }
}

#[test]
fn performance_controls_survive_a_patch_change() {
    let mut s = synth(&[(P_ASSIGN, knob_for(2, 3)), (P_PORTA, knob_for(1, 2)), (P_BEND_VCF, 0.7), (P_LFO_MOD, 0.2)]);
    s.set_parameter(P_PATCH, patch_knob(77));
    assert_eq!(patch_index(s.params[P_PATCH]), 77);
    assert_eq!(Assign::from_knob(s.params[P_ASSIGN]), Assign::Unison);
    assert_eq!((s.params[P_BEND_VCF], s.params[P_LFO_MOD]), (0.7, 0.2));
    assert_eq!(discrete_label(P_PORTA, s.params[P_PORTA]), Some("on"));
    // And the patch's own controls did load.
    assert_eq!(s.params[P_CUTOFF], super::super::patch::PATCH_PANELS[77][P_CUTOFF]);
}

#[test]
fn the_wheels_move_the_lever() {
    let mut s = synth(&[]);
    let bend = MidiEvent { sample_offset: 0, status: 0xE0, data1: 0, data2: 0x60 };
    let wheel = MidiEvent { sample_offset: 3, status: 0xB0, data1: 1, data2: 127 };
    render(&mut s, &[bend, wheel], 0.01);
    assert_eq!(s.bender.bend, 0.5);
    assert_eq!(s.bender.wheel, 1.0);
    s.reset();
    assert_eq!((s.bender.bend, s.bender.wheel), (0.0, 0.0), "a reset leaves the lever where nobody holds it");
}

#[test]
fn all_sound_off_and_all_notes_off() {
    let mut s = synth(&[(P_RELEASE, 1.0)]);
    render(&mut s, &[note_on(60, 0), note_on(67, 0)], 0.2);
    let notes_off = MidiEvent { sample_offset: 0, status: 0xB0, data1: 123, data2: 0 };
    let tail = render(&mut s, &[notes_off], 0.2);
    assert!(peak(&tail) > 1e-3, "all-notes-off cut the release short");
    assert!(!s.assigner.any_held());
    let sound_off = MidiEvent { sample_offset: 0, status: 0xB0, data1: 120, data2: 0 };
    render(&mut s, &[sound_off], 0.01);
    assert!(render(&mut s, &[], 0.05).iter().all(|&v| v == 0.0), "all-sound-off left something ringing");
}

#[test]
fn unison_is_six_free_running_voices() {
    // Louder, as the instrument is, by about the √6 six voices at unrelated
    // phases sum to — not the six times of six ramps in step.
    let rms = |samples: &[f32]| (samples.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / samples.len() as f64).sqrt();
    let tail = |s: &mut Juno106Synth| {
        let out = render(s, &[note_on(48, 0)], 0.5);
        rms(&out[out.len() / 2..])
    };
    let one = tail(&mut synth(&[(P_CHORUS, knob_for(0, 4))]));
    let six = tail(&mut synth(&[(P_CHORUS, knob_for(0, 4)), (P_ASSIGN, knob_for(2, 3))]));
    let ratio = six / one;
    assert!((1.7..3.2).contains(&ratio), "unison is {ratio:.2} times one voice; six unrelated phases sum to about 2.45");
}
