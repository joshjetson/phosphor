//! `phosphor --export song.phos out.wav`: the same export, with no screen
//! — and `out.mid` for the song as a MIDI file, and `--stems` for the
//! export panel's stems.
//!
//! For a render farm of one: a Raspberry Pi in a cupboard, a script that
//! bounces every song in a folder, a machine reached over SSH. The session
//! is read the way opening it reads it ([`crate::session_load`]) and played
//! by the same renderer ([`crate::render`]), with the settings the song
//! last exported with — the format follows the name given.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::{khz, ExportSettings, Files, Format, Job, Refused, What};
use crate::render::{Progress, Song};
use crate::session::SessionFile;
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

/// A song read for the command line: its file, where it was found, and
/// the song the renderer plays.
pub struct Opened {
    pub file: SessionFile,
    pub path: PathBuf,
    pub song: Song,
}

/// Read the song at `session` the way opening it reads it, telling `say`
/// what will be missing from a render of it when `audio` — a MIDI file is
/// the notes, and a missing sample costs it nothing. A file that is not
/// there, or will not read, is refused in words.
pub fn open(session: &Path, audio: bool, mut say: impl FnMut(&str)) -> Result<Opened, Stopped> {
    let path = crate::paths::find_session(session);
    let file = crate::session::load(&path).map_err(|e| Stopped::Refused(unreadable(&path, &e)))?;
    let restored = crate::session_load::restore(&file, &crate::session_load::session_dir(&path));
    if restored.missing_samples > 0 && audio {
        say(&format!(
            "{} sample file(s) are missing \u{00b7} their pads are silent in the export",
            restored.missing_samples
        ));
    }
    if restored.missing_tables > 0 && audio {
        say(&format!(
            "{} wavetable(s) are missing \u{00b7} those oscillators play Basic Shapes in the export",
            restored.missing_tables
        ));
    }
    let song = Song {
        tracks: crate::session_load::song_tracks(&file, restored),
        tempo: Arc::new(file.transport.tempo_map()),
        chords: Arc::new(crate::chords::ChordTrack::from_saved(&file.chords, file.key.as_ref()).to_engine()),
    };
    let plugins = crate::state::export_panel::missing_plugins(&song.tracks, &song.tempo, &song.chords);
    if plugins > 0 && audio {
        say(&format!(
            "{plugins} plugin(s) are missing \u{00b7} the export plays without them (their instruments silent)"
        ));
    }
    let external = crate::state::export_panel::external_synths(&song.tracks);
    if external > 0 && audio {
        say(&format!("{external} external synth(s) play in the room, not in the file \u{00b7} record them to audio first"));
    }
    Ok(Opened { file, path, song })
}

/// Why the song at `path` could not be read, and what to do about it: a
/// file that is not there, or one that is not a song this build reads.
#[must_use]
pub fn unreadable(path: &Path, error: &anyhow::Error) -> String {
    let shown = path.display();
    match error.downcast_ref::<std::io::Error>() {
        Some(e) if e.kind() == std::io::ErrorKind::NotFound => no_such_file(path),
        Some(e) => format!("{shown}: {e}"),
        None => format!(
            "{shown} will not read as a Phosphor song ({error}) \u{00b7} its kept versions may: phosphor --versions {shown}"
        ),
    }
}

/// What a command line says of a song that is not where it was named.
#[must_use]
pub fn no_such_file(path: &Path) -> String {
    format!("{}: no such file \u{00b7} check the name and the folder", path.display())
}

/// `--sample-rate` checked: refused, in words, outside 8000 to 192000.
fn check_rate(rate: Option<u32>) -> Result<(), Stopped> {
    match rate.filter(|r| !RATE_RANGE.contains(r)) {
        Some(rate) => Err(Stopped::Refused(format!(
            "--sample-rate {rate} is not a rate to render at \u{00b7} use one from 8000 to 192000, \
             such as 44100 or 48000"
        ))),
        None => Ok(()),
    }
}

/// The export `settings` make of `opened`, into files named after
/// `named` — refused in the words a command line needs.
pub fn job(opened: Opened, settings: &ExportSettings, named: &Path) -> Result<Job, Stopped> {
    let brace = opened.file.transport.loop_ticks();
    // "The song's" rate is the one it was last played at, saved with it —
    // so this renders the very file the export panel would.
    Job::new(opened.song, settings, opened.file.transport.sample_rate, brace, named).map_err(|refused| {
        Stopped::Refused(match refused {
            Refused::EmptyBrace => "the song's loop brace is empty \u{00b7} set it in phosphor (spc+l) and save, \
                                    or leave out --range loop"
                .to_string(),
            Refused::Mp3Rate => "mp3 needs 44.1 or 48 kHz \u{00b7} add --sample-rate 48000".to_string(),
            other => other.sentence(),
        })
    })
}

/// Run `work` — a render of `job` — showing its progress a few times a
/// second through `show`, when there is one, and ending with an empty line
/// so whoever draws it can end it.
pub fn shown<T>(job: &Job, progress: &Arc<Progress>, show: Option<&(dyn Fn(&str) + Sync)>, work: impl FnOnce() -> T) -> T {
    let running = Running::for_job(job, Arc::clone(progress));
    let done = AtomicBool::new(false);
    let outcome = std::thread::scope(|scope| {
        if let Some(show) = show {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    show(&running.line());
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
        }
        let outcome = work();
        done.store(true, Ordering::Relaxed);
        outcome
    });
    if let Some(show) = show {
        show("");
    }
    outcome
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
    check_rate(request.rate)?;
    // A name no format ends in is refused before the song is read; the
    // depth of a WAV is the song's, read with it.
    let audio = format_for(request.out, Format::default()).map_err(Stopped::Refused)?.is_audio();
    let opened = open(request.session, audio, &mut say)?;
    let mut settings = opened.file.export.clone().unwrap_or_default();
    settings.format = format_for(request.out, settings.format).map_err(Stopped::Refused)?;
    settings.what = if request.brace { What::Brace } else { What::Song };
    if let Some(rate) = request.rate {
        settings.rate = rate;
    }
    let job = job(opened, &settings, request.out)?;
    if settings.format.is_audio() {
        say(&format!("exporting {} \u{00b7} rendering at {}", request.out.display(), khz(job.rate)));
    } else {
        say(&format!("exporting {}", request.out.display()));
    }
    finish(&job, progress, say, show_progress)
}

/// Run `job` and say how it went.
fn finish(job: &Job, progress: &Arc<Progress>, mut say: impl FnMut(&str), show: Option<&(dyn Fn(&str) + Sync)>) -> Result<(), Stopped> {
    let report = shown(job, progress, show, || job.run(progress)).map_err(|failed| match failed {
        super::Failed::Cancelled => Stopped::Cancelled,
        other => Stopped::Refused(other.sentence()),
    })?;
    for line in report.lines() {
        say(&line);
    }
    Ok(())
}

/// What `--stems` asked for.
pub struct StemsRequest<'a> {
    pub session: &'a Path,
    /// The folder the `<song> stems` folder is made in.
    pub out: &'a Path,
    /// `--format`, or `None` for the song's own WAV depth.
    pub format: Option<Format>,
    pub rate: Option<u32>,
}

/// The export panel's stems of the song, from the command line: the same
/// plan ([`super::stems::plan`]), the same one render, into a new
/// `<song> stems` folder in `request.out` — the next free name when that
/// is taken, never one replaced. The result's first line is the folder.
pub fn stems(
    request: &StemsRequest<'_>,
    progress: &Arc<Progress>,
    mut say: impl FnMut(&str),
    show_progress: Option<&(dyn Fn(&str) + Sync)>,
) -> Result<(), Stopped> {
    check_rate(request.rate)?;
    let opened = open(request.session, true, &mut say)?;
    let mut settings = opened.file.export.clone().unwrap_or_default();
    settings.format = request.format.unwrap_or_else(|| wav_depth(settings.format));
    settings.files = Files::Stems;
    settings.what = What::Song;
    if let Some(rate) = request.rate {
        settings.rate = rate;
    }
    // The plan reads the rows as the panel's does: a group over its tracks.
    let nav = crate::state::NavState::new(crate::session_load::screen_rows(opened.song.tracks.clone()));
    let files = super::stems::plan(&nav);
    if let Some(note) = super::stems::solo_note(&nav.tracks) {
        say(&note);
    }
    let name = super::default_name(Some(&opened.path), super::today());
    let folder = super::stems::folder_for(request.out, &name);
    let job = job(opened, &settings, &request.out.join(&name))?.with_stems(files, folder);
    // Made only once the export can start, so a refusal leaves nothing.
    std::fs::create_dir_all(request.out).map_err(|e| Stopped::Refused(format!("{}: {e}", request.out.display())))?;
    say(&format!("exporting stems \u{00b7} rendering at {}", khz(job.rate)));
    finish(&job, progress, say, show_progress)
}

/// `--format`'s words: `wav24`, `wav16`, `float`, `mp3`.
pub fn stems_format(word: &str) -> Result<Format, String> {
    match word.to_ascii_lowercase().as_str() {
        "wav24" | "wav" => Ok(Format::Wav24),
        "wav16" => Ok(Format::Wav16),
        "float" | "wav_float" | "wavfloat" | "wav32" => Ok(Format::WavFloat),
        "mp3" => Ok(Format::Mp3),
        _ => Err(format!("--format {word} is not one phosphor writes \u{00b7} use wav24, wav16, float or mp3")),
    }
}

/// The WAV a song that last exported as `remembered` writes: its depth
/// when it chose one, else 24-bit.
fn wav_depth(remembered: Format) -> Format {
    match remembered {
        Format::Wav16 | Format::WavFloat => remembered,
        _ => ExportSettings::default().format,
    }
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
        Some("wav") => Ok(wav_depth(remembered)),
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

    #[test]
    fn the_stems_format_words_are_the_panels() {
        assert_eq!(stems_format("float"), Ok(Format::WavFloat));
        assert_eq!(stems_format("WAV16"), Ok(Format::Wav16));
        assert_eq!(stems_format("wav24"), Ok(Format::Wav24));
        assert!(stems_format("flac").unwrap_err().contains("use wav24, wav16, float or mp3"));
    }
}
