//! The chord vocabulary and the scales: every quality a chord name can
//! spell, what notes it holds and the scale it implies, and every scale
//! the application plays in — one table that the chord track's typing,
//! naming, learning and stamping read, and that the chord device and the
//! step sequencer take their scales from, so no two places can disagree
//! about what dorian is.

/// The scales a chord can imply, as semitones above its root.
pub mod scales {
    pub const IONIAN: &[u8] = &[0, 2, 4, 5, 7, 9, 11];
    pub const DORIAN: &[u8] = &[0, 2, 3, 5, 7, 9, 10];
    pub const AEOLIAN: &[u8] = &[0, 2, 3, 5, 7, 8, 10];
    pub const MIXOLYDIAN: &[u8] = &[0, 2, 4, 5, 7, 9, 10];
    pub const LYDIAN: &[u8] = &[0, 2, 4, 6, 7, 9, 11];
    pub const LOCRIAN: &[u8] = &[0, 1, 3, 5, 6, 8, 10];
    pub const MELODIC_MINOR: &[u8] = &[0, 2, 3, 5, 7, 9, 11];
    /// Mixolydian with a flat ninth and thirteenth: the dominant of a minor
    /// key, the sound of a 7b9.
    pub const PHRYGIAN_DOMINANT: &[u8] = &[0, 1, 4, 5, 7, 8, 10];
    pub const MIXOLYDIAN_B13: &[u8] = &[0, 2, 4, 5, 7, 8, 10];
    pub const LYDIAN_DOMINANT: &[u8] = &[0, 2, 4, 6, 7, 9, 10];
    pub const LYDIAN_AUGMENTED: &[u8] = &[0, 2, 4, 6, 8, 9, 11];
    pub const ALTERED: &[u8] = &[0, 1, 3, 4, 6, 8, 10];
    pub const PHRYGIAN: &[u8] = &[0, 1, 3, 5, 7, 8, 10];
    pub const HARMONIC_MINOR: &[u8] = &[0, 2, 3, 5, 7, 8, 11];
    /// No third: root, fourth, fifth and flat seventh — what a power
    /// chord implies when nothing says whether it is major or minor.
    pub const NO_THIRD: &[u8] = &[0, 5, 7, 10];
    /// Mixolydian with the raised ninth a 7#9 is built on, the third kept.
    pub const MIXOLYDIAN_SHARP9: &[u8] = &[0, 3, 4, 5, 7, 9, 10];
    pub const WHOLE_TONE: &[u8] = &[0, 2, 4, 6, 8, 10];
    /// Whole step, half step: the diminished seventh's own eight notes.
    pub const WHOLE_HALF: &[u8] = &[0, 2, 3, 5, 6, 8, 9, 11];
}

use scales::*;

/// One quality: the suffix it is written with, the other spellings a
/// player might type, its notes in semitones above the root, and the scale
/// it implies for "scale" follow and a chord device keyed from the track.
pub struct Quality {
    /// How Phosphor writes it after the root: `""` for a major triad,
    /// `"m7"`, `"maj9"`.
    pub suffix: &'static str,
    /// Other ways to type it, compared after the clean-up in
    /// the chord track's parser (lower case, no brackets or spaces).
    pub aliases: &'static [&'static str],
    pub intervals: &'static [u8],
    pub scale: &'static [u8],
}

const fn q(
    suffix: &'static str,
    aliases: &'static [&'static str],
    intervals: &'static [u8],
    scale: &'static [u8],
) -> Quality {
    Quality { suffix, aliases, intervals, scale }
}

/// The vocabulary, simplest first: when a played shape could be named two
/// ways, the earlier name wins.
///
/// The scales follow chord-scale practice — a minor seventh is dorian
/// (the ii of a major key), a plain minor triad aeolian, a dominant
/// mixolydian, a half-diminished locrian. A song in one key would sometimes
/// choose otherwise; these are the choice a player expects with nothing
/// else to go on, fixed so the same chord always follows the same way.
pub const QUALITIES: &[Quality] = &[
    q("", &["maj", "major", "ma"], &[0, 4, 7], IONIAN),
    q("m", &["min", "minor", "mi", "-"], &[0, 3, 7], AEOLIAN),
    // A power chord says nothing of major or minor: its notes snap to the
    // root and fifth, and scale-following keeps away from either third.
    q("5", &["power"], &[0, 7], NO_THIRD),
    q("dim", &["o", "°"], &[0, 3, 6], LOCRIAN),
    q("aug", &["+", "+5"], &[0, 4, 8], WHOLE_TONE),
    q("sus4", &["sus"], &[0, 5, 7], MIXOLYDIAN),
    q("sus2", &[], &[0, 2, 7], MIXOLYDIAN),
    q("6", &["maj6", "add6"], &[0, 4, 7, 9], IONIAN),
    q("m6", &["min6", "-6", "mi6"], &[0, 3, 7, 9], DORIAN),
    q("add9", &["add2"], &[0, 4, 7, 14], IONIAN),
    q("madd9", &["minadd9", "-add9", "madd2"], &[0, 3, 7, 14], AEOLIAN),
    q("7", &["dom7", "dom"], &[0, 4, 7, 10], MIXOLYDIAN),
    q("maj7", &["ma7", "j7", "major7"], &[0, 4, 7, 11], IONIAN),
    q("m7", &["min7", "-7", "mi7"], &[0, 3, 7, 10], DORIAN),
    q("mMaj7", &["mmaj7", "minmaj7", "-maj7", "mmajor7"], &[0, 3, 7, 11], MELODIC_MINOR),
    q("m7b5", &["min7b5", "-7b5", "mi7b5", "ø", "ø7", "half-dim"], &[0, 3, 6, 10], LOCRIAN),
    q("dim7", &["o7", "°7"], &[0, 3, 6, 9], WHOLE_HALF),
    q("7sus4", &["7sus"], &[0, 5, 7, 10], MIXOLYDIAN),
    q("aug7", &["7#5", "+7", "7+", "7+5"], &[0, 4, 8, 10], WHOLE_TONE),
    q("7b5", &["7-5"], &[0, 4, 6, 10], WHOLE_TONE),
    q("maj7#5", &["augmaj7", "+maj7", "maj7+5"], &[0, 4, 8, 11], LYDIAN_AUGMENTED),
    q("6/9", &["69", "6add9"], &[0, 4, 7, 9, 14], IONIAN),
    q("m6/9", &["m69", "min69", "-69"], &[0, 3, 7, 9, 14], DORIAN),
    q("9", &["dom9"], &[0, 4, 7, 10, 14], MIXOLYDIAN),
    q("maj9", &["ma9", "j9", "major9"], &[0, 4, 7, 11, 14], IONIAN),
    q("m9", &["min9", "-9", "mi9"], &[0, 3, 7, 10, 14], DORIAN),
    q("mMaj9", &["mmaj9", "minmaj9"], &[0, 3, 7, 11, 14], MELODIC_MINOR),
    q("7b9", &["7-9"], &[0, 4, 7, 10, 13], PHRYGIAN_DOMINANT),
    // The "Hendrix" chord: mixolydian with its raised ninth, both thirds
    // there to bend between.
    q("7#9", &["7+9"], &[0, 4, 7, 10, 15], MIXOLYDIAN_SHARP9),
    q("7#11", &["7+11"], &[0, 4, 7, 10, 18], LYDIAN_DOMINANT),
    q("7b13", &["7-13"], &[0, 4, 7, 10, 20], MIXOLYDIAN_B13),
    q("7alt", &["alt"], &[0, 4, 10, 13, 15, 20], ALTERED),
    q("maj7#11", &["ma7#11", "j7#11", "maj7+11"], &[0, 4, 7, 11, 18], LYDIAN),
    q("9sus4", &["9sus"], &[0, 5, 7, 10, 14], MIXOLYDIAN),
    q("11", &["dom11"], &[0, 7, 10, 14, 17], MIXOLYDIAN),
    q("m11", &["min11", "-11", "mi11"], &[0, 3, 7, 10, 14, 17], DORIAN),
    q("maj11", &["ma11", "j11"], &[0, 4, 7, 11, 14, 17], IONIAN),
    q("13", &["dom13"], &[0, 4, 7, 10, 14, 21], MIXOLYDIAN),
    q("maj13", &["ma13", "j13", "major13"], &[0, 4, 7, 11, 14, 21], IONIAN),
    q("m13", &["min13", "-13", "mi13"], &[0, 3, 7, 10, 14, 21], DORIAN),
    q("13sus4", &["13sus"], &[0, 5, 7, 10, 14, 21], MIXOLYDIAN),
];

/// The quality with this suffix, by its index in [`QUALITIES`].
#[must_use]
pub fn by_suffix(suffix: &str) -> Option<usize> {
    QUALITIES.iter().position(|q| q.suffix == suffix)
}

/// A quality's notes as a mask of pitch classes above its root, bit 0 the
/// root itself.
#[must_use]
pub fn mask_of(intervals: &[u8]) -> u16 {
    intervals.iter().fold(0u16, |mask, &i| mask | 1 << (i % 12))
}
