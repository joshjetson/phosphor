//! Tune measured on the synthetic singers: each file one concern, each
//! test one of the plan's measurable targets, the numbers printed.

use super::*;
use crate::pitch::PitchTracker;
use crate::sung::{hz_midi, midi_hz, Note};

mod accuracy;
mod engineering;
mod follow;
mod hard;
mod hiss;
mod natural;
mod pass;
mod take_tests;

/// The session rate the tests run at.
const FS: f64 = 48_000.0;

/// C major, as a mask of pitch classes.
const C_MAJOR: u16 = 0b1010_1011_0101;
const CHROMATIC: u16 = 0x0FFF;

/// A Tune with `settings` written over the factory ones, as a session load
/// leaves one.
fn tune(settings: &[(usize, f32)]) -> Tune {
    let mut t = Tune::new(FS);
    for &(index, value) in settings {
        t.set_param_natural(index, value);
    }
    t.snap();
    t.reset();
    t
}

/// The hard tune: instant, no flex, no humanize; the note from the centre.
const HARD: [(usize, f32); 3] = [(PARAM_SPEED, 0.0), (PARAM_FLEX, 0.0), (PARAM_HUMANIZE, 0.0)];

/// A mono signal through both sides in blocks of `block`, the notes
/// `follow` throughout: the left out, and every hop.
fn run(t: &mut Tune, x: &[f32], follow: Follow, block: usize) -> (Vec<f32>, Vec<Hop>) {
    let (mut l, mut r) = (x.to_vec(), x.to_vec());
    let mut hops = Vec::new();
    for (lc, rc) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        t.process(lc, rc, follow, &mut |hop| hops.push(hop));
    }
    (l, hops)
}

/// The pitch of `y` a hop at a time, where voiced: (sample, hertz).
fn pitch_of(y: &[f32], range: Range) -> Vec<(usize, f64)> {
    let (lo, hi) = range.hertz();
    let mut tracker = PitchTracker::tracker(FS, lo, hi);
    y.iter().enumerate().filter_map(|(i, &v)| Some((i, tracker.push(f64::from(v))?.hz?))).collect()
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// The note in `mask` nearest a pitch, as a MIDI number.
fn nearest_note(hz: f64, mask: u16) -> f64 {
    let m = hz_midi(hz);
    let base = m.round() as i32;
    (base - 6..=base + 6).filter(|n| mask & (1 << n.rem_euclid(12)) != 0).min_by(|a, b| (m - f64::from(*a)).abs().total_cmp(&(m - f64::from(*b)).abs())).map_or(m, f64::from)
}

/// The median and 95th percentile of `values`' sizes.
fn median_p95(mut values: Vec<f64>) -> (f64, f64) {
    values.iter_mut().for_each(|v| *v = v.abs());
    values.sort_by(f64::total_cmp);
    let at = |q: f64| values.get(((values.len() as f64 * q) as usize).min(values.len().saturating_sub(1))).copied().unwrap_or(f64::NAN);
    (at(0.5), at(0.95))
}

/// A note held with nothing else about it.
fn plain(start: f64, dur: f64, midi: f64) -> Note {
    Note { start, dur, midi, off: 0.0, scoop: 0.0, vibrato: 0.0, vowel: 0, fricative: 0.0, glide: 0.0 }
}

/// The hertz a MIDI number sounds at.
fn hz(m: f64) -> f64 {
    midi_hz(m)
}
