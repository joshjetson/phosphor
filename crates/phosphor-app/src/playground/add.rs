//! What `a` offers to put in a new circle: a file, or one of the song's
//! clips — each instrument track's, in the order the tracks and their
//! clips stand.

use crate::state::TrackState;

/// One row of the add list.
#[derive(Debug, Clone, PartialEq)]
pub enum AddRow {
    /// A WAV or an MP3, from the file picker.
    File,
    /// A clip of a song track, looped by the track's own instrument: the
    /// track by its mixer id, the clip by where it starts.
    Clip { track: usize, clip_start: i64, name: String, bars: f64 },
}

impl AddRow {
    /// The row as the list writes it.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::File => "a file \u{b7} wav or mp3\u{2026}".into(),
            Self::Clip { name, bars, .. } => format!("{name} \u{b7} {} bars", trim_number(*bars)),
        }
    }
}

/// `4`, not `4.0`; `1.5` as it is.
fn trim_number(n: f64) -> String {
    if (n - n.round()).abs() < 1e-6 {
        format!("{}", n.round() as i64)
    } else {
        format!("{n:.1}")
    }
}

/// The rows: a file first, then every clip an instrument plays — not an
/// audio track's recordings (load their file instead) nor a frozen
/// track's, whose clips play as one render on the song's own time.
#[must_use]
pub fn add_rows(tracks: &[TrackState], bar_ticks: i64) -> Vec<AddRow> {
    let mut rows = vec![AddRow::File];
    for track in tracks.iter().filter(|t| t.is_live() && !t.is_audio() && t.frozen.is_none()) {
        let Some(id) = track.mixer_id else { continue };
        // Numbered as the track's clips stand, in song order, from one.
        for (n, clip) in track.clips.iter().enumerate() {
            rows.push(AddRow::Clip {
                track: id,
                clip_start: clip.start_tick,
                name: format!("{} {}", track.name, n + 1),
                bars: clip.length_ticks as f64 / bar_ticks.max(1) as f64,
            });
        }
    }
    rows
}
