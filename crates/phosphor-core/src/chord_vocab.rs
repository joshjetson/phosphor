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
    pub const MAJOR_PENTATONIC: &[u8] = &[0, 2, 4, 7, 9];
    pub const MINOR_PENTATONIC: &[u8] = &[0, 3, 5, 7, 10];
    /// The minor pentatonic with its flat fifth, the blue note.
    pub const BLUES: &[u8] = &[0, 3, 5, 6, 7, 10];
}

use scales::*;

/// The scales a song's key can be in, each with the word the transport
/// shows and the session stores. The first eight are the chord device's
/// scale knob, in its order — the device reads them from here, so its saved
/// positions name the same scales they always did; the rest only a key can
/// choose.
pub const KEY_SCALES: [(&str, &[u8]); 12] = [
    ("major", IONIAN),
    ("minor", AEOLIAN),
    ("dorian", DORIAN),
    ("mixo", MIXOLYDIAN),
    ("lydian", LYDIAN),
    ("phrygian", PHRYGIAN),
    ("harm min", HARMONIC_MINOR),
    ("mel min", MELODIC_MINOR),
    ("locrian", LOCRIAN),
    ("maj pent", MAJOR_PENTATONIC),
    ("min pent", MINOR_PENTATONIC),
    ("blues", BLUES),
];

/// `steps` above `root` as a mask of absolute pitch classes, bit 0 = C.
#[must_use]
pub const fn scale_mask(root: u8, steps: &[u8]) -> u16 {
    let mut mask = 0u16;
    let mut i = 0;
    while i < steps.len() {
        mask |= 1 << ((root % 12 + steps[i] % 12) % 12);
        i += 1;
    }
    mask
}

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
    // The Lydian chord a pianist plays for a major eleventh: the eleventh
    // raised off the third, and the ninth under it.
    q("maj9#11", &["ma9#11", "j9#11", "maj9+11"], &[0, 4, 7, 11, 14, 18], LYDIAN),
];

/// How a suffix is drawn where the eye reads lead-sheet marks: the
/// diminished and augmented chords as °, ø and +, the rest as written.
/// Each mark is also an alias, so a name drawn this way types back.
#[must_use]
pub fn symbol(suffix: &str) -> &str {
    match suffix {
        "dim" => "\u{00b0}",
        "dim7" => "\u{00b0}7",
        "m7b5" => "\u{00f8}7",
        "aug" => "+",
        other => other,
    }
}

/// The quality with this suffix, by its index in [`QUALITIES`].
#[must_use]
pub fn by_suffix(suffix: &str) -> Option<usize> {
    QUALITIES.iter().position(|q| q.suffix == suffix)
}

/// A quality's notes as a mask of pitch classes above its root, bit 0 the
/// root itself.
#[must_use]
pub const fn mask_of(intervals: &[u8]) -> u16 {
    scale_mask(0, intervals)
}

/// A pitch-class mask turned so `root` is bit 0.
#[must_use]
pub const fn rotate12(mask: u16, root: u8) -> u16 {
    let r = (root % 12) as u32;
    let m = (mask & 0x0FFF) as u32;
    (((m >> r) | (m << (12 - r))) & 0x0FFF) as u16
}

/// Name the pitch classes a hand is holding over `bass`: the root and the
/// index into [`QUALITIES`] of the chord whose tones are exactly `held`.
///
/// Every held pitch class is tried as the root, the bass first; a shape
/// that is only a chord with its fifth left out still counts, the way a
/// pianist drops it — but never a sixth chord's, so C E A over C is Am/C,
/// not a C6 missing the G it would add. Ties go to the bass being the root
/// (no slash), then the whole chord over the fifthless one, then the
/// simpler name. `None` when no root makes a chord of it, or the bass is
/// not held.
///
/// A walk over every root and quality — a few hundred mask compares — so
/// a keypress can afford it, but the audio thread asks [`name_held`],
/// which answers from a table this walk filled.
#[must_use]
pub fn identify_mask(held: u16, bass: u8) -> Option<(u8, usize)> {
    let held = held & 0x0FFF;
    let bass = bass % 12;
    if held & 1 << bass == 0 {
        return None;
    }
    // (rank, quality, root): lower rank wins.
    let mut best: Option<(u8, usize, u8)> = None;
    for root in (0..12u8).map(|k| (bass + k) % 12).filter(|r| held & 1 << r != 0) {
        let rel = rotate12(held, root);
        for (index, quality) in QUALITIES.iter().enumerate() {
            let full = mask_of(quality.intervals);
            let whole = rel == full;
            // A sixth chord never drops its fifth: without it, C E A is the
            // A minor it sounds like, not a C6 that would add a G.
            let without_fifth = quality.intervals.len() >= 4
                && !matches!(quality.suffix, "6" | "m6")
                && full & 1 << 7 != 0
                && rel == full & !(1 << 7);
            if !whole && !without_fifth {
                continue;
            }
            let rank = u8::from(root != bass) * 2 + u8::from(!whole);
            if best.is_none_or(|(r, i, _)| (rank, index) < (r, i)) {
                best = Some((rank, index, root));
            }
        }
    }
    best.map(|(_, quality, root)| (root, quality))
}

/// [`identify_mask`] for every shape, held over C: what the root is above
/// the bass and the quality, packed as `root << 8 | quality`, or
/// [`NO_SHAPE`]. A chord's name does not depend on which key it is played
/// in, so one table over C answers for all twelve.
static SHAPES: std::sync::LazyLock<[u16; 4096]> = std::sync::LazyLock::new(|| {
    let mut table = [NO_SHAPE; 4096];
    for (rel, entry) in table.iter_mut().enumerate() {
        if let Some((root, quality)) = identify_mask(rel as u16, 0) {
            *entry = u16::from(root) << 8 | quality as u16;
        }
    }
    table
});

/// A shape no quality names.
const NO_SHAPE: u16 = u16::MAX;

/// Build the shape table now. Anything that will ask [`name_held`] from the
/// audio thread calls this first, off it, so the one-time fill never runs
/// there.
pub fn warm_shapes() {
    std::sync::LazyLock::force(&SHAPES);
}

/// [`identify_mask`] in constant time: one rotation and one table read,
/// fit for the audio thread once [`warm_shapes`] has run.
#[must_use]
pub fn name_held(held: u16, bass: u8) -> Option<(u8, usize)> {
    let bass = bass % 12;
    if held & 1 << bass == 0 {
        return None;
    }
    let entry = SHAPES[usize::from(rotate12(held, bass))];
    (entry != NO_SHAPE).then(|| (((entry >> 8) as u8 + bass) % 12, usize::from(entry & 0xFF)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chord device stores its scale knob as a position in this table:
    /// the first eight must stay the eight it always had, in that order.
    #[test]
    fn the_chord_device_scales_keep_their_places() {
        let device: [&[u8]; 8] = [IONIAN, AEOLIAN, DORIAN, MIXOLYDIAN, LYDIAN, PHRYGIAN, HARMONIC_MINOR, MELODIC_MINOR];
        let words = ["major", "minor", "dorian", "mixo", "lydian", "phrygian", "harm min", "mel min"];
        for (i, (word, steps)) in KEY_SCALES[..8].iter().enumerate() {
            assert_eq!(*steps, device[i], "scale {i} moved");
            assert_eq!(*word, words[i], "scale {i} renamed");
        }
        assert_eq!(crate::midi_fx::SCALE_LABELS, words);
    }

    /// The table and the walk it was filled from agree on every shape in
    /// every key — the table is only ever a faster way to ask.
    #[test]
    fn the_shape_table_answers_as_the_walk_does() {
        for held in 0..4096u16 {
            for bass in 0..12u8 {
                assert_eq!(name_held(held, bass), identify_mask(held, bass), "held {held:#05x} over {bass}");
            }
        }
        // C7 over E: C E G Bb with E lowest.
        let c7 = 1 | 1 << 4 | 1 << 7 | 1 << 10;
        assert_eq!(name_held(c7, 4), Some((0, by_suffix("7").unwrap())));
        assert_eq!(name_held(c7, 5), None, "a bass that is not held names nothing");
        // The shapes a dropped fifth could misname, over C. A sixth chord
        // never drops its fifth; a sus shell keeps its own root.
        let over_c = |pcs: &[u8]| name_held(pcs.iter().fold(0, |m, &p| m | 1 << p), 0);
        let q = |s| by_suffix(s).unwrap();
        assert_eq!(over_c(&[0, 4, 9]), Some((9, q("m"))), "C E A is Am/C");
        assert_eq!(over_c(&[0, 3, 9]), Some((9, q("dim"))), "C Eb A is Adim/C");
        assert_eq!(over_c(&[0, 5, 10]), Some((0, q("7sus4"))), "C F Bb is C7sus4");
        assert_eq!(over_c(&[0, 2, 5, 10]), Some((0, q("9sus4"))), "C D F Bb is C9sus4");
        assert_eq!(over_c(&[0, 2, 5, 9, 10]), Some((0, q("13sus4"))), "C D F A Bb is C13sus4");
    }

    #[test]
    fn a_scale_mask_is_its_pitch_classes_from_the_root() {
        // D dorian is the C major scale's notes.
        assert_eq!(scale_mask(2, DORIAN), scale_mask(0, IONIAN));
        assert_eq!(scale_mask(0, BLUES), 1 | 1 << 3 | 1 << 5 | 1 << 6 | 1 << 7 | 1 << 10);
    }
}
