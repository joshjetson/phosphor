//! Putting a take's notes in tune: the notes each may land on, and the
//! correction that moves them there.
//!
//! A note lands on the nearest allowed note to its **centre** — the pitch
//! it is sung round, not where a vibrato has it this moment — by Tune's own
//! rule ([`phosphor_dsp::fx::tune::nearest`]): under the chord track the
//! chord's implied scale, its tones pulling from a little further; where
//! there is no chord, the song's key; with neither, every semitone.
//!
//! The correction is Melodyne's pair of macros in one: **amount**, how far
//! of the way from where it was sung to that note the centre moves (80 %
//! of a note sung 30 c flat leaves it 6 c flat), and **drift**, how much of
//! the wandering round the centre is kept (100 % as sung, 0 flat). Both
//! work from the take, not from an earlier correction, so running one
//! again at another amount is never a correction of a correction.

use phosphor_core::chord_map::ChordMap;
use phosphor_dsp::fx::tune::{nearest, notes_for, Notes};

use super::PitchNote;
use crate::fx::tune::EVERY_NOTE;

/// What a correction aims at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// The chord track's chord at each note, its scale and tones; the key
    /// where there is no chord.
    Chords,
    /// The song's key alone.
    Key,
    /// The nearest semitone.
    Semitones,
}

impl Aim {
    pub const ALL: [Self; 3] = [Self::Chords, Self::Key, Self::Semitones];

    /// The word on the card.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Chords => "chords",
            Self::Key => "key",
            Self::Semitones => "semitones",
        }
    }

    /// `steps` along [`Self::ALL`], stopping at either end.
    #[must_use]
    pub fn step(self, steps: i32) -> Self {
        let at = Self::ALL.iter().position(|&a| a == self).unwrap_or(0) as i32;
        Self::ALL[(at + steps).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    /// What a song aims at first: its chords when it has them, else its
    /// key, else every semitone.
    #[must_use]
    pub fn for_song(chords: &ChordMap, key: Option<u16>) -> Self {
        if chords.next_change(i64::MIN).is_some() {
            Self::Chords
        } else if key.is_some() {
            Self::Key
        } else {
            Self::Semitones
        }
    }
}

/// The notes a note at `tick` may land on, aiming at `aim`; `key` is the
/// song key's mask, when it has one.
#[must_use]
pub fn notes_at(aim: Aim, chords: &ChordMap, key: Option<u16>, tick: i64) -> Notes {
    match aim {
        Aim::Chords => notes_for(crate::fx::tune::song_follow(chords, tick), (0, 0, 0)),
        Aim::Key => notes_for(phosphor_dsp::fx::tune::Follow { scale: key.unwrap_or(EVERY_NOTE), chord: 0 }, (0, 0, 0)),
        Aim::Semitones => Notes { allowed: EVERY_NOTE, chord: 0, free: 0 },
    }
}

/// The note `note` lands on among `notes`.
#[must_use]
pub fn target(note: &PitchNote, notes: Notes) -> i32 {
    nearest(note.centre, notes).unwrap_or(note.centre.round() as i32)
}

/// The correct card's settings, kept for the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Correction {
    pub aim: Aim,
    /// Of the way to the note, percent.
    pub amount: u8,
    /// Of the drift kept, percent.
    pub drift: u8,
}

impl Default for Correction {
    fn default() -> Self {
        Self { aim: Aim::Chords, amount: 100, drift: 100 }
    }
}

impl Correction {
    /// `note` corrected toward `target`: its move and its drift.
    #[must_use]
    pub fn applied(&self, note: &PitchNote, target: i32) -> PitchNote {
        PitchNote { drift: f64::from(self.drift) / 100.0, ..*note }.onto(target, f64::from(self.amount) / 100.0)
    }
}

/// The note a step away from where `note` sounds, among `notes`: the
/// nearest allowed note to it, then the next allowed one up (`up`) or
/// down — what `j`/`k` walk while the rows fold to the song's notes.
#[must_use]
pub fn step_in(note: &PitchNote, notes: Notes, up: bool) -> i32 {
    let allowed = notes.allowed | notes.free;
    let here = nearest(note.pitch(), notes).unwrap_or(note.pitch().round() as i32);
    let mut next = here;
    for _ in 0..12 {
        next += if up { 1 } else { -1 };
        if allowed & (1 << next.rem_euclid(12)) != 0 {
            return next;
        }
    }
    here + if up { 1 } else { -1 }
}
