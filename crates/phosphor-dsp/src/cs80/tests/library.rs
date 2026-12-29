//! The library banks: they add up and are named, every patch loads whole,
//! every name is a plain description of the sound, and every patch plays
//! clean — a quick chord on each here, the full sweep as an ignored test.

use super::*;
use crate::switch::{knob_for, selector};
use crate::testkit::{peak, rms};

use super::super::panel::discrete_steps;

/// Patch `index` as the patch knob loads it, the player's own levers at
/// their defaults.
fn loaded(index: usize) -> [f32; PARAM_COUNT] {
    params_for_patch_keeping(patch_knob(index), &PARAM_DEFAULTS)
}

fn library() -> std::ops::Range<usize> {
    FACTORY_COUNT..PATCH_COUNT
}

#[test]
fn the_banks_add_up_and_a_and_b_come_first() {
    assert_eq!(BANK_SIZES.iter().sum::<usize>(), PATCH_COUNT);
    assert_eq!(BANK_NAMES[..2], ["A", "B"]);
    assert_eq!(BANK_SIZES[..2], [YAMAHA_COUNT, HOUSE_COUNT]);
    assert_ne!(BANK_SIZES[2..].iter().sum::<usize>(), 0, "the library banks are there");
    for (bank, name) in BANK_NAMES.iter().enumerate().skip(2) {
        // A word or two, lower case, short enough for "strings of 20" in
        // the bank row of the smallest panel.
        assert!(name.len() <= 8 && !name.is_empty(), "{name:?}");
        assert!(name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' '), "{name:?}");
        assert!((1..=64).contains(&BANK_SIZES[bank]), "{name}: {} patches", BANK_SIZES[bank]);
        assert!(!BANK_NAMES[..bank].contains(name), "{name} twice");
    }
}

/// Every library patch is a whole panel: its knob points back at it, every
/// lever inside its travel and every switch on one of its own positions.
#[test]
fn every_library_patch_loads_whole() {
    for index in library() {
        let p = loaded(index);
        assert_eq!(patch_index(p[P_PATCH]), index, "{}", PATCH_NAMES[index]);
        for (control, &value) in p.iter().enumerate().skip(1) {
            assert!((0.0..=1.0).contains(&value), "{} {}", PATCH_NAMES[index], PARAM_NAMES[control]);
            if let Some(steps) = discrete_steps(control) {
                assert_eq!(knob_for(selector(value, steps), steps), value, "{} {}", PATCH_NAMES[index], PARAM_NAMES[control]);
            }
        }
    }
}

/// A library name is words for the sound: capitalised words of letters,
/// a number only at the end, so no initials, product codes or anyone's
/// name in a dotted prefix can be in one. A label is the patch's place in
/// its bank, a space, and a short name of letters. Every name is unique
/// across every bank, A and B included, whatever the case.
#[test]
fn every_name_is_plain_and_unique() {
    let mut seen = std::collections::HashSet::new();
    for (index, name) in PATCH_NAMES.iter().enumerate() {
        assert!(seen.insert(name.to_lowercase()), "{name} twice");
        assert!(!name.is_empty() && name.len() <= 32, "{name:?}");
        assert!(PATCH_LABELS[index].len() <= 12, "{:?}", PATCH_LABELS[index]);
    }
    let mut start = FACTORY_COUNT;
    for &size in &BANK_SIZES[2..] {
        for slot in 0..size {
            let (name, label) = (PATCH_NAMES[start + slot], PATCH_LABELS[start + slot]);
            let words: Vec<&str> = name.split(' ').collect();
            let (last, body) = words.split_last().unwrap();
            let word = |w: &str| {
                let mut chars = w.chars();
                chars.next().is_some_and(|c| c.is_ascii_uppercase()) && w.len() > 1 && chars.all(|c| c.is_ascii_lowercase())
            };
            assert!(body.iter().all(|w| word(w)), "{name:?}");
            assert!(word(last) || (last.chars().all(|c| c.is_ascii_digit()) && !body.is_empty()), "{name:?}");
            let (number, short) = label.split_at(3);
            assert_eq!(number, format!("{:02} ", slot + 1), "{label:?}");
            assert!(!short.is_empty() && short.chars().all(|c| c.is_ascii_alphanumeric()), "{label:?}");
        }
        start += size;
    }
}

/// A chord on `params`, `held` seconds of `seconds`, as (left, right).
fn chord_on(params: [f32; PARAM_COUNT], held: f64, seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let mut synth = cs80(params);
    let mut events = Vec::new();
    for key in [60, 64, 67] {
        events.push(at(0.0, 0x90, key, 100));
        events.push(at(held, 0x80, key, 0));
    }
    render(&mut synth, &events, seconds)
}

/// A quarter of the library, played as a short chord: finite, under full
/// scale with headroom, sounding, and centred.
fn quick_check(part: usize) {
    let patches: Vec<usize> = library().collect();
    let quarter = patches.len().div_ceil(4);
    for &index in patches.iter().skip(part * quarter).take(quarter) {
        let name = PATCH_NAMES[index];
        let (left, right) = chord_on(loaded(index), 0.25, 0.5);
        assert!(left.iter().chain(&right).all(|s| s.is_finite()), "{name}");
        assert!(peak(&left).max(peak(&right)) < 0.9, "{name} too loud");
        let level = rms(&left);
        assert!(level > 1.0e-5, "{name} is silent: {level:e}");
        let mean = left.iter().map(|&s| f64::from(s)).sum::<f64>() / left.len() as f64;
        assert!(mean.abs() < 0.2 * level + 1.0e-5, "{name} sits off centre: {mean:e} against {level:e}");
    }
}

#[test]
fn every_library_patch_sounds_first_quarter() {
    quick_check(0);
}

#[test]
fn every_library_patch_sounds_second_quarter() {
    quick_check(1);
}

#[test]
fn every_library_patch_sounds_third_quarter() {
    quick_check(2);
}

#[test]
fn every_library_patch_sounds_fourth_quarter() {
    quick_check(3);
}

/// The full sound check over every library patch, slow in a debug build
/// (`cargo test --release -p phosphor-dsp -- --ignored library_sweep`): a
/// held triad two seconds and its release, then the loudest tenth of a
/// second against banks A and B — no patch more than 3 dB over their
/// loudest or so quiet it reads as broken — no offset, no click where a
/// note starts, and a release that has fallen 60 dB inside twelve seconds.
#[test]
#[ignore]
fn library_sweep() {
    let loudest_frame = |x: &[f32]| x.chunks(4_800).map(rms).fold(0.0, f64::max);
    let factory_top = (0..FACTORY_COUNT).map(|i| loudest_frame(&chord_on(loaded(i), 2.0, 2.0).0)).fold(0.0, f64::max);
    for index in library() {
        let name = PATCH_NAMES[index];
        let (left, right) = chord_on(loaded(index), 2.0, 14.0);
        assert!(left.iter().chain(&right).all(|s| s.is_finite()), "{name}");
        let top = loudest_frame(&left);
        let over = 20.0 * (top / factory_top).log10();
        assert!(over < 3.0, "{name} is {over:.1} dB over banks A and B");
        assert!(over > -36.0, "{name} is {over:.1} dB under banks A and B");
        assert!(peak(&left).max(peak(&right)) < 0.6, "{name} peaks too high");
        let held = &left[..(2.0 * RATE) as usize];
        let mean = held.iter().map(|&s| f64::from(s)).sum::<f64>() / held.len() as f64;
        assert!(mean.abs() < 0.05 * rms(held) + 1.0e-6, "{name} sits off centre");
        let step = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(step(&held[..48]) <= 3.0 * step(&held[48..960]) + 1.0e-4, "{name} clicks as it starts");
        let tail = &left[left.len() - 4_800..];
        assert!(rms(tail) < 1.0e-3 * top, "{name} does not end");
    }
}
