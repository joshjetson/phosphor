//! How the take editor's work is scored against what was sung.

use phosphor_plugin::sample::SamplePcm;
use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

use super::super::{analyse, midi_of, psola, render, spectral, Analysis, Contour, Detected, Edit, Engine};
use super::FS;
use crate::sung::{hz_midi, Note, Sung};

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

pub struct ContourScore {
    pub gross: f64,
    pub octave: f64,
    pub median: f64,
    pub recall: f64,
}

/// Every hop meant voiced for 10 ms either side, against what was meant
/// there: how many are more than a semitone off, how many of those by an
/// octave, the median error, and how many were heard voiced at all.
pub fn contour(c: &Contour, sung: &Sung) -> ContourScore {
    let guard = (0.010 * FS) as usize;
    let (mut meant, mut heard, mut gross, mut octave, mut errors) = (0usize, 0usize, 0usize, 0usize, Vec::new());
    for (k, &hz) in c.hz.iter().enumerate() {
        let f = k * c.hop;
        if f < guard || f + guard >= sung.f0.len() || sung.f0[f - guard..f + guard].contains(&0.0) {
            continue;
        }
        meant += 1;
        if hz <= 0.0 {
            continue;
        }
        heard += 1;
        let off = (midi_of(f64::from(hz)) - hz_midi(sung.f0[f])) * 100.0;
        if off.abs() > 100.0 {
            gross += 1;
            octave += usize::from(((off.abs() - 1_200.0).abs()) < 100.0);
        } else {
            errors.push(off.abs());
        }
    }
    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    ContourScore { gross: pct(gross, heard), octave: pct(octave, heard), median: median(errors), recall: pct(heard, meant) }
}

pub struct NoteScore {
    pub matched: usize,
    pub extra: usize,
    pub centre_mean: f64,
    pub centre_max: f64,
    pub onset_mean: f64,
    pub onset_max: f64,
    pub end_mean: f64,
    pub end_max: f64,
}

/// The frames a detected note's centre is measured over: past its first
/// fifth (and 40 ms), short of its last tenth — the notes' own rule.
fn body(n: &Detected) -> std::ops::Range<usize> {
    let (a, b) = (n.start as usize, n.end as usize);
    let len = b - a;
    let head = (len / 5).max((0.04 * FS) as usize).min(len / 2);
    a + head..b - len / 10
}

/// The detected notes against the sung ones, matched by overlap one to
/// one: how many found, how many extra, how far each centre is from the
/// pitch the voice was sung round over the same frames, and how far each
/// start and end is from where the note's voice began and ended.
pub fn notes(found: &[Detected], sung_notes: &[Note], sung: &Sung) -> NoteScore {
    let mut taken = vec![false; found.len()];
    let (mut centres, mut onsets, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    for note in sung_notes {
        let (s0, s1) = (((note.start + note.fricative) * FS) as u64, ((note.start + note.dur) * FS) as u64);
        let overlap = |d: &Detected| d.end.min(s1).saturating_sub(d.start.max(s0));
        let Some(i) = (0..found.len()).filter(|&i| !taken[i]).max_by_key(|&i| overlap(&found[i])) else { continue };
        let d = found[i];
        if overlap(&d) * 2 < (d.end - d.start).min(s1 - s0) {
            continue;
        }
        taken[i] = true;
        let meant: Vec<f64> = body(&d).filter(|&f| sung.f0[f] > 0.0).map(|f| hz_midi(sung.f0[f])).collect();
        centres.push(((d.centre - median(meant)) * 100.0).abs());
        onsets.push((d.start as f64 - s0 as f64).abs() / FS * 1_000.0);
        ends.push((d.end as f64 - s1 as f64).abs() / FS * 1_000.0);
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let most = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
    NoteScore {
        matched: centres.len(),
        extra: taken.iter().filter(|t| !**t).count(),
        centre_mean: mean(&centres),
        centre_max: most(&centres),
        onset_mean: mean(&onsets),
        onset_max: most(&onsets),
        end_mean: mean(&ends),
        end_max: most(&ends),
    }
}

/// The pitch's spread round its median over a note's body, cents RMS.
pub fn spread(c: &Contour, note: Detected) -> f64 {
    let m: Vec<f64> = body(&note).step_by(c.hop).filter_map(|f| c.hz_at(f as f64)).map(midi_of).collect();
    let centre = median(m.clone());
    (m.iter().map(|v| ((v - centre) * 100.0).powi(2)).sum::<f64>() / m.len().max(1) as f64).sqrt()
}

/// The take with `edits` sung in by one engine throughout, mono: what the
/// measurements compare the engines by.
pub fn render_with(take: &SamplePcm, a: &Analysis, edits: &[Edit], engine: Engine) -> SamplePcm {
    let curve = render::curve(a, edits);
    let frames = take.data.len();
    let data = match engine {
        Engine::Grains => {
            let marks = psola::marks(&take.data, FS, |f| a.contour.hz_at(f));
            psola::render(&take.data, &marks, &curve, (0, frames))
        }
        Engine::Spectral => spectral::render(&take.data, &curve, (0, frames)),
    };
    SamplePcm { data, channels: 1, sample_rate: take.sample_rate }
}

/// Where `out`'s notes landed against `a`'s moved by `semis`: the median
/// of how far each is from its aim, cents.
pub fn landed(out: &SamplePcm, a: &Analysis, semis: f64) -> f64 {
    let again = analyse(out, &mut |_| true).unwrap();
    let offs: Vec<f64> = a
        .notes
        .iter()
        .filter_map(|n| {
            let found = again.notes.iter().max_by_key(|m| m.end.min(n.end).saturating_sub(m.start.max(n.start)))?;
            Some(((found.centre - n.centre - semis) * 100.0).abs())
        })
        .collect();
    median(offs)
}

/// A frame's spectral envelope, dB: its cepstrum's first 30 terms.
fn envelope(x: &[f32], at: usize, planner: &mut FftPlanner<f64>) -> Vec<f64> {
    const N: usize = 2_048;
    let (forward, inverse) = (planner.plan_fft_forward(N), planner.plan_fft_inverse(N));
    let mut b: Vec<Complex<f64>> = (0..N)
        .map(|i| {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N as f64).cos();
            Complex::new(f64::from(*x.get(at + i).unwrap_or(&0.0)) * w, 0.0)
        })
        .collect();
    forward.process(&mut b);
    let mut c: Vec<Complex<f64>> = b.iter().map(|z| Complex::new((z.norm() + 1.0e-9).ln(), 0.0)).collect();
    inverse.process(&mut c);
    for (k, v) in c.iter_mut().enumerate() {
        if k.min(N - k) > 30 {
            *v = Complex::new(0.0, 0.0);
        }
    }
    forward.process(&mut c);
    (0..N / 2).map(|k| 20.0 / std::f64::consts::LN_10 * c[k].re / N as f64).collect()
}

/// The plan's envelope distance: the mean |dB| between two sounds'
/// envelopes from 200 Hz to 5 kHz, their levels taken out, over every
/// frame voiced all through in `f0`.
pub fn envelope_distance(a: &[f32], b: &[f32], f0: &[f64]) -> f64 {
    let mut planner = FftPlanner::new();
    let (lo, hi) = ((200.0 / FS * 2_048.0) as usize, (5_000.0 / FS * 2_048.0) as usize);
    let (mut total, mut frames) = (0.0, 0);
    let mut t = 4_096;
    while t + 4_096 < a.len().min(b.len()) {
        if f0[t..t + 2_048].iter().all(|&f| f > 0.0) {
            let (ea, eb) = (envelope(a, t, &mut planner), envelope(b, t, &mut planner));
            let d: Vec<f64> = (lo..hi).map(|q| ea[q] - eb[q]).collect();
            let level = d.iter().sum::<f64>() / d.len() as f64;
            total += d.iter().map(|v| (v - level).abs()).sum::<f64>() / d.len() as f64;
            frames += 1;
        }
        t += 1_024;
    }
    total / f64::from(frames.max(1))
}
