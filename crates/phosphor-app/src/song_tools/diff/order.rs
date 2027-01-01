//! Tracks that changed places: `moved from 3rd to 2nd`.
//!
//! Only the tracks and groups in both songs take part, so a track added
//! above the rest moves none of them. Of those, the longest run that kept
//! its order stayed put; each of the others is the one that moved — a
//! track dragged from the bottom to the top moves one track, not every
//! track it passed.

use crate::state::TrackState;

/// `1st`, `2nd`, `3rd`, `11th`, `22nd`.
pub(super) fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// A row's place among the tracks and groups of its song, from one.
fn place(tracks: &[TrackState], row: usize) -> usize {
    tracks[..row].iter().filter(|t| !t.is_bus()).count() + 1
}

/// Of `pairs` (rows in the earlier song, rows in the later, sorted by the
/// later), the ones that moved, with their places before and after.
pub(super) fn moved(before: &[TrackState], after: &[TrackState], pairs: &[(usize, usize)]) -> Vec<(usize, String)> {
    let strips: Vec<(usize, usize)> = pairs.iter().copied().filter(|&(row, _)| !before[row].is_bus()).collect();
    // The longest run whose earlier rows rise with the later ones: the
    // tracks that kept their order. Quadratic over a song's tracks.
    let n = strips.len();
    let mut best = vec![1usize; n];
    let mut from = vec![usize::MAX; n];
    for i in 0..n {
        for j in 0..i {
            if strips[j].0 < strips[i].0 && best[j] + 1 > best[i] {
                best[i] = best[j] + 1;
                from[i] = j;
            }
        }
    }
    let mut stayed = vec![false; n];
    let mut at = (0..n).max_by_key(|&i| (best[i], std::cmp::Reverse(i)));
    while let Some(i) = at {
        stayed[i] = true;
        at = (from[i] != usize::MAX).then_some(from[i]);
    }
    strips
        .iter()
        .zip(stayed)
        .filter(|(_, stayed)| !stayed)
        .map(|(&(row, to), _)| (to, format!("moved from {} to {}", ordinal(place(before, row)), ordinal(place(after, to)))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::ordinal;

    #[test]
    fn places_read_as_words() {
        let words: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 103].into_iter().map(ordinal).collect();
        assert_eq!(words, ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "103rd"]);
    }
}
