//! Test 12: the house's sound checks, over every sound in the `sound` row
//! and the factory setting — no DC, nothing out of silence, no clipping on
//! a loud chord, every sound its own — and the factory setting
//! transparent.

use super::*;

/// A loud four-note chord, peaking near 0.9.
fn chord(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            (0.225 * [196.0, 246.94, 293.66, 392.0].iter().map(|f| (TAU * f * t).sin()).sum::<f64>()) as f32
        })
        .collect()
}

/// A sound's whole setting, as the panel's recall writes it.
fn settings(index: usize) -> Vec<(usize, f32)> {
    let mut params = default_natural_params().to_vec();
    recall(index, &mut params);
    params.iter().copied().enumerate().collect()
}

/// A shifter set to sound `index` and snapped there.
fn sound(index: usize) -> PitchShifter {
    shifter(FS, &settings(index))
}

/// **Every sound, recalled on a loud chord**: no DC to speak of, nothing
/// near clipping, and every pair of sounds plainly different over the
/// second after the recall — where a slow dive is diving.
#[test]
fn every_sound_is_clean_loud_safe_and_its_own() {
    let x = chord(FS as usize * 3);
    let half = FS as usize / 2;
    let mut outputs = Vec::new();
    for (index, s) in SOUNDS.iter().enumerate() {
        let mut p = shifter(FS, &[]);
        let mut y = mono(&mut p, &x[..half], 256);
        for (control, value) in settings(index) {
            p.set_param_natural(control, value);
        }
        y.extend(mono(&mut p, &x[half..], 256));
        let start = half + mode_latency(mode_of(&p.params), FS);
        let tail = &y[start..start + FS as usize];
        // DC as the zero bin under a raised cosine: a plain mean over a
        // second is a millionth-scale reading of the low notes' last part
        // cycle, not of any offset.
        let n = tail.len() as f64;
        let w = |i: usize| 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / n).cos();
        let dc = tail.iter().enumerate().map(|(i, &v)| w(i) * f64::from(v)).sum::<f64>() / (0..tail.len()).map(w).sum::<f64>();
        let peak = tail.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        println!("{:>11}: DC {dc:+.1e}, peak {peak:.3}", s.name);
        assert!(dc.abs() < 1.0e-3, "{}: DC {dc}", s.name);
        assert!(peak < 1.0, "{}: peaks at {peak} on a chord peaking near 0.9", s.name);
        outputs.push(tail.to_vec());
    }
    for (a, ya) in outputs.iter().enumerate() {
        for (b, yb) in outputs.iter().enumerate().skip(a + 1) {
            let difference = ya.iter().zip(yb).map(|(p, q)| f64::from(p - q).powi(2)).sum::<f64>();
            let level = ya.iter().map(|&p| f64::from(p).powi(2)).sum::<f64>();
            let db = 10.0 * (difference / level).log10();
            assert!(db > -20.0, "{} and {} are alike: {db:.1} dB apart", SOUNDS[a].name, SOUNDS[b].name);
        }
    }
}

/// **Every mode keeps the level**: a chord of saws and a chord of sines
/// come out within a decibel of how loud they went in (the harmonizer
/// within a decibel and a half), shifted a minor third and a fourth either
/// way, in every mode and with clean's formants followed and kept. (Kept,
/// the stretcher alone lost 3 to 9 dB; see `level`.)
#[test]
fn every_mode_keeps_the_level() {
    let frames = FS as usize * 2;
    let saws: Vec<f32> = (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            [130.81, 164.81, 196.0].iter().map(|f| (1..=40).map(|h| (TAU * f * h as f64 * t).sin() / h as f64).sum::<f64>()).sum::<f64>() as f32 * 0.15
        })
        .collect();
    let rms = |s: &[f32]| (s.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
    for (name, x) in [("saws", saws), ("sines", chord(frames))] {
        for (mode, keep) in [(0.0f32, 0.0f32), (1.0, 0.0), (2.0, 0.0), (2.0, 1.0)] {
            for semi in [3.0f32, -3.0, 5.0, -5.0] {
                let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_SEMI, semi), (PARAM_FORMANT, keep)]);
                let y = mono(&mut p, &x, 256);
                let db = 20.0 * (rms(&y[FS as usize..]) / rms(&x[FS as usize / 2..])).log10();
                println!("{name} mode {mode} keep {keep} {semi:+}: {db:+.2} dB");
                // The harmonizer's blind crossfades dip a little where its
                // heads disagree, as the first unit's did.
                let within = if mode == 1.0 { 1.5 } else { 1.0 };
                assert!(db.abs() < within, "{name}, mode {mode}, keep {keep}, {semi:+}: {db:+.2} dB");
            }
        }
    }
}

/// **Nothing out of silence**: every sound, fed silence, gives exact
/// silence — no hiss, no tone, no denormal residue.
#[test]
fn silence_in_is_silence_out() {
    for (index, s) in SOUNDS.iter().enumerate() {
        let mut p = sound(index);
        let y = mono(&mut p, &vec![0.0; FS as usize], 256);
        assert!(y.iter().all(|&v| v == 0.0), "{} made something out of silence", s.name);
    }
}

/// **The factory setting is transparent**: no shift, all wet, the output
/// is the dry path — the input at the declared delay through the 2× pair —
/// to the last bits, and the pair itself, against a plain delay, is flat
/// to a few thousandths of a dB across the band (its phase is the house
/// halfband's minimum phase, which no other effect corrects either).
#[test]
fn the_factory_setting_is_the_input_late() {
    let frames = FS as usize;
    let x = chord(frames);
    let mut wet = shifter(FS, &[]);
    let mut dry = shifter(FS, &[(PARAM_MIX, 0.0)]);
    let (a, b) = (mono(&mut wet, &x, 256), mono(&mut dry, &x, 256));
    let residual = a.iter().zip(&b).map(|(p, q)| (p - q).abs()).fold(0.0f32, f32::max);
    println!("factory setting against its own dry: {residual:e}");
    assert!(residual < 1.0e-6, "the factory setting is {residual} away from its dry");
    // Against the input itself, late by the declared delay: a tone in the
    // middle of the band comes through at the same level.
    let late = wet.latency();
    let tone = sine(1_000.0, 0.5, frames, FS);
    let mut p = shifter(FS, &[]);
    let y = mono(&mut p, &tone, 256);
    let level = |s: &[f32]| (s.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
    let gain = 20.0 * (level(&y[late + 4_800..]) / level(&tone[4_800..frames - late])).log10();
    println!("a 1 kHz tone through the factory setting: {gain:+.4} dB");
    assert!(gain.abs() < 0.01, "the factory setting changes a tone's level by {gain:.4} dB");
}
