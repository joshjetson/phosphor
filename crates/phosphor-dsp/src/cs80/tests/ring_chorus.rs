//! The ring modulator and the chorus/tremolo, measured.

use super::*;
use crate::testkit::{rms, tone_amplitude};

/// A4 as a near-pure sine on Channel I.
fn a4_sine() -> [f32; PARAM_COUNT] {
    let mut p = still();
    p[P_MIX] = 0.0;
    p[ch(0, C_VCF_LEVEL)] = 0.0;
    p[ch(0, C_SINE)] = 1.0;
    p[ch(0, C_SUSTAIN)] = 1.0;
    p
}

/// The SPEED lever's position for `hz`.
fn speed_for(hz: f64) -> f32 {
    let mid = super::super::curves::MID_SPEED_HZ;
    let top = super::super::curves::FAST_TOP_HZ;
    (0.5 * (1.0 + (hz / mid).ln() / (top / mid).ln())) as f32
}

/// Balanced: a 440 Hz tone rung at 100 Hz comes out at 340 and 540, the
/// tone itself gone.
#[test]
fn the_ring_makes_sum_and_difference() {
    let mut p = a4_sine();
    p[P_RING_MOD] = 1.0;
    p[P_RING_SPEED] = speed_for(100.0);
    let out = note(p, 69, 100, 1.0, 1.0);
    let window = &out[9_600..48_000];
    let sides = tone_amplitude(window, 340.0, RATE).min(tone_amplitude(window, 540.0, RATE));
    let carrier = tone_amplitude(window, 440.0, RATE);
    assert!(sides > 0.01, "{sides}");
    assert!(carrier < sides * 0.01, "the input came through at {carrier} against {sides}");
}

/// The speed envelope rises in its attack and falls in its decay, and is
/// struck again only by a key with every key up.
#[test]
fn the_ring_envelope_starts_only_from_silence() {
    let mut synth = cs80(a4_sine());
    render(&mut synth, &[at(0.0, 0x90, 60, 100)], 0.05);
    let mut alone = synth.ring.clone();
    render(&mut synth, &[at(0.0, 0x90, 64, 100)], 0.001);
    // A second key with one already down leaves the envelope running on,
    // exactly as if it had not been struck.
    let panel = super::super::ring::RingPanel::read(&synth.params, RATE);
    (0..48).for_each(|_| _ = alone.process(0.0, &panel, RATE));
    assert_eq!(alone, synth.ring);
    // With every key up, the next key starts it again.
    render(&mut synth, &[at(0.0, 0x80, 60, 0), at(0.0, 0x80, 64, 0), at(0.01, 0x90, 67, 100)], 0.0101);
    assert_ne!(alone, synth.ring);
}

/// TREMOLO swings the level between the sides, one against the other.
#[test]
fn the_tremolo_swings_left_against_right() {
    let mut p = a4_sine();
    p[P_CHORUS] = 1.0;
    p[P_CHORUS_SPEED] = 0.0;
    p[P_CHORUS_DEPTH] = 1.0;
    let mut synth = cs80(p);
    let (left, right) = render(&mut synth, &[at(0.0, 0x90, 69, 100)], 1.5);
    // At 1 Hz, a quarter second apart is a quarter of the swing.
    let level = |x: &[f32], from: f64| rms(&x[(from * RATE) as usize..((from + 0.05) * RATE) as usize]);
    let (l1, r1) = (level(&left, 0.20), level(&right, 0.20));
    let (l2, r2) = (level(&left, 0.70), level(&right, 0.70));
    assert!((l1 > r1) != (l2 > r2), "the louder side changes: {l1} {r1} / {l2} {r2}");
}

/// CHORUS makes the two sides differ; off, they are the same.
#[test]
fn the_chorus_makes_the_stereo() {
    let mut p = a4_sine();
    let (left, right) = render(&mut cs80(p), &[at(0.0, 0x90, 69, 100)], 0.5);
    assert_eq!(left, right);
    p[P_CHORUS] = 0.5;
    let (left, right) = render(&mut cs80(p), &[at(0.0, 0x90, 69, 100)], 0.5);
    assert!(left.iter().zip(&right).any(|(l, r)| (l - r).abs() > 1e-3));
}
