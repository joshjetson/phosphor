//! The built-in library banks: names, labels, loading, and sound checks.

use std::collections::HashSet;

use phosphor_plugin::{MidiEvent, Plugin};

use super::super::*;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;

fn library() -> std::ops::Range<usize> {
    FACTORY_COUNT..PATCH_COUNT
}

fn loaded(index: usize) -> Juno106Synth {
    let mut synth = Juno106Synth::new();
    synth.init(RATE, BLOCK);
    let panel = params_for_patch_keeping(patch_knob(index), &PARAM_DEFAULTS);
    for (p, &v) in panel.iter().enumerate() {
        synth.set_parameter(p, v);
    }
    synth
}

fn render_chord(mut synth: Juno106Synth, hold_sec: f64, tail_sec: f64) -> (Vec<f32>, Vec<f32>) {
    let hold_frames = (hold_sec * RATE) as usize;
    let total_frames = ((hold_sec + tail_sec) * RATE) as usize;
    let notes = [48u8, 52, 55];
    let mut left = Vec::with_capacity(total_frames);
    let mut right = Vec::with_capacity(total_frames);
    let mut pos = 0;
    let mut released = false;
    let mut buf_l = [0.0f32; BLOCK];
    let mut buf_r = [0.0f32; BLOCK];
    while pos < total_frames {
        let n = BLOCK.min(total_frames - pos);
        let mut events = Vec::new();
        if pos == 0 {
            for &note in &notes {
                events.push(MidiEvent { sample_offset: 0, status: 0x90, data1: note, data2: 100 });
            }
        }
        if !released && pos >= hold_frames {
            released = true;
            for &note in &notes {
                events.push(MidiEvent { sample_offset: 0, status: 0x80, data1: note, data2: 0 });
            }
        }
        buf_l[..n].fill(0.0);
        buf_r[..n].fill(0.0);
        let mut out: [&mut [f32]; 2] = [&mut buf_l[..n], &mut buf_r[..n]];
        synth.process(&[], &mut out, &events);
        left.extend_from_slice(&buf_l[..n]);
        right.extend_from_slice(&buf_r[..n]);
        pos += n;
    }
    (left, right)
}

fn rms(x: &[f32]) -> f64 {
    let sum: f64 = x.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum / x.len().max(1) as f64).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().map(|s| s.abs()).fold(0.0, f32::max)
}

#[test]
fn library_banks_and_names_are_valid_unique_and_neutral() {
    assert_eq!(FACTORY_COUNT, 128);
    assert_eq!(PATCH_COUNT, 640);
    assert_eq!(BANK_COUNT, 28);
    assert_eq!(BANK_SIZES.iter().sum::<usize>(), PATCH_COUNT);
    assert_eq!(
        &BANK_NAMES[FACTORY_BANKS..],
        &["bass", "lead", "pad", "strings", "brass", "keys", "organ", "pluck", "bells", "synth", "arp/seq", "perc/fx"]
    );

    let mut seen = HashSet::new();
    let mut at = FACTORY_COUNT;
    for (bank_offset, &size) in BANK_SIZES[FACTORY_BANKS..].iter().enumerate() {
        assert!(size > 0, "empty library bank {}", BANK_NAMES[FACTORY_BANKS + bank_offset]);
        for slot in 0..size {
            let name = PATCH_NAMES[at];
            let label = PATCH_LABELS[at];
            assert!(!name.is_empty(), "patch {at} has empty name");
            assert!(name.is_ascii(), "patch {at} name {name:?} is not ASCII");
            assert!(seen.insert(name), "duplicate library name {name:?}");
            assert!(label.is_ascii(), "patch {at} label {label:?} is not ASCII");
            assert!(label.chars().count() <= 12, "patch {at} label {label:?} exceeds 12 columns");
            let prefix = format!("{:02} ", slot + 1);
            assert!(label.starts_with(&prefix), "patch {at} label {label:?} does not lead with {prefix:?}");
            assert_eq!(patch_index(patch_knob(at)), at);
            assert_eq!(discrete_label(P_PATCH, patch_knob(at)), Some(label));
            at += 1;
        }
    }
    assert_eq!(at, PATCH_COUNT);
}

#[test]
fn every_library_patch_loads_whole() {
    for index in library() {
        let p = params_for_patch_keeping(patch_knob(index), &PARAM_DEFAULTS);
        assert_eq!(patch_index(p[P_PATCH]), index);
        assert!(p.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)), "patch {index} out of range");
        assert_eq!(patch_hint(index), None);
    }
}

fn quick_check(quarter: usize) {
    let count = PATCH_COUNT - FACTORY_COUNT;
    let start = FACTORY_COUNT + quarter * count / 4;
    let end = FACTORY_COUNT + (quarter + 1) * count / 4;
    for (index, &name) in PATCH_NAMES.iter().enumerate().take(end).skip(start) {
        let (left, right) = render_chord(loaded(index), 0.75, 0.15);
        assert!(left.iter().chain(&right).all(|s| s.is_finite()), "{name} produced NaN/Inf");
        let level = rms(&left).max(rms(&right));
        assert!(level > 1.0e-4, "{name} is silent (rms {level:.6})");
        let p = peak(&left).max(peak(&right));
        assert!(p < 0.98, "{name} clipped (peak {p:.3})");
        let mean_l = left.iter().map(|&s| f64::from(s)).sum::<f64>() / left.len() as f64;
        let mean_r = right.iter().map(|&s| f64::from(s)).sum::<f64>() / right.len() as f64;
        assert!(mean_l.abs() < 0.05 * level + 5.0e-3, "{name} left DC offset {mean_l:.5}");
        assert!(mean_r.abs() < 0.05 * level + 5.0e-3, "{name} right DC offset {mean_r:.5}");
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

/// Full sound sweep over every library patch (`cargo test --release -p phosphor-dsp -- --ignored j106::tests::library::library_sweep`).
#[test]
#[ignore]
fn library_sweep() {
    let loudest_frame = |x: &[f32]| x.chunks(4_800).map(rms).fold(0.0, f64::max);
    let factory_top = (0..FACTORY_COUNT)
        .map(|i| loudest_frame(&render_chord(loaded(i), 1.5, 1.5).0))
        .fold(0.0, f64::max);
    let mut issues = Vec::new();
    for index in library() {
        let name = PATCH_NAMES[index];
        let (left, right) = render_chord(loaded(index), 1.5, 15.0);
        if !left.iter().chain(&right).all(|s| s.is_finite()) {
            issues.push(format!("{name}: non-finite"));
            continue;
        }
        let top = loudest_frame(&left).max(loudest_frame(&right));
        let over = 20.0 * (top / factory_top).log10();
        if over >= 3.5 {
            issues.push(format!("{name}: {over:.1} dB over factory loudest"));
        }
        if over <= -38.0 {
            issues.push(format!("{name}: {over:.1} dB under factory loudest"));
        }
        let pk = peak(&left).max(peak(&right));
        if pk >= 0.85 {
            issues.push(format!("{name}: peak {pk:.3}"));
        }
        let held = &left[..(1.5 * RATE) as usize];
        let mean = held.iter().map(|&s| f64::from(s)).sum::<f64>() / held.len() as f64;
        if mean.abs() >= 0.05 * rms(held) + 1.0e-4 {
            issues.push(format!("{name}: DC offset {mean:.5}"));
        }
        let tail = &left[left.len() - 4_800..];
        let tail_rms = rms(tail);
        if tail_rms >= 5.0e-2 * top + 1.0e-4 {
            issues.push(format!("{name}: tail {tail_rms:.5} vs top {top:.5}"));
        }
    }
    assert!(issues.is_empty(), "{} issues:\n{}", issues.len(), issues.join("\n"));
}
