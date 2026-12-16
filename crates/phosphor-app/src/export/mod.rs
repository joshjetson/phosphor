//! Export: the song as an audio file.
//!
//! One render ([`crate::render`]) feeds every file the player asked for —
//! a WAV, an MP3, or both from the same pass — and a loudness meter on the
//! way past, so the result card can say how loud the song came out without
//! reading the file back. Each file is written under a `.part` name and
//! only takes its real one when it is whole ([`file::PartFile`]).
//!
//! The settings are the song's: they are saved in the session, so a second
//! export is Space B Enter. Where the files go is the player's, kept in
//! `config.json` (see [`crate::config`]).

pub mod file;
pub mod headless;
pub mod mp3;
pub mod wav;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::render::{self, Progress, Song, Span, Stopped};
use wav::Depth;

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
}

impl Format {
    pub const ALL: [Self; 5] = [Self::Wav24, Self::Wav16, Self::WavFloat, Self::Mp3, Self::WavAndMp3];

    /// The WAV this format writes, if it writes one. The pair writes the
    /// default WAV beside its MP3.
    #[must_use]
    pub const fn wav(self) -> Option<Depth> {
        match self {
            Self::Wav24 | Self::WavAndMp3 => Some(Depth::Int24),
            Self::Wav16 => Some(Depth::Int16),
            Self::WavFloat => Some(Depth::Float32),
            Self::Mp3 => None,
        }
    }

    #[must_use]
    pub const fn mp3(self) -> bool {
        matches!(self, Self::Mp3 | Self::WavAndMp3)
    }

    /// The extension the file the panel names carries: the WAV's, when
    /// there is one.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        if matches!(self, Self::Mp3) { "mp3" } else { "wav" }
    }
}

/// An export's settings, as the song keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
}

fn default_kbps() -> u32 {
    mp3::BITRATES[0]
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self { what: What::Song, format: Format::Wav24, mp3_kbps: default_kbps(), rate: 0 }
    }
}

/// The rates an export offers besides the song's own.
pub const RATES: [u32; 2] = [44_100, 48_000];

impl ExportSettings {
    /// The rate this export renders at, given the song's.
    #[must_use]
    pub fn render_rate(&self, song_rate: u32) -> u32 {
        if self.rate == 0 { song_rate } else { self.rate }
    }

    /// Every file this export writes, from the path the panel names: the
    /// pair is the same name with each extension.
    #[must_use]
    pub fn targets(&self, named: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if self.format.wav().is_some() {
            out.push(named.with_extension("wav"));
        }
        if self.format.mp3() {
            out.push(named.with_extension("mp3"));
        }
        out
    }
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

/// Today's date, `(year, month, day)`, in UTC — enough for a file name.
#[must_use]
pub fn today() -> (i32, u32, u32) {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    civil_from_days(days)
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
    pub format: Format,
    pub mp3_kbps: u32,
    /// The files, as [`ExportSettings::targets`] names them.
    pub targets: Vec<PathBuf>,
    /// The MP3's ID3 title.
    pub title: String,
    /// Threads to render over — see [`phosphor_core::parallel::audio_threads`].
    pub threads: usize,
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
}

impl Report {
    /// The result, a line each: every file, then its length, peak and
    /// loudness, then whether the tail was cut. The same words on the
    /// screen's card and on the command line.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.paths.iter().map(|p| p.display().to_string()).collect();
        let total = self.seconds.round() as u64;
        let mut facts = vec![format!("{}:{:02}", total / 60, total % 60)];
        facts.push(self.peak_db.map_or_else(|| "silent".to_string(), |db| format!("peak {db:.1} dB")));
        if let Some(lufs) = self.lufs {
            facts.push(format!("{lufs:.1} LUFS"));
        }
        lines.push(facts.join(" \u{00b7} "));
        if self.tail_cut {
            lines.push(format!("tail cut at {} s \u{00b7} something was still ringing", render::TAIL_CAP_SECONDS));
        }
        lines
    }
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

/// Why an export made nothing.
#[derive(Debug)]
pub enum Failed {
    Cancelled,
    /// The disk has `free` bytes and the export could need `needed`.
    NoRoom { needed: u64, free: u64 },
    /// A sentence naming the file and what went wrong.
    Write(String),
}

impl Job {
    /// The export `settings` describe, of `song` — whose engine runs at
    /// `song_rate` and whose loop brace is `brace` — into the files named
    /// after `named`. `Err` is a sentence for the player.
    ///
    /// The song plays from bar 1 to where it ends ([`crate::timeline::song_end`])
    /// and rings out; the brace plays exactly the brace.
    pub fn new(
        song: Song,
        settings: &ExportSettings,
        song_rate: u32,
        brace: (i64, i64),
        named: &Path,
    ) -> Result<Self, String> {
        let span = match settings.what {
            What::Song => {
                let end = crate::timeline::song_end(&song.tracks)
                    .ok_or("the song is empty \u{00b7} add a clip or a pattern first")?;
                Span { start: 0, end, tail: true }
            }
            What::Brace => {
                if brace.1 <= brace.0 {
                    return Err("the loop brace is empty \u{00b7} set it with spc+l".into());
                }
                Span { start: brace.0, end: brace.1, tail: false }
            }
        };
        let title = named.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Self {
            song,
            span,
            rate: settings.render_rate(song_rate),
            format: settings.format,
            mp3_kbps: settings.mp3_kbps,
            targets: settings.targets(named),
            title,
            threads: phosphor_core::parallel::audio_threads(),
        })
    }

    /// The most bytes these files could take: the song, plus a tail run to
    /// its cap. A WAV's size is exact for a given length; an MP3's is its
    /// bitrate's.
    #[must_use]
    pub fn bytes_needed(&self) -> u64 {
        let tail = if self.span.tail { render::TAIL_CAP_SECONDS } else { 0.0 };
        let frames = render::span_frames(self.span, self.rate, self.song.tempo_bpm)
            + (tail * f64::from(self.rate)) as u64;
        let wav = self.format.wav().map_or(0, |depth| wav::wav_bytes(frames, 2, depth));
        let mp3 = if self.format.mp3() {
            frames * u64::from(self.mp3_kbps) * 125 / u64::from(self.rate.max(1)) + 4096
        } else {
            0
        };
        wav + mp3
    }

    /// Render and write. Nothing is left behind unless everything is.
    pub fn run(&self, progress: &Progress) -> Result<Report, Failed> {
        if let Some(dir) = self.targets.first() {
            if let Some(free) = file::free_space(dir) {
                let needed = self.bytes_needed();
                if needed > free {
                    return Err(Failed::NoRoom { needed, free });
                }
            }
        }
        let shown = |path: &Path, e: std::io::Error| Failed::Write(format!("{}: {e}", path.display()));
        let mut wav = None;
        let mut mp3 = None;
        for target in &self.targets {
            if target.extension().is_some_and(|e| e == "mp3") {
                let file = mp3::Mp3File::create(target, self.rate, self.mp3_kbps, &self.title)
                    .map_err(|e| shown(target, e))?;
                mp3 = Some((file, target.clone()));
            } else if let Some(depth) = self.format.wav() {
                let file = wav::WavFile::create(target, self.rate, 2, depth).map_err(|e| shown(target, e))?;
                wav = Some((file, target.clone()));
            }
        }
        let mut meter = phosphor_dsp::meter::LoudnessMeter::new(self.rate);
        let rendered = render::render(&self.song, self.span, self.rate, self.threads, progress, |block| {
            meter.feed(block);
            if let Some((file, _)) = wav.as_mut() {
                file.write(block)?;
            }
            if let Some((file, _)) = mp3.as_mut() {
                file.write(block)?;
            }
            Ok(())
        });
        let rendered = match rendered {
            Ok(rendered) => rendered,
            Err(Stopped::Cancelled) => return Err(Failed::Cancelled),
            // Which of the files refused is not known here; they share a
            // folder, and the folder is what the player has to change.
            Err(Stopped::Sink(e)) => return Err(shown(&self.targets[0], e)),
        };
        let mut paths = Vec::new();
        if let Some((file, path)) = wav {
            paths.push(file.finish().map_err(|e| shown(&path, e))?);
        }
        if let Some((file, path)) = mp3 {
            paths.push(file.finish().map_err(|e| shown(&path, e))?);
        }
        let peak = meter.peak();
        Ok(Report {
            paths,
            seconds: rendered.frames as f64 / f64::from(self.rate),
            peak_db: (peak > 0.0).then(|| 20.0 * peak.log10()),
            lufs: meter.integrated(),
            tail_cut: rendered.tail_cut,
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
            vec![PathBuf::from("/m/jam.wav"), PathBuf::from("/m/jam.mp3")]
        );
        let back: ExportSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(back, ExportSettings::default());
        assert_eq!(back.render_rate(44_100), 44_100);
    }
}
