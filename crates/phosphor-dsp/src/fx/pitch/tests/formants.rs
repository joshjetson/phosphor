//! Test 4: the formants. Clean mode either moves them with the pitch, as
//! tape does — the varispeed voice, bigger and darker down, smaller and
//! brighter up — or keeps them where they were, the same voice in a new
//! key.
//!
//! The voice is a pulse train through three resonators, an "ah": formants
//! at 700, 1220 and 2600 Hz. Each formant is placed by a parabola through
//! the loudest harmonic near it and its two neighbours, and the control is
//! the ideal — the voice synthesised outright at the new pitch, its
//! formants where they should be — placed by the same instrument, so the
//! instrument's own lean cancels.

use super::meter::{power, N};
use super::*;

const FORMANTS: [(f64, f64); 3] = [(700.0, 110.0), (1_220.0, 120.0), (2_600.0, 160.0)];
const PITCH: f64 = 110.0;

/// The voice at `f0`, its formants scaled by `scale`, `frames` long.
fn voice(f0: f64, scale: f64, frames: usize) -> Vec<f32> {
    // Two-pole resonators in cascade on a band-limited pulse train.
    let coefficients: Vec<(f64, f64, f64)> = FORMANTS
        .iter()
        .map(|&(f, bw)| {
            let radius = (-std::f64::consts::PI * bw * scale / FS).exp();
            (2.0 * radius * (TAU * f * scale / FS).cos(), -radius * radius, 1.0 - radius)
        })
        .collect();
    let mut state = [(0.0f64, 0.0f64); 3];
    let harmonics = (16_000.0 / f0) as usize;
    let raw: Vec<f64> = (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            // Resonators in parallel, each fed the pulse train.
            let x = (1..=harmonics).map(|h| (TAU * f0 * h as f64 * t).cos()).sum::<f64>() / harmonics as f64;
            coefficients
                .iter()
                .zip(state.iter_mut())
                .map(|(&(a1, a2, gain), (y1, y2))| {
                    let y = gain.mul_add(x, a1.mul_add(*y1, a2 * *y2));
                    (*y2, *y1) = (*y1, y);
                    y
                })
                .sum()
        })
        .collect();
    let top = raw.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    raw.iter().map(|v| (0.4 * v / top) as f32).collect()
}

/// Where each formant sits in `y`, a voice whose pitch is `f0`, each
/// looked for within a quarter of where `scale` says it should be.
fn formants(y: &[f32], f0: f64, scale: f64) -> [f64; 3] {
    let spectrum = power(y);
    let bin = |f: f64| (f * N as f64 / FS).round() as usize;
    let level = |k: usize| {
        let centre = bin(f0 * k as f64);
        spectrum[centre - 3..=centre + 3].iter().copied().fold(0.0, f64::max).max(1e-30).ln()
    };
    FORMANTS.map(|(f, _)| {
        // The loudest harmonic within a quarter of where the formant is
        // looked for, then the parabola's vertex through it and its
        // neighbours.
        let f = f * scale;
        let (lo, hi) = ((f * 0.75 / f0).ceil() as usize, (f * 1.25 / f0).floor() as usize);
        let top = (lo.max(2)..=hi).max_by(|&a, &b| level(a).total_cmp(&level(b))).unwrap();
        let (a, b, c) = (level(top - 1), level(top), level(top + 1));
        (top as f64 + 0.5 * (a - c) / (a - 2.0 * b + c)) * f0
    })
}

/// The formants of the voice shifted `semi` through clean with the formant
/// switch at `keep`, against the ideal's.
fn shifted(semi: f32, keep: bool) -> ([f64; 3], [f64; 3]) {
    let mut p = shifter(FS, &[(PARAM_MODE, 2.0), (PARAM_SEMI, semi), (PARAM_FORMANT, f32::from(u8::from(keep)))]);
    let frames = p.latency() + N + FS as usize / 2;
    let ratio = (f64::from(semi) / 12.0).exp2();
    let y = mono(&mut p, &voice(PITCH, 1.0, frames), 512);
    let scale = if keep { 1.0 } else { ratio };
    let ideal = voice(PITCH * ratio, scale, N + FS as usize / 2);
    (formants(&y, PITCH * ratio, scale), formants(&ideal, PITCH * ratio, scale))
}

/// **Kept**: shifted three and five semitones either way, the second and
/// third formants stay within 3% of where the same voice at the new pitch
/// has them. The first, with only four or five harmonics under it, is
/// placed less sharply by the stretcher's envelope (its maker says as
/// much: formants "not as sharp as monophonic algorithms"): measured within
/// 7%, held to 8%.
#[test]
fn clean_keeps_the_formants_where_they_were() {
    let all: Vec<_> = [5.0f32, -5.0, 3.0, -3.0].iter().map(|&s| (s, shifted(s, true))).collect();
    for (semi, (got, want)) in &all {
        println!("keep {semi:+}: {got:.0?} Hz against {want:.0?}");
    }
    for (semi, (got, want)) in all {
        for (index, (g, w)) in got.iter().zip(&want).enumerate() {
            let within = if index == 0 { 0.08 } else { 0.03 };
            assert!((g / w - 1.0).abs() <= within, "keep {semi:+}: formant {} at {g:.0} Hz, not {w:.0}", index + 1);
        }
    }
}

/// **Followed**: the formants move with the pitch, within 3%, as tape's do.
#[test]
fn clean_moves_the_formants_with_the_pitch_by_default() {
    for semi in [5.0f32, -5.0] {
        let (got, want) = shifted(semi, false);
        println!("follow {semi:+}: {got:.0?} Hz against {want:.0?}");
        for (g, w) in got.iter().zip(&want) {
            assert!((g / w - 1.0).abs() <= 0.03, "follow {semi:+}: a formant at {g:.0} Hz, not {w:.0}");
        }
    }
}

/// The level of every harmonic from the second to the thirtieth, in dB.
fn harmonic_levels(y: &[f32], f0: f64) -> Vec<f64> {
    let spectrum = power(y);
    (2..=30)
        .map(|k| {
            let centre = (f0 * k as f64 * N as f64 / FS).round() as usize;
            10.0 * spectrum[centre - 3..=centre + 3].iter().copied().fold(0.0, f64::max).max(1e-30).log10()
        })
        .collect()
}

/// How far apart two sets of levels are: the root mean square difference,
/// in dB, with the overall level taken out.
fn apart(a: &[f64], b: &[f64]) -> f64 {
    let offset = a.iter().zip(b).map(|(x, y)| x - y).sum::<f64>() / a.len() as f64;
    (a.iter().zip(b).map(|(x, y)| (x - y - offset).powi(2)).sum::<f64>() / a.len() as f64).sqrt()
}

/// **Kept and followed are two voices**: each setting's harmonics stand far
/// nearer the ideal it promises than the other one.
#[test]
fn kept_and_followed_are_different_voices() {
    for semi in [5.0f32, -5.0] {
        let ratio = (f64::from(semi) / 12.0).exp2();
        let f0 = PITCH * ratio;
        let run = |keep: bool| {
            let mut p = shifter(FS, &[(PARAM_MODE, 2.0), (PARAM_SEMI, semi), (PARAM_FORMANT, f32::from(u8::from(keep)))]);
            let frames = p.latency() + N + FS as usize / 2;
            harmonic_levels(&mono(&mut p, &voice(PITCH, 1.0, frames), 512), f0)
        };
        let ideal = |scale: f64| harmonic_levels(&voice(f0, scale, N + FS as usize / 2), f0);
        let (kept, followed) = (run(true), run(false));
        let (ideal_kept, ideal_followed) = (ideal(1.0), ideal(ratio));
        let (k_near, k_far) = (apart(&kept, &ideal_kept), apart(&kept, &ideal_followed));
        let (f_near, f_far) = (apart(&followed, &ideal_followed), apart(&followed, &ideal_kept));
        let offset = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x - y).sum::<f64>() / a.len() as f64;
        println!(
            "{semi:+}: kept {k_near:.1} dB from its ideal, {k_far:.1} from the other; followed {f_near:.1} and {f_far:.1}; levels against the ideals: kept {:+.1} dB, followed {:+.1} dB",
            offset(&kept, &ideal_kept),
            offset(&followed, &ideal_followed)
        );
        assert!(k_near + 3.0 < k_far, "{semi:+}: kept is no nearer its own ideal");
        assert!(f_near + 3.0 < f_far, "{semi:+}: followed is no nearer its own ideal");
    }
}
