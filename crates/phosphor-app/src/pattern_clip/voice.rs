//! What a pattern's words play on the track it is on.
//!
//! On a drum machine a word is a job — `bd` the kick, `hh` the closed hat —
//! and the kit says which note does that job ([`DrumKit::role_note`]), the
//! same question the step sequencer's rows ask, so `bd` is the kick on a kit
//! that keeps its kick somewhere other than 36. On anything played from a
//! keyboard a word is a note name, `c3` or `eb4`, with octave 3 when none is
//! written, as Strudel reads it — `c` is C3, MIDI 48, below Phosphor's
//! middle C4. A number is a MIDI note everywhere: the number the roll and a
//! MIDI file show, where a pad number would change from kit to kit.

use phosphor_dsp::drum_rack::{DrumKit, DrumRole};

/// The instrument a pattern is read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    /// A keyboard instrument: note names and numbers.
    Keys,
    /// A drum machine on this kit, or — `None` — pads laid out on General
    /// MIDI (a sampler, a kit of the player's own): drum names, note names
    /// and numbers.
    Drums(Option<DrumKit>),
}

/// A word the drums read, and the job it names.
const DRUM_WORDS: &[(&str, DrumRole)] = &[
    ("bd", DrumRole::Kick),
    ("kick", DrumRole::Kick),
    ("sn", DrumRole::Snare),
    ("sd", DrumRole::Snare),
    ("snare", DrumRole::Snare),
    ("rim", DrumRole::Rim),
    ("rs", DrumRole::Rim),
    ("cp", DrumRole::Clap),
    ("clap", DrumRole::Clap),
    ("hh", DrumRole::ClosedHat),
    ("ch", DrumRole::ClosedHat),
    ("ph", DrumRole::PedalHat),
    ("oh", DrumRole::OpenHat),
    ("lt", DrumRole::LowTom),
    ("mt", DrumRole::MidTom),
    ("tom", DrumRole::MidTom),
    ("ht", DrumRole::HighTom),
    ("cr", DrumRole::Crash),
    ("cy", DrumRole::Crash),
    ("crash", DrumRole::Crash),
    ("rd", DrumRole::Ride),
    ("ride", DrumRole::Ride),
];

/// Sounds General MIDI has that no kit names a job for, read only where
/// the kit is laid out on General MIDI.
const GM_WORDS: &[(&str, u8)] = &[("cb", 56), ("tb", 54), ("rb", 53)];

/// The short words offered when one is not known, in the order a beat is
/// built from.
const OFFERED: &[&str] = &["bd", "sn", "hh", "oh", "cp", "rim", "lt", "mt", "ht", "cr", "rd"];

type Refusal = (String, Option<String>);

impl Voice {
    /// How `track` reads a pattern, or `None` on a track that plays no
    /// notes — an audio track, a return, a group.
    #[must_use]
    pub fn of_track(track: &crate::state::TrackState) -> Option<Self> {
        use crate::state::InstrumentType;
        if track.is_audio() || track.is_bus() || track.is_group() {
            return None;
        }
        Some(match track.instrument_type {
            Some(InstrumentType::DrumRack) => Self::Drums(track.drum_kit()),
            Some(InstrumentType::Sampler) => Self::Drums(None),
            _ => Self::Keys,
        })
    }

    /// The note `word` plays — `index` is Strudel's `bd:1`, the second kick
    /// — or the words for why it plays none.
    pub fn resolve(&self, word: &str, index: Option<u8>) -> Result<u8, Refusal> {
        let lower = word.to_lowercase();
        let Self::Drums(kit) = *self else {
            if index.is_some() {
                return Err(("`:` picks a drum's second sound".into(), Some("notes don't take it".into())));
            }
            return note_name(&lower).ok_or_else(|| {
                let drum = DRUM_WORDS.iter().any(|(w, _)| *w == lower);
                let what = if drum { format!("'{word}' is a drum") } else { format!("'{word}' is not a note") };
                (what, Some("this track plays notes, like c3 eb3 g3 or 60".into()))
            });
        };
        if let Some(&(_, role)) = DRUM_WORDS.iter().find(|(w, _)| *w == lower) {
            let role = match (index.unwrap_or(0), role) {
                (0, role) => role,
                (1, DrumRole::Kick) => DrumRole::AltKick,
                (1, DrumRole::Snare) => DrumRole::AltSnare,
                (1, DrumRole::ClosedHat) => DrumRole::PedalHat,
                _ => return Err((format!("{word} has one sound here"), Some("bd:1 sn:1 hh:1 have a second".into()))),
            };
            return role_note(kit, role).ok_or_else(|| (format!("this kit has no {}", role.name()), Some(self.offer())));
        }
        if let Some(&(_, note)) = GM_WORDS.iter().find(|(w, _)| *w == lower) {
            if kit.is_none_or(DrumKit::is_gm) && index.is_none() {
                return Ok(note);
            }
        }
        // A note name on the drums has its octave written: `c2` is a note,
        // while `cb` or `e` alone is far likelier a drum mistyped.
        if index.is_none() && lower.ends_with(|c: char| c.is_ascii_digit()) {
            if let Some(note) = note_name(&lower) {
                return Ok(note);
            }
        }
        Err((format!("no drum called '{word}'"), Some(self.offer())))
    }

    /// "try bd sn hh …": the words this kit plays, a few of them.
    fn offer(&self) -> String {
        let kit = match self {
            Self::Drums(kit) => *kit,
            Self::Keys => None,
        };
        let words: Vec<&str> = OFFERED
            .iter()
            .copied()
            .filter(|w| DRUM_WORDS.iter().any(|(d, role)| d == w && role_note(kit, *role).is_some()))
            .take(7)
            .collect();
        format!("try {}", words.join(" "))
    }
}

fn role_note(kit: Option<DrumKit>, role: DrumRole) -> Option<u8> {
    kit.map_or(Some(role.gm_note()), |k| k.role_note(role))
}

/// `c3`, `eb4`, `f#2`, `cs3`, `a`: a note name, octave 3 when none is
/// given. The letter and the accidental are the chord names' own reading.
fn note_name(word: &str) -> Option<u8> {
    let (mut semitones, _, mut rest) = crate::chords::read_spelled(word)?;
    // `s` is Strudel's other sharp, straight after the letter: `cs3` is C#3.
    if rest.len() + 1 == word.len() {
        if let Some(after) = rest.strip_prefix('s') {
            semitones += 1;
            rest = after;
        }
    }
    let octave: i32 = match rest {
        "" => 3,
        digits if digits.len() <= 2 && digits.chars().all(|c| c.is_ascii_digit()) => digits.parse().ok()?,
        _ => return None,
    };
    let note = (octave + phosphor_midi::note::OCTAVE_OFFSET) * 12 + semitones;
    u8::try_from(note).ok().filter(|&n| n <= 127)
}
