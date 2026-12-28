//! What a track sounds, as a step function of the song's ticks: from each
//! step's tick until the next one's, these pitches sound. Built once when
//! the track's clips change, off the audio thread; read every frame by a
//! binary search over the steps — a few dozen comparisons on the longest
//! song, with no walk over its notes and nothing allocated.

/// The pitches a track sounds through the song, a step a change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Steps {
    /// Where each step begins, in song ticks, rising.
    at: Vec<i64>,
    /// What sounds from there, a bit a pitch. Never two equal neighbours.
    sets: Vec<u128>,
}

/// The most steps the next-chord look searches past a rest or a repeat
/// before giving up: a bound on the work, far past any musical beat.
const LOOK_STEPS: usize = 8;

impl Steps {
    /// The steps of notes given as `(start, end, pitch)` in song ticks.
    /// Notes that end where others begin hand over with no gap between.
    #[must_use]
    pub fn build(notes: impl IntoIterator<Item = (i64, i64, u8)>) -> Self {
        // An end sorts before a start on the same tick: the counts drop
        // and rise in one place, so the pitch held across is never lost.
        let mut edges: Vec<(i64, bool, u8)> = Vec::new();
        for (start, end, pitch) in notes {
            if end > start {
                edges.push((start, true, pitch & 0x7F));
                edges.push((end, false, pitch & 0x7F));
            }
        }
        edges.sort_unstable_by_key(|&(tick, on, pitch)| (tick, on, pitch));
        let mut held = [0u16; 128];
        let mut bits = 0u128;
        let mut steps = Self::default();
        let mut i = 0;
        while i < edges.len() {
            let tick = edges[i].0;
            while i < edges.len() && edges[i].0 == tick {
                let (_, on, pitch) = edges[i];
                let count = &mut held[usize::from(pitch)];
                *count = if on { count.saturating_add(1) } else { count.saturating_sub(1) };
                let bit = 1u128 << pitch;
                bits = if *count > 0 { bits | bit } else { bits & !bit };
                i += 1;
            }
            if steps.sets.last().copied().unwrap_or(0) != bits {
                steps.at.push(tick);
                steps.sets.push(bits);
            }
        }
        steps
    }

    /// Whether nothing ever sounds.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// The step in force at `tick` — its place, for [`Self::next_after`] —
    /// and what it sounds.
    #[must_use]
    pub fn at(&self, tick: i64) -> (usize, u128) {
        let next = self.at.partition_point(|&t| t <= tick);
        (next, next.checked_sub(1).map_or(0, |i| self.sets[i]))
    }

    /// What sounds at `tick`.
    #[must_use]
    pub fn sounding(&self, tick: i64) -> u128 {
        self.at(tick).1
    }

    /// The next different set of pitches to sound after the step before
    /// `next` (from [`Self::at`]), when it begins before `until`: rests and
    /// a return of the same chord are passed over, a bounded few steps.
    #[must_use]
    pub fn next_after(&self, next: usize, now: u128, until: i64) -> Option<(i64, u128)> {
        (next..self.at.len())
            .take(LOOK_STEPS)
            .take_while(|&i| self.at[i] < until)
            .map(|i| (self.at[i], self.sets[i]))
            .find(|&(_, set)| set != 0 && set != now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(pitches: &[u8]) -> u128 {
        pitches.iter().fold(0, |b, &p| b | 1u128 << p)
    }

    /// Notes that overlap, abut and repeat give the sets a walk over them
    /// would, at every tick, and no step repeats its neighbour.
    #[test]
    fn the_steps_are_what_sounds() {
        let notes = [(0, 960, 57), (0, 960, 60), (960, 1920, 62), (480, 1920, 60), (2400, 2880, 57)];
        let steps = Steps::build(notes);
        for tick in -10..3000 {
            let want = notes.iter().filter(|&&(s, e, _)| s <= tick && tick < e).fold(0, |b, &(_, _, p)| b | 1u128 << p);
            assert_eq!(steps.sounding(tick), want, "tick {tick}");
        }
        assert!(steps.sets.windows(2).all(|w| w[0] != w[1]), "a step repeats its neighbour");
        assert!(Steps::build([]).is_empty());
    }

    /// The next chord is the next different one, past a rest, inside the
    /// horizon only.
    #[test]
    fn the_next_chord_passes_rests_and_repeats() {
        let am = [(0, 900, 57), (0, 900, 60)];
        let again = [(960, 1900, 57), (960, 1900, 60)];
        let d = [(1920, 2880, 62), (1920, 2880, 66)];
        let steps = Steps::build(am.into_iter().chain(again).chain(d));
        let (next, now) = steps.at(100);
        assert_eq!(now, bits(&[57, 60]));
        assert_eq!(steps.next_after(next, now, 100 + 960), None, "the same chord again is no change");
        assert_eq!(steps.next_after(next, now, 2000), Some((1920, bits(&[62, 66]))));
        let (next, now) = steps.at(2500);
        assert_eq!(steps.next_after(next, now, i64::MAX), None, "nothing follows the last chord");
    }
}
