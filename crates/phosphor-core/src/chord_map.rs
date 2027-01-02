//! The song's chord track as the audio thread reads it: which chord is in
//! force at a tick, as pitch-class sets the follow stage and the chord
//! device can use without knowing a single chord name.
//!
//! Built off the audio thread from the chord track the player edits, and
//! handed to the mixer whole behind an `Arc` (`MixerCommand::SetChordMap`),
//! the way the tempo map is. Nothing in it changes after
//! [`ChordMap::new`] returns, so the audio thread reads it without locks;
//! a lookup is one binary search over the chord starts.

/// The most notes a chord's implied scale holds. Eight, for the
/// diminished scale a diminished seventh implies.
pub const MAX_SCALE: usize = 8;

/// One chord, as sets of pitch classes. Small and `Copy`, because it
/// crosses to the audio thread inside the map and travels by value into
/// every MIDI effect's context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordTones {
    /// The root's pitch class, 0 = C.
    pub root: u8,
    /// The bass's pitch class: the root, or a slash chord's own note.
    pub bass: u8,
    /// The chord's tones as a mask of absolute pitch classes, bit 0 = C.
    /// The root is always in it.
    pub tones: u16,
    /// The scale the chord implies, as semitones above the root, from 0 and
    /// rising. Only the first `scale_len` are used.
    pub scale: [u8; MAX_SCALE],
    pub scale_len: u8,
    /// The same scale as a mask of absolute pitch classes.
    pub scale_mask: u16,
}

impl ChordTones {
    /// A chord on `root` with `intervals` (semitones above the root, any
    /// octave) over `bass`, implying `scale` (semitones above the root,
    /// from 0, rising, at most [`MAX_SCALE`]).
    #[must_use]
    pub fn new(root: u8, bass: u8, intervals: &[u8], scale: &[u8]) -> Self {
        let root = root % 12;
        let mut tones = 1u16 << root;
        for &i in intervals {
            tones |= 1 << ((root + i % 12) % 12);
        }
        let mut steps = [0u8; MAX_SCALE];
        let len = scale.len().min(MAX_SCALE);
        steps[..len].copy_from_slice(&scale[..len]);
        let scale_mask = crate::chord_vocab::scale_mask(root, &steps[..len]);
        Self { root, bass: bass % 12, tones, scale: steps, scale_len: len as u8, scale_mask }
    }

    /// The implied scale's steps above the root.
    #[must_use]
    pub fn scale_steps(&self) -> &[u8] {
        &self.scale[..usize::from(self.scale_len)]
    }
}

/// The nearest note to `note` whose pitch class is in `mask`, keeping its
/// octave as far as it can; a tie goes down. A note already in the mask is
/// itself. An empty mask leaves every note alone.
#[must_use]
pub fn nearest_in(note: u8, mask: u16) -> u8 {
    if mask & 0x0FFF == 0 {
        return note;
    }
    // Six either way reaches every pitch class; the top and bottom of the
    // range can need the long way round.
    for d in 0..=11i16 {
        for candidate in [i16::from(note) - d, i16::from(note) + d] {
            if (0..=127).contains(&candidate) && mask & (1 << (candidate % 12)) != 0 {
                return candidate as u8;
            }
        }
    }
    note
}

/// The song's chords by position: each lasts until the next. Before the
/// first chord, and inside a "no chord", there is no chord at all — only
/// the song's key, when it has one, the floor the chords stand on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChordMap {
    /// Where each chord starts, rising, never two on one tick.
    ticks: Vec<i64>,
    /// The chord starting there, or `None` for "no chord".
    chords: Vec<Option<ChordTones>>,
    /// The song's key as a mask of pitch classes, bit 0 = C: the scale
    /// "scale" follow snaps to wherever no chord says otherwise.
    key: Option<u16>,
}

impl ChordMap {
    /// A song with no chord track and no key.
    pub const EMPTY: Self = Self { ticks: Vec::new(), chords: Vec::new(), key: None };

    /// A map from `(tick, chord)` points in any order. Two on one tick keep
    /// the later one in the list.
    #[must_use]
    pub fn new(mut points: Vec<(i64, Option<ChordTones>)>) -> Self {
        // Stable, so the last of two on one tick is the one kept below.
        points.sort_by_key(|&(tick, _)| tick);
        let mut ticks: Vec<i64> = Vec::with_capacity(points.len());
        let mut chords: Vec<Option<ChordTones>> = Vec::with_capacity(points.len());
        for (tick, chord) in points {
            if ticks.last() == Some(&tick) {
                if let Some(last) = chords.last_mut() {
                    *last = chord;
                }
            } else {
                ticks.push(tick);
                chords.push(chord);
            }
        }
        Self { ticks, chords, key: None }
    }

    /// The same chords over the song's key, as a pitch-class mask.
    #[must_use]
    pub fn with_key(self, key: Option<u16>) -> Self {
        Self { key, ..self }
    }

    /// Whether there is nothing here to follow: no chords and no key. A
    /// follow stage over an empty map plays every note as it came.
    #[must_use]
    pub fn nothing_to_follow(&self) -> bool {
        self.ticks.is_empty() && self.key.is_none()
    }

    /// Whether `other` holds the same chords in the same places, whatever
    /// either's key.
    #[must_use]
    pub fn same_chords(&self, other: &Self) -> bool {
        self.ticks == other.ticks && self.chords == other.chords
    }

    /// The chord in force at `tick`. A binary search, so it is fit for the
    /// audio thread's per-note use: no allocation, O(log n). The key is no
    /// chord: before the first chord and under "no chord" this is `None`.
    #[must_use]
    pub fn at(&self, tick: i64) -> Option<&ChordTones> {
        let after = self.ticks.partition_point(|&t| t <= tick);
        after.checked_sub(1).and_then(|i| self.chords[i].as_ref())
    }

    /// The scale in force at `tick`, as a pitch-class mask: the chord's own
    /// where there is one, else the song's key, else none (0) — the one
    /// rule "scale" follow and the piano roll's tint share. One binary
    /// search, like [`Self::at`].
    #[must_use]
    pub fn scale_at(&self, tick: i64) -> u16 {
        // A chord with no scale of its own stands on the key too.
        self.at(tick).map(|c| c.scale_mask).filter(|&m| m != 0).unwrap_or(self.key.unwrap_or(0))
    }

    /// The first tick after `tick` where a chord starts or ends, if one
    /// does: where an effect following the chords splits its block. One
    /// binary search, like [`Self::at`].
    #[must_use]
    pub fn next_change(&self, tick: i64) -> Option<i64> {
        self.ticks.get(self.ticks.partition_point(|&t| t <= tick)).copied()
    }
}

/// A song with no chord track, for anything that needs one to point at.
pub static NO_CHORDS: ChordMap = ChordMap::EMPTY;

#[cfg(test)]
mod tests {
    use super::*;

    const IONIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

    #[test]
    fn a_chord_is_its_pitch_classes() {
        // Cm7 over Bb: C Eb G Bb.
        let c = ChordTones::new(0, 10, &[0, 3, 7, 10], &[0, 2, 3, 5, 7, 9, 10]);
        assert_eq!(c.tones, 1 | 1 << 3 | 1 << 7 | 1 << 10);
        assert_eq!(c.bass, 10);
        // F major: F A C, the ninth folded into its octave.
        let f = ChordTones::new(5, 5, &[0, 4, 7, 14], &IONIAN);
        assert_eq!(f.tones, 1 << 5 | 1 << 9 | 1 | 1 << 7);
        assert_eq!(f.scale_steps(), &IONIAN);
        // F ionian is the C major scale with Bb for B.
        assert_eq!(f.scale_mask, 1 | 1 << 2 | 1 << 4 | 1 << 5 | 1 << 7 | 1 << 9 | 1 << 10);
    }

    #[test]
    fn the_nearest_tone_keeps_its_octave_and_ties_go_down() {
        let c_major_triad = 1 | 1 << 4 | 1 << 7;
        assert_eq!(nearest_in(60, c_major_triad), 60, "a chord tone stays");
        assert_eq!(nearest_in(62, c_major_triad), 60, "D is a tie between C and E: down");
        assert_eq!(nearest_in(65, c_major_triad), 64, "F goes to E");
        assert_eq!(nearest_in(71, c_major_triad), 72, "B goes up to C");
        assert_eq!(nearest_in(66, 0), 66, "no tones, no change");
        assert_eq!(nearest_in(127, 1), 120, "the top of the range stays in range");
    }

    #[test]
    fn a_lookup_finds_the_chord_in_force() {
        let c = ChordTones::new(0, 0, &[0, 4, 7], &IONIAN);
        let f = ChordTones::new(5, 5, &[0, 4, 7], &IONIAN);
        let map = ChordMap::new(vec![(1920, Some(f)), (0, Some(c)), (3840, None)]);
        assert_eq!(map.at(0), Some(&c));
        assert_eq!(map.at(1919), Some(&c));
        assert_eq!(map.at(1920), Some(&f));
        assert_eq!(map.at(3839), Some(&f));
        assert_eq!(map.at(3840), None, "no chord");
        assert_eq!(map.at(-1), None, "before the first chord");
        assert!(ChordMap::default().at(0).is_none());
        // Where the next change is, from anywhere: the start of a chord or
        // of a "no chord", and nothing past the last.
        assert_eq!(map.next_change(-5), Some(0));
        assert_eq!(map.next_change(0), Some(1920));
        assert_eq!(map.next_change(1919), Some(1920));
        assert_eq!(map.next_change(1920), Some(3840));
        assert_eq!(map.next_change(3840), None);
        assert_eq!(ChordMap::EMPTY.next_change(0), None);
    }

    #[test]
    fn two_points_on_one_tick_keep_the_later() {
        let c = ChordTones::new(0, 0, &[0, 4, 7], &IONIAN);
        let d = ChordTones::new(2, 2, &[0, 3, 7], &IONIAN);
        let map = ChordMap::new(vec![(0, Some(c)), (0, Some(d))]);
        assert_eq!(map.at(0), Some(&d));
    }

    #[test]
    fn the_key_is_the_scale_wherever_no_chord_is() {
        let key = crate::chord_vocab::scale_mask(2, crate::chord_vocab::scales::DORIAN);
        let f = ChordTones::new(5, 5, &[0, 4, 7], &IONIAN);
        let map = ChordMap::new(vec![(1920, Some(f)), (3840, None)]).with_key(Some(key));
        assert_eq!(map.scale_at(0), key, "before the first chord");
        assert_eq!(map.scale_at(1920), f.scale_mask, "the chord wins");
        assert_eq!(map.scale_at(3840), key, "under no chord");
        assert_eq!(map.at(0), None, "the key is not a chord");
        assert!(!ChordMap::EMPTY.with_key(Some(key)).nothing_to_follow(), "a key alone is something to follow");
        assert_eq!(ChordMap::new(vec![(0, None)]).scale_at(0), 0, "no chord, no key: nothing");
        assert!(ChordMap::EMPTY.nothing_to_follow());
        // A chord that implies no scale stands on the key.
        let bare = ChordTones::new(0, 0, &[0, 4, 7], &[]);
        assert_eq!(ChordMap::new(vec![(0, Some(bare))]).with_key(Some(key)).scale_at(0), key);
        // The same chords over another key are the same chords.
        assert!(map.same_chords(&map.clone().with_key(None)));
    }
}
