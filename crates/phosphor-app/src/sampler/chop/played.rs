//! The `as played` chop: a clip of notes, played through its instrument,
//! cut where its own notes begin.
//!
//! When the recording is a render of notes the cut points are not a guess:
//! every note-on is known to the frame. Notes that start within a strum's
//! width of each other are one chord and one cut. Detection would only
//! find what this already knows, less exactly.
//!
//! A progression comes round again, and the second C major is the first
//! one more time: with [`SameChord::OneKey`] every hit of the same notes
//! shares one key, and the replay clip strikes that key again — what the
//! owner asked for, chords on keys, not every hit a slice. The key keeps
//! the hit with the longest slice, the one that rings out most whole.

use std::collections::HashMap;

use phosphor_core::clip::NoteSnapshot;

/// Notes starting this close together are one chord: a strum, a hand not
/// quite together.
pub const CHORD_MS: f32 = 30.0;

/// What a recording of notes played: each chord, where it begins in the
/// buffer, and the notes in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Played {
    /// The buffer frame the first of its notes begins at.
    pub frame: u64,
    /// Its pitches, low to high, each once.
    pub notes: Vec<u8>,
    /// The loudest of them.
    pub velocity: u8,
}

/// Whether the same chord played twice is one key or two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SameChord {
    #[default]
    OneKey,
    EachOwn,
}

impl SameChord {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::OneKey => "one key \u{00b7} a chord played again plays its key again",
            Self::EachOwn => "each its own key",
        }
    }
}

/// Whether `track` plays a clip's notes as heard — swung by its groove,
/// nothing else: no MIDI effect that adds, moves or re-pitches them, and
/// not following the chord track. Then the clip says to the frame where
/// its render's chords begin and which are the same chord; otherwise the
/// render is listened to for its cuts like any recording.
#[must_use]
pub fn plays_as_heard(track: &crate::state::TrackState) -> bool {
    use crate::state::MidiFxType;
    let changes = track.midi_fx.iter().any(|fx| !fx.bypass && fx.fx_type != MidiFxType::Wingman);
    !changes && track.follow == phosphor_core::midi_fx::Follow::Off
}

/// The chords of `notes` (ticks from the clip's start; muted ones never
/// sound and are left out), each placed in the buffer by `frame_of` — the
/// frame a tick from the clip's start is heard at. A chord is every note
/// starting within [`CHORD_MS`] of its first, at `rate`.
pub fn chords(notes: impl IntoIterator<Item = NoteSnapshot>, rate: f32, frame_of: impl Fn(i64) -> u64) -> Vec<Played> {
    let mut sounding: Vec<(u64, u8, u8)> =
        notes.into_iter().filter(|n| !n.muted).map(|n| (frame_of(n.start_tick), n.note, n.velocity)).collect();
    sounding.sort_unstable();
    let width = (CHORD_MS / 1000.0 * rate.max(1.0)) as u64;
    let mut out: Vec<Played> = Vec::new();
    for (frame, note, velocity) in sounding {
        match out.last_mut() {
            Some(chord) if frame - chord.frame <= width => {
                if !chord.notes.contains(&note) {
                    chord.notes.push(note);
                    chord.notes.sort_unstable();
                }
                chord.velocity = chord.velocity.max(velocity);
            }
            _ => out.push(Played { frame, notes: vec![note], velocity }),
        }
    }
    out
}

/// The key each slice plays from, counting from the landing's first key:
/// in order of first appearance, a chord heard before sharing its key
/// under [`SameChord::OneKey`]. `played` and the slices are one to one —
/// a slice whose cut is not a played chord (the player's own) is a chord
/// of its own.
#[must_use]
pub fn keys(played: &[Option<&Played>], same: SameChord) -> Vec<usize> {
    // Asked of every frame the card draws, so each chord is looked up, not
    // searched for.
    let mut seen: HashMap<&[u8], usize> = HashMap::new();
    let mut next = 0;
    played
        .iter()
        .map(|p| {
            let key = match (same, p) {
                (SameChord::OneKey, Some(p)) => *seen.entry(&p.notes).or_insert(next),
                // A slice with no chord of its own, or every slice when
                // each is its own key, takes the next one.
                _ => next,
            };
            if key == next {
                next += 1;
            }
            key
        })
        .collect()
}

/// For each key, the slice it plays: of the slices sharing it, the
/// longest.
#[must_use]
pub fn representatives(slices: &[(u64, u64)], keys: &[usize]) -> Vec<(u64, u64)> {
    let count = keys.iter().copied().max().map_or(0, |k| k + 1);
    let mut best: Vec<Option<(u64, u64)>> = vec![None; count];
    for (&slice, &key) in slices.iter().zip(keys) {
        let longer = best[key].is_none_or(|(a, b)| slice.1 - slice.0 > b - a);
        if longer {
            best[key] = Some(slice);
        }
    }
    best.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start_tick: i64, note: u8) -> NoteSnapshot {
        NoteSnapshot::new(note, 100, start_tick, 480)
    }

    /// A frame a tick, so the arithmetic reads plainly.
    const RATE: f32 = 1_000.0;

    #[test]
    fn notes_together_are_one_chord_and_a_late_one_is_not() {
        let notes = vec![note(0, 60), note(10, 64), note(20, 67), note(500, 62), note(540, 65)];
        let found = chords(notes, RATE, |t| t as u64);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0], Played { frame: 0, notes: vec![60, 64, 67], velocity: 100 });
        assert_eq!(found[1].notes, vec![62]);
        assert_eq!(found[2].frame, 540, "a note 40 ms after the last is a new chord");
    }

    #[test]
    fn a_muted_note_never_sounds_and_is_no_chord() {
        let mut quiet = note(0, 60);
        quiet.muted = true;
        assert!(chords(vec![quiet], RATE, |t| t as u64).is_empty());
    }

    /// C, F, C, G: three keys, the second C on the first's.
    #[test]
    fn a_chord_played_again_shares_its_key() {
        let c = Played { frame: 0, notes: vec![60, 64, 67], velocity: 100 };
        let f = Played { frame: 1, notes: vec![60, 65, 69], velocity: 100 };
        let g = Played { frame: 3, notes: vec![59, 62, 67], velocity: 100 };
        let played = [Some(&c), Some(&f), Some(&c), Some(&g), None];
        assert_eq!(keys(&played, SameChord::OneKey), vec![0, 1, 0, 2, 3]);
        assert_eq!(keys(&played, SameChord::EachOwn), vec![0, 1, 2, 3, 4]);
        let slices = [(0, 100), (100, 150), (150, 400), (400, 500), (500, 520)];
        assert_eq!(representatives(&slices, &[0, 1, 0, 2, 3]), vec![(150, 400), (100, 150), (400, 500), (500, 520)]);
    }
}
