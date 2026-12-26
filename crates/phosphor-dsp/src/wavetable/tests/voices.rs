//! Which voice a key plays: poly up to its count, mono and legato on one
//! voice with the last key held winning, the pedal, the glide, and each
//! key's pressure on its own voice.

use phosphor_plugin::MidiEvent;

use super::{cc, frames, off, on, render, steepest, synth};
use crate::switch::knob_for;
use crate::wavetable::curves::MAX_GLIDE_SECONDS;
use crate::wavetable::panel::{env, env_param, osc, osc_param, MAX_POLY, P_GLIDE, P_GLIDE_MODE, P_POLY, P_VOICE_MODE, VOICE_MODES};
use crate::wavetable::WavetableSynth;

fn sounding(s: &WavetableSynth) -> Vec<u8> {
    s.voices.iter().filter(|v| !v.is_idle()).map(|v| v.note).collect()
}

fn held(s: &WavetableSynth) -> Vec<u8> {
    s.voices.iter().filter(|v| v.is_held()).map(|v| v.note).collect()
}

/// A voice taken from a sounding note for a new one does not click: on
/// sines, where a step would stand out tens of times over, a ninth key
/// struck over eight held moves the output no more than twice as far in a
/// sample as the chord held before it or after.
#[test]
fn a_stolen_voice_does_not_click() {
    let sines = [(osc_param(0, osc::POS), 0.0)];
    let held: Vec<(usize, MidiEvent)> = [48u8, 52, 55, 59, 60, 64, 67, 71].iter().map(|&n| (0, on(n, 100, 0))).collect();
    let mut s = synth(&sines);
    let (before, _) = render(&mut s, &held, frames(0.3));
    assert_eq!(sounding(&s).len(), 8, "the chord did not fill the voices");
    let (after, _) = render(&mut s, &[(0, on(74, 100, 0))], frames(0.3));
    assert!(sounding(&s).contains(&74) && sounding(&s).len() == 8, "the ninth key took no voice");
    let steady = steepest(&before[frames(0.2)..]).max(steepest(&after[frames(0.2)..]));
    let joined: Vec<f32> = before[frames(0.25)..].iter().chain(&after[..frames(0.1)]).copied().collect();
    let across = steepest(&joined);
    assert!(across <= 2.0 * steady, "the steal moved {across} in a sample against {steady} held");
}

/// A note's voice is a note's voice: struck again it comes back to the
/// same one, and the poly count — three here — is never passed: the oldest
/// held gives way, and a released voice before any held one, the quietest
/// first.
#[test]
fn poly_holds_its_count_and_steals_the_right_voice() {
    let mut s = synth(&[(P_POLY, knob_for(2, MAX_POLY)), (env_param(0, env::RELEASE), 0.6)]);
    render(&mut s, &[(0, on(60, 100, 0)), (100, on(64, 100, 0)), (200, on(67, 100, 0))], 1_000);
    assert_eq!(sounding(&s).len(), 3);
    // A fourth key with three held: the oldest, C4, gives way.
    render(&mut s, &[(0, on(72, 100, 0))], 1_000);
    assert_eq!(held(&s), vec![72, 64, 67]);
    // E4 let go and still ringing; G4 let go long before it, now quieter:
    // the next key takes G4's voice.
    render(&mut s, &[(0, off(67, 0))], frames(0.3));
    render(&mut s, &[(0, off(64, 0))], 2_000);
    render(&mut s, &[(0, on(76, 100, 0))], 1_000);
    let notes: Vec<u8> = s.voices[..3].iter().map(|v| v.note).collect();
    assert_eq!(notes, vec![72, 64, 76], "the louder release was taken");
    // The same key again keeps its voice.
    render(&mut s, &[(0, on(72, 100, 0))], 100);
    assert_eq!(s.voices.iter().filter(|v| v.note == 72 && !v.is_idle()).count(), 1);
}

fn mono(legato: bool) -> WavetableSynth {
    synth(&[(P_VOICE_MODE, knob_for(if legato { 2 } else { 1 }, VOICE_MODES))])
}

/// Mono: the newest key sounds, and letting it go goes back to the one
/// still held; letting that go too releases the voice.
#[test]
fn mono_plays_the_last_key_held() {
    let mut s = mono(false);
    render(&mut s, &[(0, on(60, 100, 0)), (500, on(67, 100, 0))], 1_000);
    assert_eq!((s.voices[0].note, sounding(&s).len()), (67, 1));
    render(&mut s, &[(0, off(67, 0))], 1_000);
    assert_eq!(s.voices[0].note, 60, "letting the top key go did not return to the one held");
    assert!(s.voices[0].is_held());
    render(&mut s, &[(0, off(60, 0))], 100);
    assert!(!s.voices[0].is_held());
}

/// Legato carries the envelope across overlapping keys; mono starts it
/// again on each.
#[test]
fn legato_does_not_start_the_envelope_again() {
    for (legato, restarts) in [(true, false), (false, true)] {
        let mut s = mono(legato);
        render(&mut s, &[(0, on(60, 100, 0))], frames(0.2));
        let before = s.voices[0].serial;
        render(&mut s, &[(0, on(64, 100, 0))], 100);
        assert_eq!(s.voices[0].serial != before, restarts, "legato {legato}");
    }
}

/// The pedal holds what it catches until it comes up.
#[test]
fn the_pedal_holds_released_keys() {
    let mut s = synth(&[]);
    render(&mut s, &[(0, on(60, 100, 0)), (10, cc(64, 127, 0)), (20, off(60, 0))], 1_000);
    assert_eq!(held(&s), vec![60], "the pedal let the key go");
    render(&mut s, &[(0, cc(64, 0, 0))], 100);
    assert!(held(&s).is_empty(), "the pedal up kept the key");
}

/// A key's own pressure reaches its own voice only.
#[test]
fn a_keys_pressure_reaches_its_voice() {
    let mut s = synth(&[]);
    let pressure = MidiEvent { sample_offset: 0, status: 0xA0, data1: 64, data2: 127 };
    render(&mut s, &[(0, on(60, 100, 0)), (0, on(64, 100, 0)), (50, pressure)], 500);
    for voice in s.voices.iter().filter(|v| !v.is_idle()) {
        let want = (voice.note == 64).then_some(1.0);
        assert_eq!(voice.pressure, want, "note {}", voice.note);
    }
}

/// A glide takes its time, whatever the distance, and arrives exactly.
#[test]
fn the_glide_arrives_in_its_time() {
    let seconds = 0.2;
    let glide = (seconds / MAX_GLIDE_SECONDS).cbrt() as f32;
    let mut s = synth(&[(P_VOICE_MODE, knob_for(1, VOICE_MODES)), (P_GLIDE, glide), (P_GLIDE_MODE, knob_for(0, 2))]);
    render(&mut s, &[(0, on(48, 100, 0))], 1_000);
    render(&mut s, &[(0, on(60, 100, 0))], frames(seconds * 0.5));
    let half = s.voices[0].pitch;
    assert!((half - 54.0).abs() < 0.1, "half way through the glide at {half}");
    render(&mut s, &[], frames(seconds * 0.5) + 32);
    assert_eq!(s.voices[0].pitch, 60.0);
}
