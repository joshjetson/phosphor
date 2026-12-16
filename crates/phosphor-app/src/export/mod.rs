//! Export: the song as an audio file, or as a MIDI file.
//!
//! One render ([`crate::render`]) feeds every file the player asked for —
//! a WAV, an MP3, or both from the same pass — and a loudness meter on the
//! way past, so the result card can say how loud the song came out without
//! reading the file back. Each file is written under a `.part` name and
//! only takes its real one when every file is whole
//! ([`crate::audio_file::PartFile`]).
//!
//! A MIDI file takes the other road: no render at all, the notes written
//! as the engine plays them ([`crate::midi_file::export`]), under the same
//! `.part` rule and onto the same result card.
//!
//! The settings are the song's: they are saved in the session, so a second
//! export is Space B Enter. Where the files go is the player's, kept in
//! `config.json` (see [`crate::config`]).

pub mod headless;
pub mod mp3;
mod running;

pub use running::Running;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::audio_file::{free_space, sync_folder, wav_bytes, Depth, PartFile, WavFile};
use crate::render::{self, Progress, Song, Span, Stopped};

// ── Settings ──

/// Which stretch of the song an export covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    /// Bar 1 to the end of the last clip, then the tail rings out.
    #[default]
    Song,
    /// The loop brace, cut at its end.
    Brace,
}

/// What files an export writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    Wav24,
    Wav16,
    WavFloat,
    Mp3,
    WavAndMp3,
    /// A Standard MIDI File: the notes, not the sound.
    Midi,
}

impl Format {
    pub const ALL: [Self; 6] = [Self::Wav24, Self::Wav16, Self::WavFloat, Self::Mp3, Self::WavAndMp3, Self::Midi];

    /// The WAV this format writes, if it writes one. The pair writes the
    /// default WAV beside its MP3.
    #[must_use]
    pub const fn wav(self) -> Option<Depth> {
        match self {
            Self::Wav24 | Self::WavAndMp3 => Some(Depth::Int24),
            Self::Wav16 => Some(Depth::Int16),
            Self::WavFloat => Some(Depth::Float32),
            Self::Mp3 | Self::Midi => None,
        }
    }

    /// Whether this writes sound — a render — rather than notes.
    #[must_use]
    pub const fn is_audio(self) -> bool {
        !matches!(self, Self::Midi)
    }

    #[must_use]
    pub const fn mp3(self) -> bool {
        matches!(self, Self::Mp3 | Self::WavAndMp3)
    }

    /// The extension the file the panel names carries: the WAV's, when
    /// there is one.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Midi => "mid",
            _ => "wav",
        }
    }

    /// [`Format::extension`] with its dot, as the picker's name line shows it.
    #[must_use]
    pub const fn dot_extension(self) -> &'static str {
        match self {
            Self::Mp3 => ".mp3",
            Self::Midi => ".mid",
            _ => ".wav",
        }
    }
}

/// An export's settings, as the song keeps them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportSettings {
    #[serde(default)]
    pub what: What,
    #[serde(default)]
    pub format: Format,
    /// One of [`mp3::BITRATES`].
    #[serde(default = "default_kbps")]
    pub mp3_kbps: u32,
    /// The rate to render at, or `0` for the song's own — the rate the
    /// engine is running at.
    #[serde(default)]
    pub rate: u32,
    /// The file name the player chose, without its extension; `None` for
    /// the song's own name. The folder is the player's, not the song's —
    /// see [`crate::config`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

fn default_kbps() -> u32 {
    mp3::BITRATES[0]
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self { what: What::Song, format: Format::Wav24, mp3_kbps: default_kbps(), rate: 0, name: None }
    }
}

/// The rates an export offers besides the song's own.
pub const RATES: [u32; 2] = [44_100, 48_000];

/// The rates an MP3 export is offered at — the encoder's own, of the
/// ones the panel offers.
const MP3_RATES: [u32; 2] = [44_100, 48_000];

/// What one file of an export is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wav(Depth),
    Mp3,
    Midi,
}

/// One file an export writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub kind: Kind,
}

impl ExportSettings {
    /// The rate this export renders at, given the song's.
    #[must_use]
    pub fn render_rate(&self, song_rate: u32) -> u32 {
        if self.rate == 0 { song_rate } else { self.rate }
    }

    /// Every file this export writes, from the path the panel names: the
    /// pair is the same name with each extension.
    #[must_use]
    pub fn targets(&self, named: &Path) -> Vec<Target> {
        let mut out = Vec::new();
        if let Some(depth) = self.format.wav() {
            out.push(Target { path: with_audio_extension(named, "wav"), kind: Kind::Wav(depth) });
        }
        if self.format.mp3() {
            out.push(Target { path: with_audio_extension(named, "mp3"), kind: Kind::Mp3 });
        }
        if self.format == Format::Midi {
            out.push(Target { path: with_audio_extension(named, "mid"), kind: Kind::Midi });
        }
        out
    }
}

/// `path` ending in `.ext` (`wav`, `mp3` or `mid`), by the one naming
/// rule — [`crate::paths::with_extension_for`]: `mix v1.2` is
/// `mix v1.2.wav`, and a `.wav` on the name of the MP3 of a pair is
/// swapped, as is a `.mid` or `.midi` on a name the panel moved to audio.
#[must_use]
pub fn with_audio_extension(path: &Path, ext: &str) -> PathBuf {
    crate::paths::with_extension_for(path.to_path_buf(), ext, &["wav", "mp3", "mid", "midi"])
}

/// `44.1 kHz`, `48 kHz`.
#[must_use]
pub fn khz(rate: u32) -> String {
    let text = format!("{:.1}", f64::from(rate) / 1000.0);
    format!("{} kHz", text.strip_suffix(".0").unwrap_or(&text))
}

// ── Names ──

/// What an export of this song is called before the player names it: the
/// session's name, or `untitled` and today's date for a song never saved.
#[must_use]
pub fn default_name(session: Option<&Path>, today: (i32, u32, u32)) -> String {
    session
        .and_then(Path::file_stem)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("untitled {:04}-{:02}-{:02}", today.0, today.1, today.2))
}

/// Today's date, `(year, month, day)`, where the player is. Windows gets
/// UTC: the date is only ever part of a file name.
#[must_use]
pub fn today() -> (i32, u32, u32) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    civil_from_days((now + utc_offset(now)).div_euclid(86_400))
}

#[cfg(unix)]
fn utc_offset(now: i64) -> i64 {
    let time = now as libc::time_t;
    // SAFETY: `localtime_r` reads the one `time_t` and writes the zeroed
    // `tm` it is handed; both outlive the call.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return 0;
    }
    #[allow(clippy::unnecessary_cast)] // `c_long` is not `i64` everywhere
    let offset = tm.tm_gmtoff as i64;
    offset
}

#[cfg(not(unix))]
fn utc_offset(_now: i64) -> i64 {
    0
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day)
}

// ── The job ──

/// One export, everything decided.
pub struct Job {
    pub song: Song,
    pub span: Span,
    pub rate: u32,
    pub mp3_kbps: u32,
    /// The files, as [`ExportSettings::targets`] names them.
    pub targets: Vec<Target>,
    /// The MP3's ID3 title.
    pub title: String,
    /// Threads to render over — see [`phosphor_core::parallel::audio_threads`].
    pub threads: usize,
}

/// Why an export cannot start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Nothing in the song sounds.
    EmptySong,
    /// The loop brace has no length.
    EmptyBrace,
    /// The MP3 encoder does not take this rate.
    Mp3Rate,
}

impl Refused {
    /// What to do about it, on the screen.
    #[must_use]
    pub fn sentence(self) -> String {
        match self {
            Self::EmptySong => "the song is empty \u{00b7} add a clip or a pattern first".into(),
            Self::EmptyBrace => "the loop brace is empty \u{00b7} set it with spc+l".into(),
            Self::Mp3Rate => "mp3 needs 44.1 or 48 kHz \u{00b7} change rate".into(),
        }
    }
}

/// What a finished export made.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub paths: Vec<PathBuf>,
    pub seconds: f64,
    /// Loudest sample, dBFS; `None` for silence.
    pub peak_db: Option<f32>,
    /// Integrated loudness, LUFS; `None` when nothing was loud enough.
    pub lufs: Option<f64>,
    pub tail_cut: bool,
    /// What a MIDI export wrote, in place of the sound's numbers.
    pub midi: Option<crate::midi_file::export::MidiSummary>,
}

impl Report {
    /// The result, a line each: every file, then its length, peak and
    /// loudness, then whether the tail was cut. The same words on the
    /// screen's card and on the command line.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.paths.iter().map(|p| p.display().to_string()).collect();
        let total = self.seconds.round() as u64;
        let length = format!("{}:{:02}", total / 60, total % 60);
        if let Some(midi) = &self.midi {
            lines.extend(midi.lines(length));
            return lines;
        }
        match self.peak_db {
            Some(db) => {
                let mut facts = vec![length, format!("peak {} dBFS", signed(f64::from(db)))];
                if let Some(lufs) = self.lufs {
                    facts.push(format!("{} LUFS", signed(lufs)));
                }
                lines.push(facts.join(" \u{00b7} "));
            }
            None => lines.push(format!(
                "{length} \u{00b7} the file is silent \u{00b7} check mutes, solos and the master"
            )),
        }
        if self.tail_cut {
            lines.push(format!(
                "tail cut at {} s \u{00b7} something was still ringing",
                render::TAIL_CAP_SECONDS
            ));
        }
        lines
    }
}

/// One decimal, with a real minus sign.
fn signed(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_prefix('-').map_or(text.clone(), |rest| format!("\u{2212}{rest}"))
}

/// Why an export made nothing.
#[derive(Debug)]
pub enum Failed {
    Cancelled,
    /// The disk has `free` bytes and the export could need `needed`.
    NoRoom { needed: u64, free: u64 },
    /// A sentence naming the file and what went wrong.
    Write(String),
}

impl Failed {
    /// What went wrong, in words that say what to do about it.
    #[must_use]
    pub fn sentence(&self) -> String {
        match self {
            Self::Cancelled => "export cancelled \u{00b7} nothing written".to_string(),
            Self::NoRoom { needed, free } => format!(
                "not enough disk space: needs up to {} MB, {} MB free \u{00b7} pick another folder",
                needed.div_ceil(1 << 20),
                free / (1 << 20)
            ),
            Self::Write(why) => format!("export failed: {why} \u{00b7} nothing written"),
        }
    }
}

/// One file on its way: a WAV or an MP3, and where it goes.
enum Sink {
    Wav(WavFile),
    // Boxed: the encoder carries its frame buffers inline.
    Mp3(Box<mp3::Mp3File>),
}

impl Sink {
    fn write(&mut self, block: &[f32]) -> std::io::Result<()> {
        match self {
            Self::Wav(file) => file.write(block),
            Self::Mp3(file) => file.write(block),
        }
    }

    fn close(self) -> std::io::Result<PartFile> {
        match self {
            Self::Wav(file) => file.close(),
            Self::Mp3(file) => file.close(),
        }
    }
}

impl Job {
    /// The export `settings` describe, of `song` — whose engine runs at
    /// `song_rate` and whose loop brace is `brace` — into the files named
    /// after `named`.
    ///
    /// The song plays from bar 1 to where it ends ([`crate::timeline::arranged_end`])
    /// and rings out; the brace plays exactly the brace.
    pub fn new(
        song: Song,
        settings: &ExportSettings,
        song_rate: u32,
        brace: (i64, i64),
        named: &Path,
    ) -> Result<Self, Refused> {
        let span = Self::check(&song.tracks, &song.tempo, settings, song_rate, brace)?;
        let rate = settings.render_rate(song_rate);
        let title = named.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Self {
            song,
            span,
            rate,
            mp3_kbps: settings.mp3_kbps,
            targets: settings.targets(named),
            title,
            threads: phosphor_core::parallel::audio_threads(),
        })
    }

    /// Whether these settings can export this song, and the stretch they
    /// would play — asked before any question about overwriting, so a
    /// refusal is the first thing said rather than the last.
    pub fn check(
        tracks: &[crate::state::TrackState],
        map: &phosphor_core::tempo_map::TempoMap,
        settings: &ExportSettings,
        song_rate: u32,
        brace: (i64, i64),
    ) -> Result<Span, Refused> {
        if settings.format.mp3() && !MP3_RATES.contains(&settings.render_rate(song_rate)) {
            return Err(Refused::Mp3Rate);
        }
        match settings.what {
            What::Song => {
                let end = crate::timeline::arranged_end(tracks, map).ok_or(Refused::EmptySong)?;
                Ok(Span { start: 0, end, tail: true })
            }
            What::Brace if brace.1 <= brace.0 => Err(Refused::EmptyBrace),
            What::Brace => Ok(Span { start: brace.0, end: brace.1, tail: false }),
        }
    }

    /// The most bytes these files could take: the song, plus a tail run to
    /// its cap. A WAV's size is exact for a given length; an MP3's is its
    /// bitrate's.
    #[must_use]
    pub fn bytes_needed(&self) -> u64 {
        let tail = if self.span.tail { render::TAIL_CAP_SECONDS } else { 0.0 };
        let frames = render::span_frames(self.span, self.rate, &self.song.tempo)
            + (tail * f64::from(self.rate)) as u64;
        self.targets
            .iter()
            .map(|target| match target.kind {
                Kind::Wav(depth) => wav_bytes(frames, 2, depth),
                Kind::Mp3 => frames * u64::from(self.mp3_kbps) * 125 / u64::from(self.rate.max(1)) + 4096,
                // Notes, not sound: a few bytes each, never worth a check.
                Kind::Midi => 0,
            })
            .sum()
    }

    /// Render and write. Nothing is left behind unless everything is: every
    /// file is closed under its `.part` name first, and only then do they
    /// all take their real names.
    pub fn run(&self, progress: &Progress) -> Result<Report, Failed> {
        if let Some(target) = self.targets.iter().find(|t| t.kind == Kind::Midi) {
            return self.write_midi(&target.path);
        }
        if let Some(first) = self.targets.first() {
            if let Some(free) = free_space(&first.path) {
                let needed = self.bytes_needed();
                if needed > free {
                    return Err(Failed::NoRoom { needed, free });
                }
            }
        }
        let shown = |path: &Path, e: std::io::Error| Failed::Write(format!("{}: {e}", path.display()));
        let mut sinks = Vec::with_capacity(self.targets.len());
        for target in &self.targets {
            let sink = match target.kind {
                Kind::Wav(depth) => WavFile::create(&target.path, self.rate, 2, depth).map(Sink::Wav),
                Kind::Mp3 => {
                    mp3::Mp3File::create(&target.path, self.rate, self.mp3_kbps, &self.title).map(|file| Sink::Mp3(Box::new(file)))
                }
                // Answered at the top of `run`.
                Kind::Midi => continue,
            };
            sinks.push(sink.map_err(|e| shown(&target.path, e))?);
        }
        let mut meter = phosphor_dsp::meter::LoudnessMeter::new(self.rate);
        // Which file refused a block, so the sentence names it.
        let mut refused = 0;
        let rendered = render::render(&self.song, self.span, self.rate, self.threads, progress, |block| {
            meter.feed(block);
            for (index, sink) in sinks.iter_mut().enumerate() {
                refused = index;
                sink.write(block)?;
            }
            Ok(())
        });
        let rendered = match rendered {
            Ok(rendered) => rendered,
            Err(Stopped::Cancelled) => return Err(Failed::Cancelled),
            Err(Stopped::Sink(e)) => return Err(shown(&self.targets[refused].path, e)),
        };
        let mut closed = Vec::with_capacity(sinks.len());
        for (sink, target) in sinks.into_iter().zip(&self.targets) {
            closed.push(sink.close().map_err(|e| shown(&target.path, e))?);
        }
        // Every file is whole and on the disk; what is left is renames.
        let mut paths = Vec::with_capacity(closed.len());
        for part in closed {
            let target = part.target().to_path_buf();
            paths.push(part.commit().map_err(|e| shown(&target, e))?);
        }
        if let Some(folder) = paths.first().and_then(|p| p.parent()) {
            sync_folder(folder);
        }
        Ok(Report {
            paths,
            seconds: rendered.frames as f64 / f64::from(self.rate),
            peak_db: phosphor_dsp::meter::db_of(meter.peak()),
            lufs: meter.integrated(),
            tail_cut: rendered.tail_cut,
            midi: None,
        })
    }

    /// The MIDI file: written whole in one go — there is nothing to render —
    /// and committed the way every export is. Milliseconds, so it runs
    /// where the render would and nothing waits on it.
    fn write_midi(&self, path: &Path) -> Result<Report, Failed> {
        let (bytes, summary) =
            crate::midi_file::export::song_to_midi(&self.song.tracks, &self.song.tempo, &self.song.chords, self.span, &self.title);
        let written = crate::midi_file::export::write(path, &bytes)
            .map_err(|e| Failed::Write(format!("{}: {e}", path.display())))?;
        Ok(Report {
            paths: vec![written],
            seconds: self.song.tempo.seconds_at(self.span.end) - self.song.tempo.seconds_at(self.span.start),
            peak_db: None,
            lufs: None,
            tail_cut: false,
            midi: Some(summary),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_come_out_as_the_calendar_has_them() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(default_name(None, (2026, 12, 5)), "untitled 2026-12-05");
        assert_eq!(default_name(Some(Path::new("/a/jam.phos")), (2026, 12, 5)), "jam");
    }

    /// The pair writes both files under one name; old sessions with no
    /// export block load at the defaults.
    #[test]
    fn the_settings_name_their_files_and_default_when_absent() {
        let pair = ExportSettings { format: Format::WavAndMp3, ..ExportSettings::default() };
        assert_eq!(
            pair.targets(Path::new("/m/jam.wav")),
            vec![
                Target { path: PathBuf::from("/m/jam.wav"), kind: Kind::Wav(Depth::Int24) },
                Target { path: PathBuf::from("/m/jam.mp3"), kind: Kind::Mp3 },
            ]
        );
        let back: ExportSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(back, ExportSettings::default());
        assert_eq!(back.render_rate(44_100), 44_100);
    }

    /// A dot in a name is part of the name; only a wav or mp3 ending is
    /// swapped.
    #[test]
    fn a_dotted_name_keeps_its_dot() {
        assert_eq!(with_audio_extension(Path::new("/m/mix v1.2"), "wav"), PathBuf::from("/m/mix v1.2.wav"));
        assert_eq!(with_audio_extension(Path::new("/m/mix v1.2.wav"), "mp3"), PathBuf::from("/m/mix v1.2.mp3"));
        assert_eq!(with_audio_extension(Path::new("/m/JAM.WAV"), "wav"), PathBuf::from("/m/JAM.WAV"), "a shouted extension is still the extension");
        assert_eq!(with_audio_extension(Path::new("/m/2026.12.15"), "mp3"), PathBuf::from("/m/2026.12.15.mp3"));
        assert_eq!(with_audio_extension(Path::new("/m/.wav"), "wav"), PathBuf::from("/m/.wav"));
    }

    #[test]
    fn rates_read_in_kilohertz() {
        assert_eq!(khz(44_100), "44.1 kHz");
        assert_eq!(khz(48_000), "48 kHz");
    }

    #[test]
    fn numbers_read_with_a_real_minus() {
        assert_eq!(signed(-1.04), "\u{2212}1.0");
        assert_eq!(signed(3.0), "3.0");
    }

    /// The MP3 encoder takes 32, 44.1 and 48 kHz; asked for anything else
    /// the export refuses before it starts, in words.
    #[test]
    fn an_mp3_at_a_rate_it_cannot_take_is_refused() {
        let mut tracks = crate::state::initial_tracks();
        let mut synth = crate::state::TrackState::new(
            "s",
            0,
            false,
            phosphor_core::project::TrackKind::Instrument,
            vec![crate::state::Clip::of_notes(
                0,
                3840,
                vec![phosphor_core::clip::NoteSnapshot { note: 60, velocity: 90, start_tick: 0, duration_ticks: 960, muted: false }],
            )],
        );
        synth.mixer_id = Some(0);
        tracks.insert(0, synth);
        let song = Song {
            tracks,
            tempo: std::sync::Arc::new(phosphor_core::tempo_map::TempoMap::default()),
            chords: std::sync::Arc::default(),
        };
        let mp3 = ExportSettings { format: Format::Mp3, ..ExportSettings::default() };
        let refused = Job::new(song.clone(), &mp3, 96_000, (0, 0), Path::new("/m/a.mp3")).err();
        assert_eq!(refused, Some(Refused::Mp3Rate));
        assert_eq!(refused.unwrap().sentence(), "mp3 needs 44.1 or 48 kHz \u{00b7} change rate");
        assert!(Job::new(song.clone(), &mp3, 48_000, (0, 0), Path::new("/m/a.mp3")).is_ok());
        let brace = ExportSettings { what: What::Brace, ..ExportSettings::default() };
        assert_eq!(Job::new(song, &brace, 48_000, (3840, 3840), Path::new("/m/a.wav")).err(), Some(Refused::EmptyBrace));
    }
}
