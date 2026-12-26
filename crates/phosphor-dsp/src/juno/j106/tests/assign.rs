//! Which voice a key plays, by the assign switch.

use super::super::assign::Assigner;
use super::super::env_digital::Stage;
use super::super::firmware::{Firmware, VOICES};
use super::super::Assign;

/// The voices holding `note`.
fn voices_on(cpu: &Firmware, note: u8) -> Vec<usize> {
    (0..VOICES).filter(|&v| cpu.voices[v].gate && cpu.voices[v].note == note).collect()
}

/// A line played one note at a time, then a chord: which voice each took.
fn phrase(mode: Assign) -> Vec<usize> {
    let (mut a, mut cpu) = (Assigner::new(), Firmware::new());
    let mut took = Vec::new();
    for note in [60u8, 62, 64] {
        a.note_on(mode, &mut cpu, note);
        took.extend(voices_on(&cpu, note));
        a.note_off(mode, &mut cpu, note);
    }
    for note in [48u8, 52, 55] {
        a.note_on(mode, &mut cpu, note);
        took.extend(voices_on(&cpu, note));
    }
    took
}

#[test]
fn poly_1_takes_the_lowest_free_voice_and_poly_2_goes_round() {
    // POLY 1 keeps a single line on voice 1, each note cutting the last
    // one's release; POLY 2 hands each note the next voice, so the
    // releases ring on.
    assert_eq!(phrase(Assign::Poly1), [0, 0, 0, 0, 1, 2]);
    assert_eq!(phrase(Assign::Poly2), [0, 1, 2, 3, 4, 5]);
}

#[test]
fn a_key_struck_again_keeps_its_voice() {
    for mode in [Assign::Poly1, Assign::Poly2] {
        let (mut a, mut cpu) = (Assigner::new(), Firmware::new());
        a.note_on(mode, &mut cpu, 60);
        a.note_on(mode, &mut cpu, 64);
        a.note_on(mode, &mut cpu, 60);
        assert_eq!(voices_on(&cpu, 60), [0], "{mode:?}");
    }
}

#[test]
fn a_seventh_key_takes_the_oldest() {
    let (mut a, mut cpu) = (Assigner::new(), Firmware::new());
    for note in 60..66 {
        a.note_on(Assign::Poly1, &mut cpu, note);
    }
    a.note_on(Assign::Poly1, &mut cpu, 72);
    assert_eq!(voices_on(&cpu, 72), [0]);
    assert!(voices_on(&cpu, 60).is_empty());
}

#[test]
fn unison_plays_the_newest_key_on_every_voice_and_returns() {
    let (mut a, mut cpu) = (Assigner::new(), Firmware::new());
    a.note_on(Assign::Unison, &mut cpu, 60);
    assert_eq!(voices_on(&cpu, 60), (0..VOICES).collect::<Vec<_>>());
    a.note_on(Assign::Unison, &mut cpu, 67);
    assert_eq!(voices_on(&cpu, 67).len(), VOICES, "the newest key wins");
    // Let the envelope get into its decay, so a restart would show.
    for v in &mut cpu.voices {
        v.env.stage = Stage::Decay;
    }
    a.note_off(Assign::Unison, &mut cpu, 67);
    assert_eq!(voices_on(&cpu, 60).len(), VOICES, "letting go did not return to the held key");
    assert!(cpu.voices.iter().all(|v| v.env.stage == Stage::Decay), "returning restarted the envelope");
    // Letting go of a key that is not the newest changes nothing.
    a.note_on(Assign::Unison, &mut cpu, 72);
    a.note_off(Assign::Unison, &mut cpu, 60);
    assert_eq!(voices_on(&cpu, 72).len(), VOICES);
    a.note_off(Assign::Unison, &mut cpu, 72);
    assert!(cpu.voices.iter().all(|v| !v.gate && v.env.stage == Stage::Release), "the last key up did not release");
    assert!(!a.any_held());
}
