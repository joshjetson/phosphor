//! `phosphor --export song.phos out.wav`: the same export, with no screen
//! — and `out.mid` for the song as a MIDI file.
//!
//! For a render farm of one: a Raspberry Pi in a cupboard, a script that
//! bounces every song in a folder, a machine reached over SSH. The session
//! is read the way opening it reads it ([`crate::session_load`]) and played
//! by the same renderer ([`crate::render`]), with the settings the song
//! last exported with — the format follows the name given.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::{khz, ExportSettings, Format, Job, Refused, What};
use crate::render::{Progress, Song};
use super::Running;

/// The rates `--sample-rate` is taken at for an export.
const RATE_RANGE: std::ops::RangeInclusive<u32> = 8_000..=192_000;

/// How a headless export ended without a file.
#[derive(Debug)]
pub enum Stopped {
    /// `progress.cancel` was set — Ctrl+C.
    Cancelled,
    /// A sentence for the terminal.
    Refused(String),
}

/// What the command line asked for.
pub struct Request<'a> {
    pub session: &'a Path,
    pub out: &'a Path,
    /// The loop brace instead of the whole song.
    pub brace: bool,
    /// `--sample-rate`, which wins over the rate the song saved. Taken from
    /// 8000 to 192000; anything else is refused rather than guessed at.
    pub rate: Option<u32>,
}

/// Export as `request` says, telling the terminal through `say` and, when
/// there is `show_progress`, the progress a few times a second — finished
/// with an empty line, so whoever draws it can end it. Setting
/// `progress.cancel` stops it at the next block, with nothing written.
pub fn export(
    request: &Request<'_>,
    progress: &Arc<Progress>,
    mut say: impl FnMut(&str),
    show_progress: Option<&(dyn Fn(&str) + Sync)>,
) -> Result<(), Stopped> {
    let refuse = |message: String| Stopped::Refused(message);
    if let Some(rate) = request.rate.filter(|r| !RATE_RANGE.contains(r)) {
        return Err(refuse(format!(
            "--sample-rate {rate} is not a rate to render at \u{00b7} use one from 8000 to 192000, \
             such as 44100 or 48000"
        )));
    }
    let path = crate::paths::find_session(request.session);
    let file = crate::session::load(&path).map_err(|e| refuse(format!("{}: {e}", path.display())))?;
    let restored = crate::session_load::restore(&file, &crate::session_load::session_dir(&path));
    let mut settings = file.export.clone().unwrap_or_default();
    settings.format = format_for(request.out, settings.format).map_err(refuse)?;
    // A MIDI file is the notes: a missing sample costs it nothing.
    if restored.missing_samples > 0 && settings.format.is_audio() {
        say(&format!(
            "{} sample file(s) are missing \u{00b7} their pads are silent in the export",
            restored.missing_samples
        ));
    }
    if restored.missing_tables > 0 && settings.format.is_audio() {
        say(&format!(
            "{} wavetable(s) are missing \u{00b7} those oscillators play Basic Shapes in the export",
            restored.missing_tables
        ));
    }
    settings.what = if request.brace { What::Brace } else { What::Song };
    if let Some(rate) = request.rate {
        settings.rate = rate;
    }
    let brace_ticks = file.transport.loop_ticks();
    let song = Song {
        tracks: crate::session_load::song_tracks(&file, restored),
        tempo: Arc::new(file.transport.tempo_map()),
        chords: Arc::new(crate::chords::ChordTrack::from_saved(&file.chords, file.key.as_ref()).to_engine()),
    };
    let plugins = crate::state::export_panel::missing_plugins(&song.tracks, &song.tempo, &song.chords);
    if plugins > 0 && settings.format.is_audio() {
        say(&format!(
            "{plugins} plugin(s) are missing \u{00b7} the export plays without them (their instruments silent)"
        ));
    }
    let external = crate::state::export_panel::external_synths(&song.tracks);
    if external > 0 && settings.format.is_audio() {
        say(&format!("{external} external synth(s) play in the room, not in the file \u{00b7} record them to audio first"));
    }
    // "The song's" rate is the one it was last played at, saved with it —
    // so this renders the very file the export panel would.
    let job = Job::new(song, &settings, file.transport.sample_rate, brace_ticks, request.out).map_err(|refused| {
        refuse(match refused {
            Refused::EmptyBrace => "the song's loop brace is empty \u{00b7} set it in phosphor (spc+l) and save, \
                                    or leave out --range loop"
                .to_string(),
            Refused::Mp3Rate => "mp3 needs 44.1 or 48 kHz \u{00b7} add --sample-rate 48000".to_string(),
            other => other.sentence(),
        })
    })?;

    if settings.format.is_audio() {
        say(&format!("exporting {} \u{00b7} rendering at {}", request.out.display(), khz(job.rate)));
    } else {
        say(&format!("exporting {}", request.out.display()));
    }
    let running = Running::for_job(&job, Arc::clone(progress));
    let done = AtomicBool::new(false);
    let outcome = std::thread::scope(|scope| {
        if let Some(show) = show_progress {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    show(&running.line());
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
        }
        let outcome = job.run(progress);
        done.store(true, Ordering::Relaxed);
        outcome
    });
    if let Some(show) = show_progress {
        show("");
    }
    let report = outcome.map_err(|failed| match failed {
        super::Failed::Cancelled => Stopped::Cancelled,
        other => refuse(other.sentence()),
    })?;
    for line in report.lines() {
        say(&line);
    }
    Ok(())
}

/// The format a file name asks for: an `.mp3` is an MP3 at the song's
/// bitrate, a `.mid` a MIDI file, a `.wav` is the song's WAV depth (24-bit
/// unless it chose another).
fn format_for(out: &Path, remembered: Format) -> Result<Format, String> {
    if crate::midi_file::is_midi_path(out) {
        return Ok(Format::Midi);
    }
    let ext = out.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("mp3") => Ok(Format::Mp3),
        Some("wav") => Ok(match remembered {
            Format::Wav16 | Format::WavFloat => remembered,
            _ => ExportSettings::default().format,
        }),
        _ => Err("end the file name in .wav, .mp3 or .mid".to_string()),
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
        assert_eq!(format_for(Path::new("a.MID"), Format::Wav24), Ok(Format::Midi));
        assert_eq!(format_for(Path::new("a.midi"), Format::Mp3), Ok(Format::Midi));
        assert_eq!(format_for(Path::new("a.flac"), Format::Wav24), Err("end the file name in .wav, .mp3 or .mid".into()));
    }
}
