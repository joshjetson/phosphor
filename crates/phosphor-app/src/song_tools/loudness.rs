//! `phosphor --loudness song.phos` (or an audio file): how loud it is, as
//! the streaming services measure it, and what each of them will do to it.
//!
//! A song is rendered exactly as `--export` renders it — the same open,
//! the same job, the same renderer, master chain and tail — and measured
//! on the way past, with nothing written. A WAV or an MP3 is read and
//! measured as it is. The meters are the master panel's and the export
//! card's ([`phosphor_dsp::meter`]): integrated loudness, the loudest
//! short-term reading, the loudness range (EBU Tech 3342) and the true
//! peak, so every reading in Phosphor agrees with every other.
//!
//! A mono file is measured as one channel, as BS.1770 sums the channels a
//! file has: the same sound in both sides of a stereo file reads 3 LU
//! louder, as it is when it plays through two speakers. A file of more
//! than two channels is refused in words rather than measured on two of
//! them.

use std::path::Path;
use std::sync::Arc;

use phosphor_dsp::meter::{LoudnessMeter, TruePeak};
use serde::Serialize;

use crate::export::headless::{self, Stopped};
use crate::export::{Format, What};
use crate::render::{self, Progress};

/// The ceiling the services ask a master's true peak to stay under.
pub const CEILING_DBTP: f64 = -1.0;

/// Within this of a target is on it.
const ON_TARGET_LU: f64 = 0.5;

/// Where a loud club master sits: no service turns these down or up.
pub const CLUB_LUFS: (f64, f64) = (-9.0, -6.0);

/// What a service does to a master quieter than its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Raise {
    /// Turns it up, but only as far as its true peak has room under the
    /// ceiling — no limiter in the way.
    ToCeiling,
    /// Plays it as it is: only louder masters are turned down.
    Never,
}

/// The services, their targets, and what each does to a quiet master.
const SERVICES: [(&str, f64, Raise); 4] = [
    ("Spotify", -14.0, Raise::ToCeiling),
    ("Apple Music", -16.0, Raise::ToCeiling),
    ("YouTube", -14.0, Raise::Never),
    ("Tidal / Amazon", -14.0, Raise::Never),
];

/// What was measured, in the units the services use; `None` where the
/// sound was too quiet, or too short, to read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reading {
    /// What was measured: the song's or the file's path.
    pub source: String,
    pub seconds: f64,
    pub rate: u32,
    pub integrated_lufs: Option<f64>,
    pub short_term_max_lufs: Option<f64>,
    pub loudness_range_lu: Option<f64>,
    pub true_peak_dbtp: Option<f64>,
    pub sample_peak_dbfs: Option<f64>,
}

/// One service's verdict.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    pub service: &'static str,
    pub target_lufs: f64,
    /// What it will do to the level, in dB: down below zero.
    pub change_db: f64,
    pub words: String,
}

/// The meters, fed as the sound streams past.
struct Meter {
    loudness: LoudnessMeter,
    true_peak: TruePeak,
    frames: u64,
}

impl Meter {
    fn new(rate: u32) -> Self {
        Self { loudness: LoudnessMeter::new(rate), true_peak: TruePeak::new(), frames: 0 }
    }

    /// Interleaved stereo frames.
    fn feed(&mut self, block: &[f32]) {
        self.loudness.feed(block);
        self.true_peak.feed(block);
        self.frames += (block.len() / 2) as u64;
    }

    fn reading(&self, source: String, rate: u32) -> Reading {
        let decibels = |level: f32| phosphor_dsp::meter::db_of(level).map(f64::from);
        Reading {
            source,
            seconds: self.frames as f64 / f64::from(rate.max(1)),
            rate,
            integrated_lufs: self.loudness.integrated(),
            short_term_max_lufs: self.loudness.short_term_max(),
            loudness_range_lu: self.loudness.range(),
            true_peak_dbtp: decibels(self.true_peak.peak()),
            sample_peak_dbfs: decibels(self.loudness.peak()),
        }
    }
}

/// The song at `session`, rendered as `--export` renders it and measured,
/// with nothing written; `progress.cancel` stops it.
pub fn of_song(
    session: &Path,
    progress: &Arc<Progress>,
    say: impl FnMut(&str),
    show: Option<&(dyn Fn(&str) + Sync)>,
) -> Result<Reading, Stopped> {
    let opened = headless::open(session, true, say)?;
    let source = opened.path.display().to_string();
    // The song's own export settings — its rate — as a WAV of the whole
    // song: the file `--export song.wav` would write.
    let mut settings = opened.file.export.clone().unwrap_or_default();
    settings.format = Format::Wav24;
    settings.what = What::Song;
    let job = headless::job(opened, &settings, Path::new("measure.wav"))?;
    let mut meter = Meter::new(job.rate);
    let rendered = headless::shown(&job, progress, show, || {
        render::render(&job.song, job.span, job.rate, job.threads, progress, |block| {
            meter.feed(block);
            Ok(())
        })
    });
    match rendered {
        Ok(_) => Ok(meter.reading(source, job.rate)),
        Err(render::Stopped::Cancelled) => Err(Stopped::Cancelled),
        Err(render::Stopped::Sink(e)) => Err(Stopped::Refused(e.to_string())),
    }
}

/// A WAV or an MP3 at `path`, measured as it is. A WAV of more than two
/// channels is refused: the reader keeps two, and a surround mix measured
/// on its front pair alone would be a wrong number given as a right one.
pub fn of_file(path: &Path) -> Result<Reading, String> {
    if !crate::audio_file::is_mp3(path) {
        if let Ok(shape) = crate::sampler::wav::wav_shape(path) {
            if shape.channels > 2 {
                return Err(format!(
                    "{} has {} channels \u{00b7} --loudness measures mono and stereo files; measure a stereo mix of it",
                    path.display(),
                    shape.channels
                ));
            }
        }
    }
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let len = file.metadata().ok().map(|m| m.len());
    let decoded = crate::audio_file::read_sound(std::io::BufReader::new(file), path, crate::audio_track::MAX_FRAMES, len)?;
    let pcm = decoded.pcm;
    let rate = pcm.sample_rate.round() as u32;
    let mut meter = Meter::new(rate);
    let mut block = Vec::with_capacity(render::BLOCK * 2);
    let channels = usize::from(pcm.channels.max(1));
    for chunk in pcm.data.chunks(render::BLOCK * channels) {
        block.clear();
        // One channel is one channel: the other side silent, not a copy.
        block.extend(chunk.chunks(channels).flat_map(|f| [f[0], if channels > 1 { f[1] } else { 0.0 }]));
        meter.feed(&block);
    }
    Ok(meter.reading(path.display().to_string(), rate))
}

/// Whether `path` is an audio file to measure as it is, rather than a song.
#[must_use]
pub fn is_audio_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["wav", "mp3"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// What each service does to a master that reads `reading`. Nothing for
/// silence.
#[must_use]
pub fn verdicts(reading: &Reading) -> Vec<Verdict> {
    let Some(lufs) = reading.integrated_lufs else { return Vec::new() };
    let peak = reading.true_peak_dbtp.unwrap_or(f64::NEG_INFINITY);
    SERVICES
        .iter()
        .map(|&(service, target, raise)| {
            let gap = target - lufs;
            let (change_db, words) = if gap.abs() < ON_TARGET_LU {
                (0.0, "on target \u{00b7} plays as it is".to_string())
            } else if gap < 0.0 {
                (gap, format!("turned down {:.1} dB", -gap))
            } else if raise == Raise::Never {
                (0.0, format!("plays as it is, {gap:.1} dB under the target"))
            } else {
                let room = (CEILING_DBTP - peak).max(0.0);
                if room >= gap {
                    (gap, format!("turned up {gap:.1} dB"))
                } else {
                    (room, format!("turned up only {room:.1} dB (peaks) \u{00b7} {:.1} dB under", gap - room))
                }
            };
            Verdict { service, target_lufs: target, change_db, words }
        })
        .collect()
}

/// Where the master sits against a loud club master's range.
#[must_use]
pub fn club(reading: &Reading) -> Option<String> {
    let lufs = reading.integrated_lufs?;
    let (low, high) = CLUB_LUFS;
    Some(if lufs < low {
        format!("{:.1} dB quieter than a loud club master", low - lufs)
    } else if lufs > high {
        format!("{:.1} dB louder than most club masters", lufs - high)
    } else {
        "in range for a loud club master".to_string()
    })
}

/// The reading as the terminal shows it, in 80 columns: the numbers, each
/// service's verdict, and a line for a true peak over the ceiling.
#[must_use]
pub fn lines(reading: &Reading) -> Vec<String> {
    use super::db;
    let mut lines = vec![
        format!("{} \u{00b7} {} at {}", reading.source, super::clock(reading.seconds), crate::export::khz(reading.rate)),
    ];
    if reading.integrated_lufs.is_none() {
        lines.push("  too quiet or too short to measure \u{00b7} check mutes, solos and the master".to_string());
        return lines;
    }
    let or_dash = |v: Option<f64>, unit: &str| v.map_or_else(|| "\u{2014}".to_string(), |v| format!("{} {unit}", db(Some(v))));
    lines.push(format!("  integrated      {}", or_dash(reading.integrated_lufs, "LUFS")));
    lines.push(format!("  short-term max  {}", or_dash(reading.short_term_max_lufs, "LUFS")));
    lines.push(format!("  true peak       {}", or_dash(reading.true_peak_dbtp, "dBTP")));
    lines.push(format!("  sample peak     {}", or_dash(reading.sample_peak_dbfs, "dBFS")));
    lines.push(format!(
        "  loudness range  {}",
        reading.loudness_range_lu.map_or_else(|| "\u{2014}".to_string(), |lu| format!("{lu:.1} LU"))
    ));
    lines.push(String::new());
    for verdict in verdicts(reading) {
        let label = format!("{} {}", verdict.service, db(Some(verdict.target_lufs)).trim_end_matches(".0"));
        lines.push(format!("  {label:<20}{}", verdict.words));
    }
    if let Some(club) = club(reading) {
        lines.push(format!("  {:<20}{club}", "club (\u{2212}9 to \u{2212}6)"));
    }
    if let Some(peak) = reading.true_peak_dbtp.filter(|&p| p > CEILING_DBTP) {
        lines.push(String::new());
        lines.push(format!("  true peak {} dBTP is over \u{2212}1 \u{00b7} it may clip once made an MP3 or AAC", db(Some(peak))));
        lines.push("  lower the limiter's ceiling to \u{2212}1 dB".to_string());
    }
    lines
}

/// The reading for a script: the numbers, rounded to a hundredth, and the
/// verdicts.
#[must_use]
pub fn json(reading: &Reading) -> serde_json::Value {
    let round = |v: Option<f64>| v.map(|v| (v * 100.0).round() / 100.0);
    serde_json::json!({
        "source": reading.source,
        "seconds": (reading.seconds * 1000.0).round() / 1000.0,
        "rate": reading.rate,
        "integrated_lufs": round(reading.integrated_lufs),
        "short_term_max_lufs": round(reading.short_term_max_lufs),
        "loudness_range_lu": round(reading.loudness_range_lu),
        "true_peak_dbtp": round(reading.true_peak_dbtp),
        "sample_peak_dbfs": round(reading.sample_peak_dbfs),
        "over_ceiling": reading.true_peak_dbtp.is_some_and(|p| p > CEILING_DBTP),
        "targets": verdicts(reading).iter().map(|v| serde_json::json!({
            "service": v.service,
            "target_lufs": v.target_lufs,
            "change_db": round(Some(v.change_db)),
            "verdict": v.words,
        })).collect::<Vec<_>>(),
        "club": club(reading),
    })
}

#[cfg(test)]
mod tests;
