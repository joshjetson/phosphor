//! The whole instrument: every patch sounds and stays in bounds, renders
//! repeat, a reset is silence, an ended note leaves exact silence.

use super::*;
use crate::testkit::{peak, rms};

/// A four-note chord at velocity 100, held one second, two seconds long.
fn chord(params: [f32; PARAM_COUNT]) -> (Vec<f32>, Vec<f32>) {
    let mut synth = cs80(params);
    let mut events = Vec::new();
    for key in [60, 64, 67, 71] {
        events.push(at(0.0, 0x90, key, 100));
        events.push(at(1.0, 0x80, key, 0));
    }
    render(&mut synth, &events, 2.0)
}

#[test]
fn every_patch_sounds_and_stays_in_bounds() {
    for (patch, name) in PATCH_NAMES.iter().enumerate() {
        let params = params_for_patch_keeping(patch_knob(patch), &PARAM_DEFAULTS);
        let (left, right) = chord(params);
        let level = rms(&left[..48_000]);
        assert!(left.iter().chain(&right).all(|s| s.is_finite()), "{name}");
        assert!(level > 0.003, "{name} is too quiet: {level}");
        assert!(peak(&left) < 1.0 && peak(&right) < 1.0, "{name}");
    }
}

/// The same events render the same samples, drift and noise included.
#[test]
fn a_render_repeats_to_the_bit() {
    let mut params = PARAM_DEFAULTS;
    params[ch(0, C_NOISE)] = 0.3;
    params[P_CHORUS] = 1.0;
    assert_eq!(chord(params), chord(params));
}

/// A reset instrument plays exactly as a new one: drift, noise and
/// oscillator phases all start again.
#[test]
fn a_reset_plays_as_new() {
    let mut params = PARAM_DEFAULTS;
    params[ch(0, C_NOISE)] = 0.3;
    let events = [at(0.0, 0x90, 60, 100), at(0.3, 0x80, 60, 0)];
    let mut used = cs80(params);
    render(&mut used, &events, 0.5);
    used.reset();
    assert_eq!(render(&mut used, &events, 0.5), render(&mut cs80(params), &events, 0.5));
}

/// After the release, the instrument is exactly silent: a DAW meters and
/// freezes on that.
#[test]
fn an_ended_note_leaves_exact_silence() {
    let mut params = still();
    params[ch(0, C_RELEASE)] = 0.0;
    params[ch(1, C_RELEASE)] = 0.0;
    let out = note(params, 60, 100, 0.2, 1.5);
    assert!(peak(&out[..9_600]) > 0.01);
    assert!(out[60_000..].iter().all(|&s| s == 0.0));
}

/// All sound off stops every voice at once.
#[test]
fn all_sound_off_is_silence() {
    let mut synth = cs80(PARAM_DEFAULTS);
    let (left, _) = render(&mut synth, &[at(0.0, 0x90, 60, 100), at(0.5, 0xB0, 120, 0)], 1.0);
    assert!(peak(&left[..24_000]) > 0.01);
    assert!(left[24_100..].iter().all(|&s| s == 0.0));
}

/// A channel turned down plays nothing of its own but still frees its
/// voices when their notes end.
#[test]
fn a_silent_channel_still_lets_its_voices_go() {
    let mut params = still();
    params[ch(1, C_LEVEL)] = 0.0;
    let mut synth = cs80(params);
    let mut events = Vec::new();
    // Nine rounds of eight notes: each round must find voices freed.
    for round in 0..9u8 {
        for key in 0..8u8 {
            events.push(at(f64::from(round) * 0.5, 0x90, 40 + key + round, 100));
            events.push(at(f64::from(round) * 0.5 + 0.05, 0x80, 40 + key + round, 0));
        }
    }
    let (left, _) = render(&mut synth, &events, 5.0);
    assert!(left.iter().all(|s| s.is_finite()));
    assert!(synth.voices.iter().all(Voice::is_idle));
}
