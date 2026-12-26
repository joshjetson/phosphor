//! The assigner: voices taken and given back, the pedal, the SUSTAIN
//! lever's two modes, portamento and glissando.

use super::*;
use crate::testkit::crossing_hz;

fn held_notes(synth: &Cs80) -> Vec<u8> {
    let mut notes: Vec<u8> = synth.voices.iter().filter(|v| v.gate).map(|v| v.note).collect();
    notes.sort_unstable();
    notes
}

/// A ninth key held takes the voice struck longest ago.
#[test]
fn a_ninth_key_takes_the_oldest_voice() {
    let mut synth = cs80(still());
    let mut events: Vec<_> = (0..8).map(|i| at(f64::from(i) * 0.01, 0x90, 60 + i, 100)).collect();
    events.push(at(0.1, 0x90, 80, 100));
    render(&mut synth, &events, 0.2);
    let notes = held_notes(&synth);
    assert_eq!(notes.len(), 8);
    assert!(!notes.contains(&60) && notes.contains(&80));
}

/// With a key released, the ninth takes that released voice, not a held one.
#[test]
fn a_released_voice_goes_before_a_held_one() {
    let mut synth = cs80(still());
    let mut events: Vec<_> = (0..8).map(|i| at(0.0, 0x90, 60 + i, 100)).collect();
    events.push(at(0.05, 0x80, 64, 0));
    events.push(at(0.1, 0x90, 80, 100));
    render(&mut synth, &events, 0.2);
    let notes = held_notes(&synth);
    assert_eq!(notes, [60, 61, 62, 63, 65, 66, 67, 80]);
}

/// The pedal holds a released key until it comes up.
#[test]
fn the_pedal_holds_keys_until_it_lifts() {
    let mut synth = cs80(still());
    let events = [at(0.0, 0xB0, 64, 127), at(0.0, 0x90, 60, 100), at(0.05, 0x80, 60, 0)];
    render(&mut synth, &events, 0.2);
    assert_eq!(held_notes(&synth), [60]);
    render(&mut synth, &[at(0.0, 0xB0, 64, 0)], 0.01);
    assert!(held_notes(&synth).is_empty());
}

/// Ten thousand random strikes, releases and pressures leave the key table
/// pointing every key at the voice that plays it.
#[test]
fn the_key_table_stays_true_through_random_play() {
    let mut synth = cs80(still());
    let mut seed: u32 = 0x00C5_8080;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed >> 8
    };
    let mut events = Vec::new();
    for i in 0..10_000 {
        let key = (40 + next() % 24) as u8;
        let status = [0x90, 0x80, 0xA0][(next() % 3) as usize];
        events.push(at(f64::from(i) * 0.000_5, status, key, 1 + (next() % 127) as u8));
    }
    render(&mut synth, &events, 5.1);
    for voice in synth.voices.iter().filter(|v| v.gate) {
        assert_eq!(synth.assigner.voice_of(voice.note).map(|v| synth.voices[v].note), Some(voice.note));
    }
}

/// SUSTAIN mode I: a released key rings on for the lever's time. Mode II:
/// it rings until the next strike cuts it back to its own release.
#[test]
fn the_sustain_modes_ring_and_cut() {
    let mut p = still();
    p[ch(0, C_RELEASE)] = 0.0;
    p[ch(1, C_RELEASE)] = 0.0;
    p[P_SUSTAIN] = 1.0;
    let sounding = |p: [f32; PARAM_COUNT], events: &[(usize, [u8; 3])]| {
        let mut synth = cs80(p);
        render(&mut synth, events, 1.0);
        synth.voices.iter().any(|v| v.note == 60 && !v.is_idle())
    };
    let released = [at(0.0, 0x90, 60, 100), at(0.1, 0x80, 60, 0)];
    assert!(sounding(p, &released), "mode I rings on");
    let cut = [at(0.0, 0x90, 60, 100), at(0.1, 0x80, 60, 0), at(0.2, 0x90, 72, 100)];
    assert!(sounding(p, &cut), "mode I: a new strike does not cut");
    p[P_SUSTAIN_MODE] = 1.0;
    assert!(!sounding(p, &cut), "mode II: the next strike cuts it");
}

/// Glissando climbs in whole semitones at the glide clock.
#[test]
fn glissando_steps_whole_semitones() {
    let mut p = still();
    p[P_MIX] = 0.0;
    p[ch(0, C_VCF_LEVEL)] = 0.0;
    p[ch(0, C_SINE)] = 1.0;
    p[ch(0, C_SUSTAIN)] = 1.0;
    p[P_PORTA] = 1.0;
    p[P_GLIDE_MODE] = 1.0;
    let mut synth = cs80(p);
    let events = [at(0.0, 0x90, 57, 100), at(0.3, 0x80, 57, 0), at(0.3, 0x90, 60, 100)];
    let out = render(&mut synth, &events, 0.9).0;
    // 160 ms a semitone: the first step lands 160 ms after the strike.
    let held = |from: f64, to: f64| crossing_hz(&out[(from * RATE) as usize..(to * RATE) as usize], RATE);
    let semitone = |n: f64| 220.0 * (n / 12.0).exp2();
    assert!((held(0.32, 0.45) - semitone(0.0)).abs() < 0.5);
    assert!((held(0.48, 0.60) - semitone(1.0)).abs() < 0.5);
    assert!((held(0.64, 0.77) - semitone(2.0)).abs() < 0.5);
    assert!((held(0.80, 0.90) - semitone(3.0)).abs() < 0.5);
}
