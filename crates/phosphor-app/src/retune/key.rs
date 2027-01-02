//! The key a take sounds in: what the take editor offers the song when the
//! song has none, or another.
//!
//! The notes' pitch classes, each weighted by how long it is sung, against
//! the Krumhansl–Kessler key profiles (Krumhansl 1990: how well each note
//! of the twelve fits a major or a minor key, as listeners rated it) in
//! every key: the key whose profile the take correlates with best.

use super::PitchNote;
use crate::chords::SongKey;

/// How well each degree above the tonic fits, as listeners rated it.
const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

/// Fewer notes, or fewer different ones, than this say too little to name
/// a key.
const LEAST_NOTES: usize = 4;
const LEAST_CLASSES: usize = 3;

/// Pearson's correlation of two profiles.
fn correlation(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let (ma, mb) = (a.iter().sum::<f64>() / 12.0, b.iter().sum::<f64>() / 12.0);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma).powi(2);
        bb += (y - mb).powi(2);
    }
    if aa == 0.0 || bb == 0.0 { 0.0 } else { ab / (aa * bb).sqrt() }
}

/// The key `notes` sound in, as they sound now — a major or a minor —
/// or `None` when there are too few of them to say.
#[must_use]
pub fn of_notes(notes: &[PitchNote]) -> Option<SongKey> {
    let mut weight = [0.0f64; 12];
    for n in notes {
        weight[(n.pitch().round() as i64).rem_euclid(12) as usize] += (n.end - n.start) as f64;
    }
    if notes.len() < LEAST_NOTES || weight.iter().filter(|&&w| w > 0.0).count() < LEAST_CLASSES {
        return None;
    }
    let mut best = (f64::MIN, SongKey::C_MAJOR);
    for tonic in 0..12u8 {
        let rotated: [f64; 12] = std::array::from_fn(|i| weight[(i + usize::from(tonic)) % 12]);
        // The major key first, so a tie names the major.
        for (scale, profile) in [(0, &MAJOR), (1, &MINOR)] {
            let r = correlation(&rotated, profile);
            if r > best.0 {
                best = (r, SongKey { tonic, scale });
            }
        }
    }
    Some(best.1)
}
