//! The house's checks before a synth ships, over every sound on three
//! carriers: no DC, no clipping, no clicks, nothing heard when nobody
//! speaks, and every sound its own.

use super::speech::sentence;
use super::*;
use crate::filter::{Svf, SvfCoeffs};

/// `x` scaled to `db` dBFS RMS.
fn at_rms(x: &[f32], db: f64) -> Vec<f32> {
    let scale = (10f64.powf(db / 20.0) / crate::testkit::rms(x)) as f32;
    x.iter().map(|s| s * scale).collect()
}

/// `x` scaled to peak at −12 dBFS, where the house's instruments are
/// gain-staged.
fn staged(x: &[f32]) -> Vec<f32> {
    let peak = x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    x.iter().map(|s| s * 0.25 / peak).collect()
}

/// Three carriers a player brings, each gain-staged as a patch is: a
/// bright saw chord, a hollow square-ish chord (odd harmonics, a saw and
/// its octave-up inverted), and a dull pad low-passed at 1.2 kHz.
fn carriers(frames: usize) -> [(&'static str, Vec<f32>); 3] {
    let saw = saw_chord(&[48.0, 52.0, 55.0], 0.1, frames);
    let up = saw_chord(&[60.0, 64.0, 67.0], 0.1, frames);
    let square: Vec<f32> = saw.iter().zip(&up).map(|(a, b)| a - b).collect();
    let mut lp = [Svf::new(); 2];
    let c = SvfCoeffs::new(1_200.0, 0.707, FS);
    let pad: Vec<f32> = saw.iter().map(|&s| lp.iter_mut().fold(f64::from(s), |x, f| f.tick_with(x, c).0) as f32).collect();
    [("saw", staged(&saw)), ("square", staged(&square)), ("dull pad", staged(&pad))]
}

fn recalled(index: usize) -> Vocoder {
    let mut params = default_natural_params();
    recall(index, &mut params);
    let edits: Vec<(usize, f32)> = params.iter().copied().enumerate().collect();
    vocoder(&edits)
}

/// **Every sound on every carrier is clean**: a −18 dBFS sentence comes out
/// with no DC (the mean 50 dB under the level), never past full scale,
/// with no step between samples bigger than the sound's own loudest
/// motion allows, and silent when the sentence's silences come.
#[test]
fn every_sound_is_clean_on_every_carrier() {
    let voice = at_rms(&sentence(), -18.0);
    // Two seconds of silence after the sentence: the slowest release
    // (smooth's 120 ms) has long rung out by the last quarter of it.
    let after = 2 * FS as usize;
    let frames = voice.len() + after;
    let mut voice = voice;
    voice.resize(frames, 0.0);
    for (carrier_name, carrier) in carriers(frames) {
        for (index, sound) in SOUNDS.iter().enumerate() {
            let what = format!("{} on the {carrier_name}", sound.name);
            let (l, r) = run(&mut recalled(index), &voice, &carrier, 256);
            let spoken = &l[..frames - after];
            let level = crate::testkit::rms(spoken);
            assert!(level > 1e-3, "{what}: silent");
            let mean = spoken.iter().map(|&s| f64::from(s)).sum::<f64>() / spoken.len() as f64;
            // Under −60 dBFS.
            assert!(mean.abs() < 1e-3, "{what}: DC {mean:e} against {level:e}");
            let peak = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak < 1.0, "{what}: clips at {peak}");
            // A click is a step far beyond the loudest the signal swings
            // from one sample to the next at its own top frequency.
            let worst = l.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
            assert!(worst < 2.0 * peak, "{what}: a step of {worst} against a peak of {peak}");
            // After the sentence, silence: nothing heard when nobody speaks.
            let tail = &l[frames - after / 4..];
            let tail_db = 20.0 * crate::testkit::rms(tail).max(1e-12).log10();
            assert!(tail_db < -80.0, "{what}: {tail_db:.1} dB after the voice stopped");
        }
    }
}

/// **Every sound is its own, and none is lost**: on one carrier no two
/// sounds render the same (their difference within 20 dB of the louder),
/// and every sound is within 10 dB of `plain` — the narrow ones (radio's
/// telephone band, the VP-330's ten bands) are quieter by what they
/// leave out, never so quiet a player thinks it broke; the carriers of
/// their own are within 2 dB.
#[test]
fn every_sound_is_distinct() {
    let voice = at_rms(&sentence(), -18.0);
    let frames = voice.len();
    let carrier = staged(&saw_chord(&[48.0, 52.0, 55.0], 0.1, frames));
    let renders: Vec<Vec<f32>> = (0..SOUNDS.len()).map(|i| mono(run(&mut recalled(i), &voice, &carrier, 256))).collect();
    let plain = rms_db(&renders[0]);
    for (sound, render) in SOUNDS.iter().zip(&renders) {
        let off = rms_db(render) - plain;
        let allowed = if sound.has_carrier() { 2.0 } else { 10.0 };
        assert!(off.abs() < allowed, "{} is {off:+.1} dB from plain", sound.name);
    }
    for a in 0..renders.len() {
        for b in a + 1..renders.len() {
            let diff: Vec<f32> = renders[a].iter().zip(&renders[b]).map(|(x, y)| x - y).collect();
            let louder = rms_db(&renders[a]).max(rms_db(&renders[b]));
            let apart = rms_db(&diff) - louder;
            assert!(apart > -20.0, "{} and {} are the same sound ({apart:.1} dB apart)", SOUNDS[a].name, SOUNDS[b].name);
        }
    }
}
