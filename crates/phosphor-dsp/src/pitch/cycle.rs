//! Locked on: the newest period compared with the one before it.
//!
//! Once a voice is voiced its period moves little from one hop to the
//! next, so rather than a window as long as the lowest note the search
//! reads two periods of the voice's own length, at lags from 0.8 to 1.25
//! of the last period: `d(l)/e(l)`, the squared difference of the newest
//! `l` samples and the `l` before them over their energy. Two periods of a
//! high voice are a few milliseconds, so the reading lags the voice by
//! that and no more — which is what lets a hard tune take a vibrato out
//! with no look-ahead at all. A lag the comparison does not match well
//! lets go, and the acquiring search takes over.

use super::{floor_of, vertex, PitchTracker, Reading};

/// How recently the voice must have been voiced for the lock to hold,
/// seconds.
pub(super) const RECENT_S: f64 = 0.030;

/// The lags the lock searches, as fractions of the last period.
const NARROWEST: f64 = 0.8;
const WIDEST: f64 = 1.25;

/// The worst match the lock keeps. Strict: a lock that matches only
/// roughly may be on a formant's ringing rather than on the voice's
/// period — a high voice's first formant rings at about twice its pitch —
/// and the search, which sees every lag, decides that hop instead.
const MATCH: f64 = 0.08;

/// How much worse half the lag may match and still be the voice's period:
/// a rough voice's alternate periods differ, so its true period matches a
/// little worse than the two-period lag it slips onto.
const AS_WELL: f64 = 0.04;

/// The shortest full-rate window the lock refines over.
const LEAST_REFINE: usize = 64;

/// The full-rate window the lock refines over at coarse lag `lag`.
pub(super) fn refine_window(lag: usize, decimate: usize) -> usize {
    (lag * decimate).max(LEAST_REFINE)
}

/// The lock's reading, or `None` to search afresh.
pub(super) fn locked(t: &mut PitchTracker) -> Option<Reading> {
    let recent = t.clock.saturating_sub(t.voiced_at) < (RECENT_S * t.front.full_rate) as u64;
    if !(t.voiced && recent && t.period > 0.0) {
        return None;
    }
    let lo = ((t.period * NARROWEST).floor() as usize).max(t.shortest);
    let hi = ((t.period * WIDEST).ceil() as usize).min(t.longest);
    if lo >= hi {
        return None;
    }
    // The match at every lag from one under to one over, into the scratch.
    for l in lo - 1..=hi + 1 {
        t.diff[l] = matched(l, |back| t.front.coarse_at(back));
    }
    let found = (lo..=hi).min_by(|&a, &b| t.diff[a].total_cmp(&t.diff[b]))?;
    let decimate = t.front.decimate as f64;
    let mut full = (found as f64 + vertex(t.diff[found - 1], t.diff[found], t.diff[found + 1])) * decimate;
    // How good the match is, judged at the full rate: at a high pitch a
    // coarse period is a dozen samples, and a whole coarse lag half a
    // sample off the period reads a poor match of a perfect one.
    let dip = depth(t, full);
    if dip > MATCH {
        return None;
    }
    // Two periods match as well as one does, so a lock that slipped onto
    // twice the period would hold there for good: where half the lag
    // matches as well, the voice is an octave higher than the lock. Only
    // as well — a high voice's first formant near twice its pitch rings a
    // fair match at half the period too.
    if full / 2.0 > (t.shortest as f64 + 1.0) * decimate && depth(t, full / 2.0) <= dip + AS_WELL {
        full /= 2.0;
    }
    let centre = full.round() as usize;
    let reach = t.front.decimate + 2;
    let lags = (centre.saturating_sub(reach).max(2), centre + reach);
    let window = refine_window(centre / t.front.decimate, t.front.decimate);
    let period = t.front.refine(lags, window, window - 1 + lags.1);
    Some(t.heard(period, dip))
}

/// How well the newest samples match those a period of `lag` full-rate
/// samples before them, at the floor between the whole lags round it.
fn depth(t: &PitchTracker, lag: f64) -> f64 {
    let l = lag.round() as usize;
    let at = |l: usize| matched(l, |back| t.front.full_at(back));
    floor_of(at(l - 1), at(l), at(l + 1))
}

/// How well the newest `l` samples of a ring match the `l` before them:
/// the squared difference over the energy, 0 for a perfect period.
fn matched(l: usize, x: impl Fn(usize) -> f64) -> f64 {
    let (mut d, mut e) = (0.0, 0.0);
    for j in 0..l {
        let (a, b) = (x(j), x(j + l));
        d += (a - b) * (a - b);
        e += a * a + b * b;
    }
    if e > 0.0 { d / e } else { 1.0 }
}
