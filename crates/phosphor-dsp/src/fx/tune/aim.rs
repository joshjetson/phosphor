//! What the notes handed to Tune are: the song's, with the strip laid over
//! them, or notes held on the keyboard or a track — or none held, and the
//! voice passes.

use super::Notes;

/// What the song says the notes are, where the caller is: the scale (0
/// for none — every note) and the chord's tones (0 for none). Played
/// notes come the same way, the held notes as the scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Follow {
    pub scale: u16,
    pub chord: u16,
}

/// The notes Tune may land on where the song says `follow`, with the
/// strip's notes put in, made free and taken out (see
/// [`super::strip_masks`]) laid over it. A song that says nothing is every
/// note. The one rule, for the corrector and for the face that lights the
/// notes.
#[must_use]
pub fn notes_for(follow: Follow, (on, free, removed): (u16, u16, u16)) -> Notes {
    let scale = if follow.scale & 0x0FFF == 0 { 0x0FFF } else { follow.scale };
    let allowed = (scale | on) & !removed & !free & 0x0FFF;
    Notes { allowed, chord: follow.chord & allowed, free: free & !removed }
}

/// What the notes handed to [`super::Tune::process`] are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// The song's — its key, its chords, or Tune's own key — with the
    /// strip laid over them.
    Song,
    /// The notes held on the keyboard or a track, exactly: the strip
    /// stands aside while they are.
    Played,
    /// None: played notes are asked for and none is held, and the voice
    /// passes untouched.
    Pass,
}
