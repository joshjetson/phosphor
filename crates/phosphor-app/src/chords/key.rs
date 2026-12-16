//! The song's key: a tonic and a scale, the floor under the chord track.
//!
//! Where a chord is in force its own scale wins; before the first chord and
//! under "no chord" the key's scale is what "scale" follow snaps to and
//! what the piano roll tints and folds to. It travels to the engine inside
//! the chord track's map, so everything that already hears the chords —
//! playback, export, freeze, a print — hears the key with no road of its
//! own.

use phosphor_core::chord_vocab::{scale_mask, KEY_SCALES};
use serde::{Deserialize, Serialize};

use super::Chord;

/// A key: a tonic pitch class and one of [`KEY_SCALES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SongKey {
    /// Pitch class, 0 = C.
    pub tonic: u8,
    /// Index into [`KEY_SCALES`].
    pub scale: usize,
}

impl SongKey {
    /// Where a key starts when the song has no chords to suggest one.
    pub const C_MAJOR: Self = Self { tonic: 0, scale: 0 };

    /// The key a chord suggests: its root, in the key scale its own scale
    /// is — a Dm7 suggests D dorian — or, for a chord whose scale no key
    /// has (an altered dominant), plain major or minor by its third.
    #[must_use]
    pub fn of_chord(chord: &Chord) -> Self {
        let quality = &super::vocab::QUALITIES[chord.quality];
        let scale = KEY_SCALES
            .iter()
            .position(|(_, steps)| *steps == quality.scale)
            .unwrap_or(usize::from(super::is_minorish(chord.quality)));
        Self { tonic: chord.root % 12, scale }
    }

    /// The key's notes as a mask of pitch classes, bit 0 = C.
    #[must_use]
    pub fn mask(&self) -> u16 {
        scale_mask(self.tonic, self.entry().1)
    }

    /// The scale's word and its steps above the tonic.
    fn entry(&self) -> (&'static str, &'static [u8]) {
        KEY_SCALES[self.scale.min(KEY_SCALES.len() - 1)]
    }

    /// "D dorian", "Bb blues": the tonic spelled as its own key signature
    /// spells it.
    #[must_use]
    pub fn name(&self) -> String {
        format!("{} {}", super::key_name(self.tonic), self.entry().0)
    }

    /// As the session stores it: the scale by its word, so the file reads
    /// plainly and a scale added later never renumbers one.
    #[must_use]
    pub fn to_session(&self) -> SessionKey {
        SessionKey { tonic: self.tonic % 12, scale: self.entry().0.to_string() }
    }

    /// From the session. A scale word this build does not know is no key
    /// at all, so a file from a newer build never snaps to the wrong notes.
    #[must_use]
    pub fn from_session(saved: &SessionKey) -> Option<Self> {
        let scale = KEY_SCALES.iter().position(|(word, _)| *word == saved.scale)?;
        Some(Self { tonic: saved.tonic % 12, scale })
    }
}

/// A key as the `.phos` file holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionKey {
    pub tonic: u8,
    pub scale: String,
}
