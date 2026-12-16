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

use crate::export::{khz, mp3, with_audio_extension, ExportSettings, Format, Job, Report, What, RATES};
use crate::render::Progress;
use crate::timeline::{bars_covering, TICKS_PER_BAR};

use super::TrackState;

/// One row of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    What,
    Format,
    /// The MP3's bitrate; only there while the format writes an MP3.
    Bitrate,
    Rate,
    To,
    Export,
}

/// The rows, without and with the bitrate.
const ROWS: [Row; 5] = [Row::What, Row::Format, Row::Rate, Row::To, Row::Export];
const ROWS_MP3: [Row; 6] = [Row::What, Row::Format, Row::Bitrate, Row::Rate, Row::To, Row::Export];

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

/// A render on its way, as the panel — or the headless export's terminal —
/// watches it.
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
    /// Esc has been pressed and the render is stopping.
    pub cancelling: bool,
}

impl Running {
    /// The watch over `job`, reading `progress`.
    #[must_use]
    pub fn for_job(job: &Job, progress: Arc<Progress>) -> Self {
        let first_bar = job.span.start / TICKS_PER_BAR + 1;
        Self {
            progress,
            rate: job.rate,
            first_bar,
            bars: (bars_covering(job.span.end) - (first_bar - 1)).max(1),
            song_frames: crate::render::span_frames(job.span, job.rate, job.song.tempo_bpm),
            started: Instant::now(),
            cancelling: false,
        }
    }

    /// `bar 12 of 48 · 31× real time`, `ringing out…` once the song is over
    /// and the tail is sounding, or `cancelling…`.
    #[must_use]
    pub fn line(&self) -> String {
        if self.cancelling {
            return "cancelling\u{2026}".to_string();
        }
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
    /// The loop editor's own label for the brace (`3-6`), `None` when the
    /// brace has no length.
    pub brace: Option<String>,
}

/// The panel itself.
#[derive(Debug, Default)]
pub struct ExportPanel {
    pub open: bool,
    /// Index into [`ExportPanel::rows`].
    pub cursor: usize,
    /// The song's settings — saved in the session.
    pub settings: ExportSettings,
    /// The engine's rate: what "the song's" rate is. Set when the panel
    /// opens.
    pub song_rate: u32,
    /// Where the export goes and what it is called unless the song chose a
    /// name: set by the front end each time the panel opens — the export
    /// folder, and the session's name.
    pub folder: PathBuf,
    pub default_stem: String,
    /// The mute/solo line, worked out when the panel opens: nothing can
    /// change a track while it is up, because it takes every key.
    pub warning: Option<String>,
    pub phase: Phase,
}

impl ExportPanel {
    /// The file the export will write — the WAV's name when it writes both.
    #[must_use]
    pub fn target(&self) -> PathBuf {
        let stem = self.settings.name.as_deref().unwrap_or(&self.default_stem);
        with_audio_extension(&self.folder.join(stem), self.settings.format.extension())
    }

    /// Open on the export row, settings as the song left them, with the
    /// song's rate and the mix's warning as they are now.
    pub fn open(&mut self, song_rate: u32, warning: Option<String>) {
        self.open = true;
        self.phase = Phase::Settings;
        self.song_rate = song_rate;
        self.warning = warning;
        self.cursor = self.rows().len() - 1;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.phase = Phase::Settings;
    }

    /// The rows, in order: the bitrate only while there is an MP3 to have one.
    #[must_use]
    pub fn rows(&self) -> &'static [Row] {
        if self.settings.format.mp3() { &ROWS_MP3 } else { &ROWS }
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

    /// The rates the rate row offers: the song's own first, then whichever
    /// of 44.1 and 48 it is not.
    fn rates(&self) -> Vec<u32> {
        std::iter::once(0).chain(RATES.into_iter().filter(|&r| r != self.song_rate)).collect()
    }

    /// h/l on the row under the cursor, stopping at the ends.
    pub fn adjust(&mut self, delta: i32) {
        self.change(delta, false);
    }

    /// Enter on a setting: the next choice, round to the first after the
    /// last — the way Enter steps a switch everywhere else.
    pub fn cycle(&mut self) {
        self.change(1, true);
    }

    fn change(&mut self, delta: i32, wrap: bool) {
        let row = self.row();
        let rates = self.rates();
        let s = &mut self.settings;
        match row {
            Row::What => s.what = step(&[What::Song, What::Brace], s.what, delta, wrap),
            Row::Format => s.format = step(&Format::ALL, s.format, delta, wrap),
            Row::Bitrate => s.mp3_kbps = step(&mp3::BITRATES, s.mp3_kbps, delta, wrap),
            Row::Rate => s.rate = step(&rates, s.rate, delta, wrap),
            Row::To | Row::Export => {}
        }
        // The bitrate row comes and goes with the format; the cursor stays
        // on the row it was on.
        if let Some(at) = self.rows().iter().position(|r| *r == row) {
            self.cursor = at;
        }
    }

    /// Every row as `(row, label, value)`.
    #[must_use]
    pub fn lines(&self, view: &ExportView) -> Vec<(Row, &'static str, String)> {
        let s = &self.settings;
        self.rows()
            .iter()
            .map(|&row| {
                let (label, value) = match row {
                    Row::What => ("what", match s.what {
                        What::Song => "song".to_string(),
                        What::Brace => match &view.brace {
                            Some(range) => format!("loop brace \u{00b7} {range}"),
                            None => "loop brace \u{00b7} not set (spc+l)".to_string(),
                        },
                    }),
                    Row::Format => ("format", format_label(s.format).to_string()),
                    Row::Bitrate => ("mp3", format!("{} kbps", s.mp3_kbps)),
                    Row::Rate => ("rate", match s.rate {
                        0 => format!("the song's \u{00b7} {}", khz(self.song_rate)),
                        rate => khz(rate),
                    }),
                    Row::To => ("to", self.to_text()),
                    // The cursor's own marker makes it "▶ export".
                    Row::Export => ("", "export".to_string()),
                };
                (row, label, value)
            })
            .collect()
    }

    /// Where the files go, as the `to` row reads it: the pair is the WAV's
    /// path and `+ .mp3`.
    fn to_text(&self) -> String {
        let path = self.target().display().to_string();
        if self.settings.format == Format::WavAndMp3 { format!("{path} + .mp3") } else { path }
    }
}

/// The next (or previous) value in `values` after `now`: stopping at the
/// ends, or going round when `wrap`.
fn step<T: Copy + PartialEq>(values: &[T], now: T, delta: i32, wrap: bool) -> T {
    let len = values.len() as i32;
    let at = values.iter().position(|v| *v == now).unwrap_or(0) as i32 + delta.signum();
    let at = if wrap { at.rem_euclid(len) } else { at.clamp(0, len - 1) };
    values[at as usize]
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

/// The line the panel shows when the mix is not the whole song: some
/// strips muted, or some soloed — the buses and the master count. The file
/// plays them as they are now, and a player who forgot a solo should find
/// out before the export, not after.
#[must_use]
pub fn mix_warning(tracks: &[TrackState]) -> Option<String> {
    let muted = tracks.iter().filter(|t| t.muted).count();
    let soloed = tracks.iter().filter(|t| t.soloed).count();
    let mut parts = Vec::new();
    if muted > 0 {
        parts.push(format!("{muted} {} muted", if muted == 1 { "track" } else { "tracks" }));
    }
    if soloed > 0 {
        let noun = if parts.is_empty() { if soloed == 1 { " track" } else { " tracks" } } else { "" };
        parts.push(format!("{soloed}{noun} soloed"));
    }
    (!parts.is_empty()).then(|| format!("{} \u{00b7} the file sounds as you hear it now", parts.join(", ")))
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
    /// the cursor keeps its row as the bitrate comes and goes. h/l stop at
    /// the ends; Enter goes round.
    #[test]
    fn the_panel_opens_on_export_and_its_rows_follow_the_format() {
        let mut panel = ExportPanel::default();
        panel.open(48_000, None);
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
        assert_eq!(panel.settings.mp3_kbps, 320, "h ran past the end");
        panel.cycle();
        panel.cycle();
        panel.cycle();
        panel.cycle();
        assert_eq!(panel.settings.mp3_kbps, 320, "enter did not go round");
    }

    /// A song already at 48 kHz is not offered 48 kHz twice.
    #[test]
    fn the_rate_row_offers_each_rate_once() {
        let mut panel = ExportPanel::default();
        panel.open(48_000, None);
        panel.cursor = 2;
        assert_eq!(panel.row(), Row::Rate);
        panel.adjust(1);
        assert_eq!(panel.settings.rate, 44_100);
        panel.adjust(1);
        assert_eq!(panel.settings.rate, 44_100, "48 kHz was offered beside the song's own 48");
    }

    #[test]
    fn the_rows_say_what_they_are_set_to() {
        let mut panel = ExportPanel { folder: PathBuf::from("/m"), default_stem: "jam".into(), ..ExportPanel::default() };
        panel.open(44_100, None);
        panel.settings.what = What::Brace;
        panel.settings.format = Format::WavAndMp3;
        let lines = panel.lines(&ExportView { brace: Some("3-6".into()) });
        assert_eq!(lines[0].2, "loop brace \u{00b7} 3-6");
        assert_eq!(lines[3].2, "the song's \u{00b7} 44.1 kHz");
        assert_eq!(lines[4].2, "/m/jam.wav + .mp3");
        assert_eq!(lines.last().unwrap().2, "export");
        let unset = panel.lines(&ExportView { brace: None });
        assert_eq!(unset[0].2, "loop brace \u{00b7} not set (spc+l)");
        panel.settings.name = Some("mix v1.2".into());
        assert_eq!(panel.target(), PathBuf::from("/m/mix v1.2.wav"));
    }

    #[test]
    fn the_warning_counts_every_strip() {
        let mut a = TrackState::new("a", 0, false, phosphor_core::project::TrackKind::Instrument, vec![]);
        a.instrument_type = Some(super::super::InstrumentType::Synth);
        let mut b = a.clone();
        assert_eq!(mix_warning(&[a.clone(), b.clone()]), None);
        a.muted = true;
        b.soloed = true;
        assert_eq!(
            mix_warning(&[a.clone(), b]).as_deref(),
            Some("1 track muted, 1 soloed \u{00b7} the file sounds as you hear it now")
        );
        let mut master = crate::state::initial_tracks().pop().unwrap();
        master.muted = true;
        assert_eq!(
            mix_warning(&[a, master]).as_deref(),
            Some("2 tracks muted \u{00b7} the file sounds as you hear it now")
        );
    }
}
