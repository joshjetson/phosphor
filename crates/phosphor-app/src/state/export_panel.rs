//! The export panel (Space+B): its rows, what they say, and the run.
//!
//! The quantize panel's grammar: j/k walk the rows, h/l change the one the
//! cursor is on, Enter acts, Esc backs out. It opens on "▶ export", so a
//! song exported once before goes out again as Space B Enter. While the
//! render runs the rows give way to its progress; when it is done, to what
//! it made.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use crate::export::{mp3, ExportSettings, Format, Report, What, RATES};
use crate::render::Progress;
use crate::timeline::TICKS_PER_BAR;

use super::TrackState;

/// One row of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    What,
    Format,
    /// The MP3's bitrate; only there while the format writes an MP3.
    Bitrate,
    Rate,
    Files,
    To,
    Export,
}

/// What the panel is showing.
#[derive(Debug, Default)]
pub enum Phase {
    /// The rows.
    #[default]
    Settings,
    /// A render on its way.
    Running(Running),
    /// What the last one made.
    Done(Report),
}

/// A render on its way, as the panel watches it.
#[derive(Debug)]
pub struct Running {
    pub progress: Arc<Progress>,
    pub rate: u32,
    /// The bar the render starts on, counting from one, and how many it
    /// plays before the tail.
    pub first_bar: i64,
    pub bars: i64,
    /// Frames the song part lasts.
    pub song_frames: u64,
    pub started: Instant,
}

impl Running {
    /// `bar 12 of 48 · 31× real time`, or `ringing out…` once the song is
    /// over and the tail is sounding.
    #[must_use]
    pub fn line(&self) -> String {
        let frames = self.progress.frames.load(Ordering::Relaxed);
        let elapsed = self.started.elapsed().as_secs_f64();
        let speed = if elapsed > 0.05 {
            format!(" \u{00b7} {:.0}\u{00d7} real time", frames as f64 / f64::from(self.rate.max(1)) / elapsed)
        } else {
            String::new()
        };
        if self.progress.ringing.load(Ordering::Relaxed) {
            return format!("ringing out\u{2026}{speed}");
        }
        let last = self.first_bar + self.bars - 1;
        let bar = (self.first_bar + (self.fraction() * self.bars as f64) as i64).min(last);
        format!("bar {bar} of {last}{speed}")
    }

    /// How far through the song part, 0 to 1.
    #[must_use]
    pub fn fraction(&self) -> f64 {
        let frames = self.progress.frames.load(Ordering::Relaxed);
        (frames as f64 / self.song_frames.max(1) as f64).min(1.0)
    }
}

/// What the rows need to know about the song to say themselves.
pub struct ExportView {
    /// The engine's rate: what "the song's" rate is.
    pub song_rate: u32,
    /// The loop brace, in ticks.
    pub brace: (i64, i64),
}

/// The panel itself.
#[derive(Debug, Default)]
pub struct ExportPanel {
    pub open: bool,
    /// Index into [`ExportPanel::rows`].
    pub cursor: usize,
    /// The song's settings — saved in the session.
    pub settings: ExportSettings,
    /// The file the player named in the picker this session, if they did.
    pub named: Option<PathBuf>,
    /// Where an unnamed export goes, and what it is called: set by the
    /// front end each time the panel opens — the export folder, and the
    /// session's name.
    pub folder: PathBuf,
    pub stem: String,
    pub phase: Phase,
}

impl ExportPanel {
    /// The file the export will write — the WAV's name when it writes both.
    #[must_use]
    pub fn target(&self) -> PathBuf {
        let ext = self.settings.format.extension();
        match &self.named {
            Some(named) => named.with_extension(ext),
            None => self.folder.join(format!("{}.{ext}", self.stem)),
        }
    }

    /// Open on the export row, settings as the song left them.
    pub fn open(&mut self) {
        self.open = true;
        self.phase = Phase::Settings;
        self.cursor = self.rows().len() - 1;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.phase = Phase::Settings;
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        matches!(self.phase, Phase::Running(_))
    }

    /// The rows, in order: the bitrate only while there is an MP3 to have one.
    #[must_use]
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = vec![Row::What, Row::Format];
        if self.settings.format.mp3() {
            rows.push(Row::Bitrate);
        }
        rows.extend([Row::Rate, Row::Files, Row::To, Row::Export]);
        rows
    }

    /// The row under the cursor.
    #[must_use]
    pub fn row(&self) -> Row {
        let rows = self.rows();
        rows[self.cursor.min(rows.len() - 1)]
    }

    pub fn move_cursor(&mut self, delta: i32) {
        let last = self.rows().len() as i32 - 1;
        self.cursor = (self.cursor as i32 + delta).clamp(0, last) as usize;
    }

    /// h/l on the row under the cursor. Answers whether anything changed.
    pub fn adjust(&mut self, delta: i32) -> bool {
        let before = self.settings;
        let row = self.row();
        let s = &mut self.settings;
        match row {
            Row::What => s.what = if s.what == What::Song { What::Brace } else { What::Song },
            Row::Format => s.format = step(&Format::ALL, s.format, delta),
            Row::Bitrate => s.mp3_kbps = step(&mp3::BITRATES, s.mp3_kbps, delta),
            Row::Rate => s.rate = step(&[0, RATES[0], RATES[1]], s.rate, delta),
            Row::Files | Row::To | Row::Export => {}
        }
        // The bitrate row comes and goes with the format; the cursor stays
        // on the row it was on.
        if let Some(at) = self.rows().iter().position(|r| *r == row) {
            self.cursor = at;
        }
        before != self.settings
    }

    /// Every row as `(row, label, value)`.
    #[must_use]
    pub fn lines(&self, view: &ExportView) -> Vec<(Row, &'static str, String)> {
        let s = &self.settings;
        self.rows()
            .into_iter()
            .map(|row| {
                let (label, value) = match row {
                    Row::What => ("what", match s.what {
                        What::Song => "song".to_string(),
                        What::Brace => {
                            let (first, last) = brace_bars(view.brace);
                            format!("loop brace \u{00b7} bars {first}\u{2013}{last}")
                        }
                    }),
                    Row::Format => ("format", format_label(s.format).to_string()),
                    Row::Bitrate => ("mp3", format!("{} kbps", s.mp3_kbps)),
                    Row::Rate => ("rate", match s.rate {
                        0 => format!("the song's \u{00b7} {}", khz(view.song_rate)),
                        rate => khz(rate),
                    }),
                    Row::Files => ("files", "one mix".to_string()),
                    Row::To => ("to", self.target().display().to_string()),
                    // The cursor's own marker makes it "▶ export".
                    Row::Export => ("", "export".to_string()),
                };
                (row, label, value)
            })
            .collect()
    }
}

/// The next (or previous) value in `values` after `now`, stopping at the
/// ends — the way every stepped control here behaves.
fn step<T: Copy + PartialEq>(values: &[T], now: T, delta: i32) -> T {
    let at = values.iter().position(|v| *v == now).unwrap_or(0) as i32;
    values[(at + delta.signum()).clamp(0, values.len() as i32 - 1) as usize]
}

#[must_use]
pub fn format_label(format: Format) -> &'static str {
    match format {
        Format::Wav24 => "wav 24-bit",
        Format::Wav16 => "wav 16-bit \u{00b7} dithered",
        Format::WavFloat => "wav 32-bit float",
        Format::Mp3 => "mp3",
        Format::WavAndMp3 => "wav + mp3",
    }
}

/// `44.1 kHz`, `48 kHz`.
fn khz(rate: u32) -> String {
    let text = format!("{:.1}", f64::from(rate) / 1000.0);
    format!("{} kHz", text.strip_suffix(".0").unwrap_or(&text))
}

/// The bars a brace covers, as the ruler numbers them.
#[must_use]
pub fn brace_bars((start, end): (i64, i64)) -> (i64, i64) {
    (start / TICKS_PER_BAR + 1, crate::timeline::bars_covering(end).max(start / TICKS_PER_BAR + 1))
}

/// The line the panel shows when the mix is not the whole song: some
/// tracks muted, or some soloed. The file plays them as they are now, and
/// a player who forgot a solo should find out before the export, not after.
#[must_use]
pub fn mix_warning(tracks: &[TrackState]) -> Option<String> {
    let instruments = || tracks.iter().filter(|t| t.instrument_type.is_some());
    let muted = instruments().filter(|t| t.muted).count();
    let soloed = instruments().filter(|t| t.soloed).count();
    let part = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}"));
    let parts: Vec<String> =
        [part(muted, "muted"), part(soloed, "soloed")].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| format!("{} \u{00b7} the file plays them as they are", parts.join(", ")))
}

/// Sounds the song names that did not load: their pads are silent.
#[must_use]
pub fn missing_sounds(tracks: &[TrackState]) -> usize {
    tracks.iter().filter_map(TrackState::engine_sampler).map(crate::sampler::SamplerState::missing_layers).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It opens on export; the bitrate row is there only with an MP3, and
    /// the cursor keeps its row as the bitrate comes and goes.
    #[test]
    fn the_panel_opens_on_export_and_its_rows_follow_the_format() {
        let mut panel = ExportPanel::default();
        panel.open();
        assert_eq!(panel.row(), Row::Export);
        assert!(!panel.rows().contains(&Row::Bitrate));
        panel.cursor = 1;
        assert_eq!(panel.row(), Row::Format);
        for _ in 0..3 {
            panel.adjust(1);
        }
        assert_eq!(panel.settings.format, Format::Mp3);
        assert!(panel.rows().contains(&Row::Bitrate));
        assert_eq!(panel.row(), Row::Format);
        panel.move_cursor(1);
        assert_eq!(panel.row(), Row::Bitrate);
        panel.adjust(1);
        assert_eq!(panel.settings.mp3_kbps, 256);
        panel.adjust(-1);
        panel.adjust(-1);
        assert_eq!(panel.settings.mp3_kbps, 320, "the bitrate wrapped past its end");
    }

    #[test]
    fn the_rows_say_what_they_are_set_to() {
        let mut panel = ExportPanel::default();
        panel.settings.what = What::Brace;
        let view = ExportView { song_rate: 44_100, brace: (2 * TICKS_PER_BAR, 6 * TICKS_PER_BAR) };
        let lines = panel.lines(&view);
        assert_eq!(lines[0].2, "loop brace \u{00b7} bars 3\u{2013}6");
        assert_eq!(lines[2].2, "the song's \u{00b7} 44.1 kHz");
        assert_eq!(lines.last().unwrap().2, "export");
    }

    #[test]
    fn the_warning_counts_muted_and_soloed_tracks() {
        let mut a = TrackState::new("a", 0, false, phosphor_core::project::TrackKind::Instrument, vec![]);
        a.instrument_type = Some(super::super::InstrumentType::Synth);
        let mut b = a.clone();
        assert_eq!(mix_warning(&[a.clone(), b.clone()]), None);
        a.muted = true;
        b.soloed = true;
        assert_eq!(
            mix_warning(&[a, b]).as_deref(),
            Some("1 muted, 1 soloed \u{00b7} the file plays them as they are")
        );
    }
}
