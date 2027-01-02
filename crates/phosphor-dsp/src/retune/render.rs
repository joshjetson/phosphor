//! A take sung again with its notes moved.
//!
//! The edits become a curve, a hop at a time: inside an edited note the
//! ratio that takes the pitch sung to the pitch wanted — its centre moved
//! by the note's cents, its drift round the centre scaled by the note's
//! drift — and outside every edit, and on the note's unvoiced hops, one.
//! The curve is smoothed over [`EDGE_S`], so a note's edge glides into its
//! new pitch the way a singer's would instead of stepping, and two edited
//! notes side by side hand over without a seam.
//!
//! Then only the stretches where the curve is not one are sung again, each
//! with [`MARGIN_S`] either side where the ratio is back to one; over the
//! margin the new sound fades in from the take over [`FADE_S`], where the
//! two are the same voice at the same pitch. Every other frame is copied:
//! a take with no edits renders to itself, bit for bit.

use phosphor_plugin::sample::SamplePcm;

use super::{midi_of, psola, spectral, Analysis, Curve, Edit, Engine};

/// How long a note's new pitch takes to come in and go, seconds.
pub(super) const EDGE_S: f64 = 0.015;
/// The take around an edited stretch that is sung again with it, seconds,
/// and the fade from the take into the new sound within that.
pub(super) const MARGIN_S: f64 = 0.040;
const FADE_S: f64 = 0.010;

/// A boxcar mean of `v` over `width` values, centred.
fn smoothed(v: &[f64], width: usize) -> Vec<f64> {
    let half = width / 2;
    let mut sums = vec![0.0; v.len() + 1];
    for (i, &x) in v.iter().enumerate() {
        sums[i + 1] = sums[i] + x;
    }
    (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(v.len()));
            (sums[b] - sums[a]) / (b - a) as f64
        })
        .collect()
}

/// The curve the edits ask for.
pub(super) fn curve(analysis: &Analysis, edits: &[Edit]) -> Curve {
    let c = &analysis.contour;
    let hops = c.hz.len();
    let (mut log_ratio, mut keep) = (vec![0.0; hops], vec![1.0; hops]);
    for edit in edits.iter().filter(|e| e.is_edit()) {
        let first = (edit.start as usize / c.hop).min(hops);
        let last = (edit.end as usize).div_ceil(c.hop).min(hops);
        for k in first..last {
            let hz = f64::from(c.hz[k]);
            log_ratio[k] = if analysis.chords {
                edit.cents / 1_200.0
            } else if hz > 0.0 {
                (edit.cents / 100.0 + (edit.drift - 1.0) * (midi_of(hz) - edit.centre)) / 12.0
            } else {
                // A breath or a consonant inside the note: left alone.
                0.0
            };
            keep[k] = if edit.formant { 1.0 } else { 0.0 };
        }
    }
    let width = ((EDGE_S * c.rate / c.hop as f64).round() as usize).max(1);
    // Twice, a triangle: the ratio's slope as well as its value has no step.
    let log_ratio = smoothed(&smoothed(&log_ratio, width), width);
    Curve { hop: c.hop as f64, log_ratio, keep: smoothed(&keep, width) }
}

/// The stretches, in hops `[a, b)`, where the curve moves the voice.
fn stretches(curve: &Curve) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (k, &lr) in curve.log_ratio.iter().enumerate() {
        if lr == 0.0 {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 == k => last.1 = k + 1,
            _ => out.push((k, k + 1)),
        }
    }
    out
}

/// `pcm` with `edits` sung into it, by the pitch `analysis` heard there.
/// `keep_going` hears the fraction done and answers `false` to stop; the
/// answer is then `None`. Offline.
#[must_use]
pub fn render(pcm: &SamplePcm, analysis: &Analysis, edits: &[Edit], keep_going: &mut dyn FnMut(f32) -> bool) -> Option<SamplePcm> {
    let channels = usize::from(pcm.channels.max(1));
    let frames = pcm.data.len() / channels;
    let rate = f64::from(pcm.sample_rate.max(1.0));
    let curve = curve(analysis, edits);
    let hop = analysis.contour.hop;
    // The stretches in frames, each with its margin, those that meet joined.
    let margin = (MARGIN_S * rate) as usize + spectral::FRAME;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (a, b) in stretches(&curve) {
        let (from, to) = ((a * hop).saturating_sub(margin), (b * hop + margin).min(frames));
        match spans.last_mut() {
            Some(last) if last.1 >= from => last.1 = to,
            _ => spans.push((from, to)),
        }
    }
    let mut data = pcm.data.clone();
    let made = |data| SamplePcm { data, channels: pcm.channels, sample_rate: pcm.sample_rate };
    if spans.is_empty() {
        return keep_going(1.0).then(|| made(data));
    }
    let engine = Engine::for_take(analysis.chords);
    let marks = (engine == Engine::Grains).then(|| psola::marks(&super::mono(pcm), rate, |f| analysis.contour.hz_at(f)));
    let lanes: Vec<Vec<f32>> = (0..channels).map(|ch| pcm.data.iter().skip(ch).step_by(channels).copied().collect()).collect();
    let fade = ((FADE_S * rate) as usize).max(1);
    let total: usize = spans.iter().map(|s| s.1 - s.0).sum();
    let mut done = 0usize;
    for &(from, to) in &spans {
        if !keep_going(done as f32 / total as f32) {
            return None;
        }
        for (ch, lane) in lanes.iter().enumerate() {
            let sung = match &marks {
                Some(marks) => psola::render(lane, marks, &curve, (from, to)),
                None => spectral::render(lane, &curve, (from, to)),
            };
            for (i, &new) in sung.iter().enumerate() {
                let f = from + i;
                // In from the take at the span's start, out at its end —
                // except at the ends of the take itself, where there is
                // nothing before or after to come from.
                let rise = if from == 0 { 1.0 } else { (i as f32 / fade as f32).min(1.0) };
                let fall = if to == frames { 1.0 } else { ((to - f) as f32 / fade as f32).min(1.0) };
                let e = rise.min(fall);
                data[f * channels + ch] = lane[f] * (1.0 - e) + new * e;
            }
        }
        done += to - from;
    }
    keep_going(1.0).then(|| made(data))
}
