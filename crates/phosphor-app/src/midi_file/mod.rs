//! Standard MIDI files: one read into a song, and a song written out as one.
//!
//! Four steps, a file each, so that each can be tested on its own:
//!
//! * [`read`] — the bytes of a `.mid` into [`SongMidi`]: the parts, the
//!   tempo and the signatures, all at Phosphor's 960 ticks to the quarter.
//!   Knows MIDI and nothing of tracks or instruments.
//! * [`import`] — a [`SongMidi`] into finished tracks for the song that is
//!   open: an instrument and a clip each, placed at the playhead's bar.
//! * [`export`] — the song's tracks back out as a type 1 file, from the
//!   same events the engine plays.
//! * [`gm`] — General MIDI's 128 programs and its drum kits, as the
//!   nearest sound Phosphor has; both ways.
//!
//! UI-free: the front end hands over bytes and a playhead and gets tracks
//! and sentences back.

pub mod export;
pub mod gm;
pub mod import;
pub mod read;

use phosphor_core::clip::{ClipEvent, NoteSnapshot};
use phosphor_core::tempo_map::{MeterPoint, TempoPoint};

/// The channel General MIDI plays drums on, counting from zero — the one a
/// player calls channel 10.
pub const DRUM_CHANNEL: u8 = 9;

/// The extensions a MIDI file goes by, lower case; the first is the one a
/// written file gets.
pub const EXTENSIONS: [&str; 2] = ["mid", "midi"];

/// [`EXTENSIONS`]' first with its dot, as a name line shows it.
pub const DOT_EXTENSION: &str = ".mid";

/// Whether a path names a MIDI file, by its extension.
#[must_use]
pub fn is_midi_path(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|ext| EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

/// What one MIDI track played on one channel: a track of its own once
/// imported.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The MIDI track's name, when the file gave it one.
    pub name: Option<String>,
    /// From zero; [`DRUM_CHANNEL`] is the drums.
    pub channel: u8,
    /// The first program change, which picks the sound.
    pub program: Option<u8>,
    /// Whether the MIDI track played on other channels too, so that the
    /// tracks it becomes need the channel in their names to be told apart.
    pub shares_track: bool,
    /// Ticks from the top of the file, each with its key's pressure.
    pub notes: Vec<NoteSnapshot>,
    /// Control change, pitch bend and channel pressure, in ticks from the
    /// top of the file, on channel 0 — a clip's events carry no channel.
    pub controls: Vec<ClipEvent>,
}

/// What reading left out, so that the result can say so rather than leave
/// it to be noticed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeftOut {
    /// Program changes after a channel's first: a track has one sound.
    pub program_changes: usize,
    /// Channels that moved controllers but played no notes.
    pub silent_parts: usize,
    /// Time signatures Phosphor cannot count (a 3/32, a 40/4).
    pub signatures: usize,
}

/// A whole MIDI file, read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SongMidi {
    pub parts: Vec<Part>,
    /// Every tempo change in the file, in the order found. Empty when the
    /// file states none.
    pub tempos: Vec<TempoPoint>,
    /// Every signature, likewise.
    pub meters: Vec<MeterPoint>,
    pub left_out: LeftOut,
    /// A file timed in frames rather than beats, laid out at 120 BPM.
    pub timecode: bool,
}

impl SongMidi {
    /// Every note in the file.
    #[must_use]
    pub fn note_count(&self) -> usize {
        self.parts.iter().map(|p| p.notes.len()).sum()
    }
}

/// A file's tempo — microseconds a quarter — as hundredths of a BPM, or
/// one of those back to microseconds: the same division either way,
/// rounded to the nearest.
fn flip_tempo(value: u32) -> u32 {
    let value = u64::from(value.max(1));
    u32::try_from((6_000_000_000 + value / 2) / value).unwrap_or(u32::MAX)
}

/// `count` and a noun, with the noun's plural when it needs one and a
/// thousands comma in the count: "1 track", "1,204 notes".
#[must_use]
pub fn counted(count: usize, one: &str, many: &str) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_as_words() {
        assert_eq!(counted(1, "note", "notes"), "1 note");
        assert_eq!(counted(0, "note", "notes"), "0 notes");
        assert_eq!(counted(1204, "note", "notes"), "1,204 notes");
        assert_eq!(counted(1_000_000, "note", "notes"), "1,000,000 notes");
    }

    #[test]
    fn midi_files_are_known_by_their_extension() {
        assert!(is_midi_path(std::path::Path::new("/a/song.mid")));
        assert!(is_midi_path(std::path::Path::new("SONG.MIDI")));
        assert!(!is_midi_path(std::path::Path::new("song.phos")));
        assert!(!is_midi_path(std::path::Path::new("mid")));
    }
}
