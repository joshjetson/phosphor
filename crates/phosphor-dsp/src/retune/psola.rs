//! TD-PSOLA (Moulines and Charpentier, 1990) on a whole recording: the
//! voice cut into two-period grains at its pitch marks, one a period, and
//! laid back at the new period.
//!
//! A grain is a single pulse of the voice ringing through the throat, so
//! laying the same grains closer together raises the pitch and leaves the
//! ringing — the formants — where they were: the voice is the same voice
//! a few notes higher. Squeezing each grain by the ratio as well moves the
//! formants with the pitch, a tape's way, for a note whose formant is not
//! kept.
//!
//! Offline, the marks are exact: every period found from the recording's
//! contour, each settled on the largest peak near where the last one
//! predicts — the live path must guess one period ahead, this one knows.
//! The grain for a new mark is the nearest old one, before or after.

use super::{hermite, Curve};

/// Where there is no voice, grains this long, seconds, kept as they are.
const UNVOICED_S: f64 = 0.005;

/// One pitch mark.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark {
    pub at: usize,
    /// The period there, frames.
    pub period: f64,
    pub voiced: bool,
}

/// Every mark of `mono`, whose pitch at a frame `pitch` answers (hertz,
/// `None` where unvoiced), at `rate`.
pub(crate) fn marks(mono: &[f32], rate: f64, pitch: impl Fn(f64) -> Option<f64>) -> Vec<Mark> {
    let n = mono.len();
    let unvoiced = UNVOICED_S * rate;
    let mut marks = Vec::new();
    let mut t = 0usize;
    let mut was_voiced = false;
    while t < n {
        let here = pitch(t as f64);
        let period = here.map_or(unvoiced, |hz| rate / hz);
        let voiced = here.is_some();
        // A voice coming in: its first mark on the largest peak of its
        // first period, so every mark after it sits at the same place in
        // its pulse.
        let at = if voiced && !was_voiced {
            peak(mono, t, t + period as usize)
        } else {
            t
        };
        marks.push(Mark { at, period, voiced });
        was_voiced = voiced;
        let next = at as f64 + period;
        let guess = next.round() as usize;
        if guess >= n {
            break;
        }
        t = if voiced && pitch(next).is_some() {
            let reach = (period / 4.0) as usize;
            peak(mono, guess.saturating_sub(reach), (guess + reach + 1).min(n))
        } else {
            guess
        }
        .max(at + 1);
    }
    marks
}

/// The frame of the largest sample in `[a, b)`.
fn peak(x: &[f32], a: usize, b: usize) -> usize {
    (a..b.min(x.len()).max(a + 1)).max_by(|&i, &j| x.get(i).copied().unwrap_or(0.0).total_cmp(&x.get(j).copied().unwrap_or(0.0))).unwrap_or(a)
}

/// `channel`'s frames `[from, to)` of `pcm`, laid out by the marks to the
/// ratio `curve` asks: the new sound over those frames, summed where the
/// grains overlap and levelled where they overlap more than once.
pub(crate) fn render(x: &[f32], marks: &[Mark], curve: &Curve, (from, to): (usize, usize)) -> Vec<f32> {
    let len = to - from;
    let (mut y, mut norm) = (vec![0.0f64; len], vec![0.0f64; len]);
    // The first analysis mark at or past the span, and the one before it.
    let Some(first) = marks.iter().position(|m| m.at >= from) else { return x[from..to].to_vec() };
    let mut ts = marks[first.saturating_sub(1)].at as f64;
    let mut near = first.saturating_sub(1);
    while ts < to as f64 {
        let t = ts.round() as usize;
        // The nearest analysis mark, either side.
        while near + 1 < marks.len() && marks[near + 1].at.abs_diff(t) <= marks[near].at.abs_diff(t) {
            near += 1;
        }
        let mark = marks[near];
        let (ratio, keep) = if mark.voiced { curve.at(t as f64) } else { (1.0, 1.0) };
        // How much each grain is squeezed: not at all for a formant kept,
        // by the ratio itself for one that moves with the pitch.
        let formant = ratio.powf(1.0 - keep);
        let half = (mark.period / formant).max(2.0);
        let reach = half.ceil() as isize;
        for k in -reach..=reach {
            let o = t as isize + k;
            let Some(slot) = usize::try_from(o - from as isize).ok().filter(|&s| s < len) else { continue };
            let w = k as f64 / half;
            if w.abs() >= 1.0 {
                continue;
            }
            let w = 0.5 + 0.5 * (std::f64::consts::PI * w).cos();
            y[slot] += hermite(x, mark.at as f64 + k as f64 * formant) * w;
            norm[slot] += w;
        }
        // On to the next new mark: the old marks' own spacing there, over
        // the ratio — so a ratio of one lays every grain back where it was
        // cut from, and the voice is untouched.
        let spacing = marks.get(near + 1).map_or(mark.period, |next| (next.at - mark.at) as f64);
        ts += if mark.voiced { spacing / ratio } else { spacing };
    }
    // Where grains overlap more than once — a pitch raised — the level is
    // held; where they overlap less, nothing is boosted out of a gap.
    y.iter().zip(&norm).map(|(&v, &w)| (v / w.max(1.0)) as f32).collect()
}
