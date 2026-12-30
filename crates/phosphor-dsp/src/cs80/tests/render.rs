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

/// The quietest a patch may be on the chord over its first second, RMS:
/// below it a patch sounds broken however the rest of the bank sits.
const LEVEL_FLOOR: f64 = 0.003;

/// How far under the bank's median a patch may sit: further, and switching
/// to it sounds like a fault rather than a voicing.
const MEDIAN_SPREAD_DB: f64 = 12.0;

/// Every patch of banks A and B sounds, stays finite and under full scale,
/// clears the floor, and sits within [`MEDIAN_SPREAD_DB`] of their median.
/// (The library banks have their own checks, in `library.rs`.)
#[test]
fn every_patch_sounds_and_stays_in_bounds() {
    let mut levels: Vec<(f64, &str)> = Vec::new();
    for (patch, name) in PATCH_NAMES.iter().enumerate().take(FACTORY_COUNT) {
        let params = params_for_patch_keeping(patch_knob(patch), &PARAM_DEFAULTS);
        let (left, right) = chord(params);
        assert!(left.iter().chain(&right).all(|s| s.is_finite()), "{name}");
        assert!(peak(&left) < 1.0 && peak(&right) < 1.0, "{name}");
        levels.push((rms(&left[..48_000]), name));
    }
    let mut sorted: Vec<f64> = levels.iter().map(|(level, _)| *level).collect();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    for (level, name) in levels {
        assert!(level > LEVEL_FLOOR, "{name} is too quiet: {level:.4}");
        let under = 20.0 * (median / level).log10();
        assert!(under < MEDIAN_SPREAD_DB, "{name} is {under:.1} dB under the bank's median");
    }
}

/// BRASS 1 / 2 as the manual describes its IL and AL: it starts mellow (IL
/// below the levers) and brightens as the attack opens the filter. Measured
/// as the share of the fifth to the tenth harmonics in A3's sound, early in
/// the note and once the filter envelope has opened.
#[test]
fn the_brass_starts_mellow_and_brightens() {
    let mut params = params_for_patch_keeping(patch_knob(2), &PARAM_DEFAULTS);
    params[P_DRIFT] = 0.0;
    let out = note(params, 57, 100, 1.0, 1.0);
    let brightness = |from: f64| {
        let window = &out[(from * RATE) as usize..((from + 0.04) * RATE) as usize];
        let upper: f64 = (5..=10).map(|h| crate::testkit::tone_amplitude(window, 220.0 * f64::from(h), RATE)).sum();
        upper / crate::testkit::tone_amplitude(window, 220.0, RATE)
    };
    let (early, open) = (brightness(0.02), brightness(0.30));
    assert!(open > 3.0 * early, "brightness {early:.3} early, {open:.3} open");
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
