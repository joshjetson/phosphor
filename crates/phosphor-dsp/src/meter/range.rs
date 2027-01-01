//! Loudness range, after EBU Tech 3342: how far apart a song's quiet and
//! loud stretches sit, in LU.
//!
//! Read from the short-term (3 s) loudness taken every 100 ms. Readings
//! under −70 LUFS are silence and do not count; of the rest, those more
//! than 20 LU under their power mean are fades and pauses and do not count
//! either. The range is the spread between the 10th and the 95th
//! percentile of what is left — so one quiet intro bar or one loud hit
//! does not decide it.

use super::kweight::{lufs_of, ABSOLUTE_GATE_LUFS};

/// Short-term readings this far under their mean are left out.
const RELATIVE_GATE_LU: f64 = -20.0;

/// The percentiles the range spans.
const LOW: f64 = 0.10;
const HIGH: f64 = 0.95;

/// The loudness range of a stream whose short-term window had the mean
/// K-weighted `energies` given, in order; `None` when nothing in it was
/// loud enough to measure.
pub(crate) fn loudness_range(energies: &[f64]) -> Option<f64> {
    let floor = 10f64.powf((ABSOLUTE_GATE_LUFS + 0.691) / 10.0);
    let audible: Vec<f64> = energies.iter().copied().filter(|&e| e > floor).collect();
    if audible.is_empty() {
        return None;
    }
    let mean = lufs_of(audible.iter().sum::<f64>() / audible.len() as f64);
    let gate = mean + RELATIVE_GATE_LU;
    let mut kept: Vec<f64> = audible.into_iter().map(lufs_of).filter(|&l| l > gate).collect();
    if kept.is_empty() {
        return None;
    }
    kept.sort_by(f64::total_cmp);
    // Nearest rank over the sorted readings.
    let at = |p: f64| kept[((kept.len() - 1) as f64 * p).round() as usize];
    Some(at(HIGH) - at(LOW))
}
