//! `phosphor --export song.phos out.wav`: the same export, with no screen.
//!
//! For a render farm of one: a Raspberry Pi in a cupboard, a script that
//! bounces every song in a folder, a machine reached over SSH. The session
//! is read the way opening it reads it ([`crate::session_load`]) and played
//! by the same renderer ([`crate::render`]), with the settings the song
//! last exported with — the format follows the name given.

use std::path::Path;

use super::{ExportSettings, Format, Job, What};
use crate::render::{Progress, Song};

/// The rate a song renders at when there is no audio device to ask: the
/// screen's "the song's" means the engine's, and here there is none.
const HEADLESS_RATE: u32 = 48_000;

/// Export `session` to `out`, saying what happens through `say`. `brace`
/// exports the loop brace instead of the whole song.
pub fn export(session: &Path, out: &Path, brace: bool, mut say: impl FnMut(&str)) -> Result<(), String> {
    let path = crate::paths::find_session(session);
    let file = crate::session::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let restored = crate::session_load::restore(&file, &crate::session_load::session_dir(&path));
    if restored.missing_samples > 0 {
        say(&format!(
            "{} sample file(s) are missing \u{00b7} their pads are silent in the export",
            restored.missing_samples
        ));
    }

    let mut settings = file.export.unwrap_or_default();
    settings.format = format_for(out, settings.format)?;
    settings.what = if brace { What::Brace } else { What::Song };
    let brace_ticks = file.transport.loop_ticks();
    let song = Song { tracks: crate::session_load::song_tracks(&file, restored), tempo_bpm: file.transport.tempo_bpm };
    let job = Job::new(song, &settings, HEADLESS_RATE, brace_ticks, out)?;

    say(&format!("exporting {} \u{2026}", out.display()));
    let report = job.run(&Progress::default()).map_err(|failed| failed.sentence())?;
    for line in report.lines() {
        say(&line);
    }
    Ok(())
}

/// The format a file name asks for: an `.mp3` is an MP3 at the song's
/// bitrate, a `.wav` is the song's WAV depth (24-bit unless it chose
/// another).
fn format_for(out: &Path, remembered: Format) -> Result<Format, String> {
    let ext = out.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("mp3") => Ok(Format::Mp3),
        Some("wav") => Ok(match remembered {
            Format::Wav16 | Format::WavFloat => remembered,
            _ => ExportSettings::default().format,
        }),
        _ => Err(format!("{}: export writes .wav or .mp3", out.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_picks_the_format() {
        assert_eq!(format_for(Path::new("a.mp3"), Format::Wav16), Ok(Format::Mp3));
        assert_eq!(format_for(Path::new("a.WAV"), Format::Wav16), Ok(Format::Wav16));
        assert_eq!(format_for(Path::new("a.wav"), Format::Mp3), Ok(Format::Wav24));
        assert!(format_for(Path::new("a.flac"), Format::Wav24).is_err());
    }
}
