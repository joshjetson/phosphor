//! YIN over the coarse ring: the difference function
//! `d(τ) = Σ (xⱼ − xⱼ₊τ)²`, its cumulative-mean normalisation
//! `d′(τ) = d(τ)·τ / Σₖ₌₁..τ d(k)`, and two ways of choosing a lag from it —
//! the first dip under the threshold (the follower), or the dip nearest
//! the last pitch among the good ones (the tracker's search).

use super::{vertex, PitchTracker, Reading};

/// YIN's threshold on the normalised difference.
const THRESHOLD: f64 = 0.15;

/// How recently a pitch must have been heard for the search to prefer a
/// lag near it, seconds.
pub(super) const RECENT_S: f64 = 0.080;

/// How near the last period a dip must be to count as the same voice, in
/// octaves either way: a third or so, what a singer moves in a hop or two.
const NEAR_OCTAVES: f64 = 0.3;
/// How much shallower than the chosen dip a dip near the last period may
/// be and still be preferred: the tie-break that keeps YIN off the octave
/// below when the true period's dip is a little shallow for a hop.
const TIE: f64 = 0.06;
/// How much shallower than the deepest dip the first may be and still be
/// taken for the period.
const NEARLY: f64 = 0.08;

/// A voice becomes voiced under the first, and stays voiced under the
/// second: a breathy note does not flicker off on one rough window.
const VOICING_ON: f64 = 0.20;
const VOICING_KEEP: f64 = 0.40;

/// The longest window the search refines over at the full rate.
const MOST_REFINE: usize = 2048;

/// The full-rate window the search refines over, for a coarse `window`.
pub(super) fn refine_window(window: usize, decimate: usize) -> usize {
    (window * decimate).min(MOST_REFINE)
}

/// `d′(τ)` for `τ` in `1..=longest` into the tracker's scratch, over the
/// `newest` `window` samples each against the one `τ` before it, or, as
/// YIN has it, the oldest `window` of the newest `window + longest` each
/// against the one `τ` after it; `stop` is asked after each lag and ends
/// the walk early. Answers the last lag written.
fn normalised(t: &mut PitchTracker, (window, longest): (usize, usize), newest: bool, mut stop: impl FnMut(usize, &[f64]) -> bool) -> usize {
    let start = window + longest;
    t.diff[0] = 0.0;
    let mut running = 0.0;
    for tau in 1..=longest {
        let mut d = 0.0;
        for j in 0..window {
            let e = if newest {
                t.front.coarse_at(j) - t.front.coarse_at(j + tau)
            } else {
                t.front.coarse_at(start - j) - t.front.coarse_at(start - j - tau)
            };
            d += e * e;
        }
        running += d;
        t.diff[tau] = if running > 0.0 { d * tau as f64 / running } else { 1.0 };
        if stop(tau, &t.diff) {
            return tau;
        }
    }
    longest
}

/// The follower's choice: the first dip under the threshold, followed
/// down to its floor. `None` when the window is silent or has no dip.
pub(super) fn first_dip(t: &mut PitchTracker) -> Option<(usize, f64)> {
    let (window, longest, shortest) = (t.window, t.longest.min(t.diff.len() - 1), t.shortest);
    let start = window + longest;
    let mut energy = 0.0;
    for j in 0..window {
        energy += t.front.coarse_at(start - j).powi(2);
    }
    if energy < t.gate {
        return None;
    }
    let mut found = None;
    normalised(t, (window, longest), false, |tau, diff| {
        if found.is_none() && tau >= shortest && diff[tau] < THRESHOLD {
            found = Some(tau);
        }
        // Followed down to its floor, then done.
        if let Some(at) = found {
            if tau > at && diff[tau] > diff[tau - 1] {
                found = Some(tau - 1);
                return true;
            }
        }
        false
    });
    let coarse = found.filter(|&t| t >= shortest && t < longest)?;
    Some((coarse, t.diff[coarse]))
}

/// The tracker's search: every dip of `d′` in range, the first under the
/// threshold as YIN would choose, and — when a pitch was heard recently —
/// the plausible dip that costs least once nearness to it is counted.
pub(super) fn search(t: &mut PitchTracker) -> Reading {
    let (window, longest, shortest) = (t.window, t.longest, t.shortest);
    // On the newest samples, as the lock reads them, so a search in the
    // middle of a glide hears where the voice is, not where it was a
    // window ago. The follower keeps YIN's own, bit for bit.
    normalised(t, (window, longest + 1), true, |_, _| false);
    let d = &t.diff;
    let dips = || (shortest..=longest).filter(|&tau| d[tau] < d[tau - 1] && d[tau] <= d[tau + 1]);
    let Some(lowest) = dips().min_by(|&a, &b| d[a].total_cmp(&d[b])) else {
        t.voiced = false;
        return Reading { hz: None, clarity: 0.0 };
    };
    // The first dip that is nearly as good as the best: a low voice's
    // first formant rings a dip at its own short period, under YIN's
    // threshold yet well short of the true period's depth.
    let first = dips().find(|&tau| d[tau] < THRESHOLD.min(d[lowest] + NEARLY));
    let mut pick = first.unwrap_or(lowest);
    let recent = t.clock.saturating_sub(t.voiced_at) < (RECENT_S * t.front.full_rate) as u64 && t.period > 0.0;
    if recent {
        let near = dips().filter(|&tau| (tau as f64 / t.period).log2().abs() < NEAR_OCTAVES).min_by(|&a, &b| d[a].total_cmp(&d[b]));
        if let Some(near) = near.filter(|&near| d[near] <= d[pick] + TIE) {
            pick = near;
        }
    }
    let dip = d[pick];
    let voiced = dip < if t.voiced { VOICING_KEEP } else { VOICING_ON };
    if !voiced {
        t.voiced = false;
        return Reading { hz: None, clarity: 1.0 - d[lowest] };
    }
    let coarse = pick as f64 + vertex(d[pick - 1], dip, d[pick + 1]);
    let decimate = t.front.decimate;
    let centre = (coarse * decimate as f64).round() as usize;
    let reach = decimate + 2;
    let lags = (centre.saturating_sub(reach).max(2), centre + reach);
    let refine = refine_window(window, decimate);
    let period = t.front.refine(lags, refine, refine - 1 + lags.1);
    t.heard(period, dip)
}
