//! Chord names in and out: what a player types read into a [`Chord`], and
//! a set of played notes named — the parser's inverse, which `r` learns
//! with and which names the chords a progression stamps.

use super::vocab::QUALITIES;
use super::Chord;

/// What a typed name turned out to be: a chord, or "no chord".
pub type Parsed = Option<Chord>;

/// The words for a name the parser cannot read.
fn refusal(text: &str) -> String {
    format!("can't read '{text}' \u{00b7} try Cm7 or F#maj9")
}

/// Read a chord name: a root (`C`, `F#`, `Bb`), a quality (`m7`, `maj9`,
/// `7b9`, `sus4` and the usual other spellings — `-7`, `Δ`, `ø`, `°`), and
/// an optional bass after a slash (`C/E`). `N.C.` is "no chord". Anything
/// else is refused in words that say what would work.
pub fn parse(text: &str) -> Result<Parsed, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("type a chord name \u{00b7} like Cm7 or F#maj9".to_string());
    }
    let squashed: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if matches!(squashed.to_lowercase().as_str(), "n.c." | "n.c" | "nc" | "n/c" | "x") {
        return Ok(None);
    }
    let (root, flats, rest) = read_note(&squashed).ok_or_else(|| refusal(trimmed))?;
    // A slash names a bass only when what follows it is a note: `C6/9` is a
    // quality with a slash in it, `C/E` a C over E.
    let (quality_text, bass) = match rest.rfind('/') {
        Some(at) => match read_note(&rest[at + 1..]) {
            Some((bass, bass_flats, "")) => (&rest[..at], Some((bass, bass_flats))),
            _ => (rest, None),
        },
        None => (rest, None),
    };
    let quality = read_quality(quality_text).ok_or_else(|| refusal(trimmed))?;
    let bass = bass.filter(|&(b, _)| b != root);
    Ok(Some(Chord { root, quality, bass: bass.map(|(b, _)| b), flats, bass_flats: bass.is_some_and(|(_, f)| f) }))
}

/// A note name at the start of `text`: its pitch class, whether it was
/// spelled with a flat, and what follows it.
fn read_note(text: &str) -> Option<(u8, bool, &str)> {
    let (semitones, flats, rest) = read_spelled(text)?;
    Some((semitones.rem_euclid(12) as u8, flats, rest))
}

/// [`read_note`] before it wraps: semitones above the octave's C, so `Cb`
/// is -1 and `B#` is 12 — what a note name with an octave after it needs
/// to land in the right octave.
pub(crate) fn read_spelled(text: &str) -> Option<(i32, bool, &str)> {
    let mut chars = text.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let natural = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let after_letter = chars.as_str();
    let (shift, flats, rest) = match after_letter.chars().next() {
        Some('#' | '\u{266F}') => (1, false, &after_letter[after_letter.chars().next()?.len_utf8()..]),
        Some('b' | '\u{266D}') => (-1, true, &after_letter[after_letter.chars().next()?.len_utf8()..]),
        _ => (0, false, after_letter),
    };
    Some((natural + shift, flats, rest))
}

/// The quality a suffix spells, by its index in [`QUALITIES`].
///
/// Case matters in one place only: a capital `M` straight after the root is
/// major (`CM7`) where a small one is minor (`Cm7`). Everything else is
/// compared in lower case without brackets, so `Cmaj7(#11)`, `CMAJ7#11`
/// and `Cmaj7#11` are one chord.
fn read_quality(text: &str) -> Option<usize> {
    let mut s = text.replace(['(', ')'], "");
    // Symbols that stand for whole words.
    if s == "\u{0394}" || s == "^" {
        s = "maj7".to_string();
    }
    s = s.replace(['\u{0394}', '^'], "maj").replace('\u{2013}', "-");
    // `M` (alone, or before a number or an alteration) is major; `mM` the
    // minor-major.
    let starts_major = |rest: &str| rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_digit() || c == '#' || c == 'b');
    if let Some(rest) = s.strip_prefix('M') {
        if starts_major(rest) {
            s = format!("maj{rest}");
        }
    } else if let Some(rest) = s.strip_prefix("mM") {
        if starts_major(rest) {
            s = format!("mmaj{rest}");
        }
    }
    let lower = s.to_lowercase();
    QUALITIES.iter().position(|q| q.suffix.to_lowercase() == lower || q.aliases.contains(&lower.as_str()))
}

/// Name the notes a hand is holding: the chord whose tones are exactly
/// these pitch classes, the lowest note its bass — the vocabulary's own
/// recognition ([`phosphor_core::chord_vocab::identify_mask`]), the one the
/// left-hand device on the audio thread reads from a table, so a learned
/// chord and a played one can never be named two ways. `None` when no root
/// makes a chord of it.
#[must_use]
pub fn identify(notes: &[u8]) -> Option<Chord> {
    let bass = *notes.iter().min()? % 12;
    let held = notes.iter().fold(0u16, |m, &n| m | 1 << (n % 12));
    let (root, quality) = phosphor_core::chord_vocab::identify_mask(held, bass)?;
    Some(Chord::spelled(root, quality, Some(bass)))
}

/// The name of the chord a left-hand device hears: `C7/E` when the shape
/// has a name, the notes themselves — `C Db D`, at most six — when it does
/// not, spelled the way a lead sheet spells notes nobody typed.
#[must_use]
pub fn heard_name(heard: &phosphor_core::midi_fx::Heard) -> String {
    if let Some(quality) = heard.quality {
        return Chord::spelled(heard.root, quality, Some(heard.bass)).name();
    }
    let names: Vec<&str> = (0..12u8)
        .map(|k| (heard.bass + k) % 12)
        .filter(|pc| heard.tones & 1 << pc != 0)
        .take(6)
        .map(|pc| phosphor_midi::note::pitch_class_spelled(pc, super::flat_by_default(pc, None)))
        .collect();
    names.join(" ")
}
