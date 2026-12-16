//! A render on its way, as whoever is waiting for it reads it: the panel's
//! progress line, and the headless export's terminal.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use phosphor_core::tempo_map::TempoMap;

use super::Job;
use crate::render::Progress;

/// A render on its way, and how far it has got.
#[derive(Debug)]
pub struct Running {
    pub progress: Arc<Progress>,
    pub rate: u32,
    /// The song's map, to say which bar the frames written so far reach.
    tempo: Arc<TempoMap>,
    /// The tick the render starts on.
    start: i64,
    /// The bars it plays before the tail, counting from one: the first and
    /// the last.
    first_bar: i64,
    last_bar: i64,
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
        Self::new(&job.song.tempo, job.span, job.rate, progress)
    }

    /// The watch over a render of `span` of a song of `tempo` at `rate` —
    /// an export's, or a freeze's.
    #[must_use]
    pub fn new(tempo: &Arc<TempoMap>, span: crate::render::Span, rate: u32, progress: Arc<Progress>) -> Self {
        let tempo = Arc::clone(tempo);
        let first_bar = tempo.bar_at(span.start) + 1;
        let last_bar = tempo.bar_at(span.end.max(span.start + 1) - 1) + 1;
        Self {
            progress,
            rate,
            song_frames: crate::render::span_frames(span, rate, &tempo),
            tempo,
            start: span.start,
            first_bar,
            last_bar,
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
        if self.progress.stretching.load(Ordering::Relaxed) {
            return "stretching loops to the tempo\u{2026}".to_string();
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
        // Where the frames written so far have carried the playhead, through
        // every tempo change — the bar a listener would be hearing.
        let seconds = frames.min(self.song_frames) as f64 / f64::from(self.rate.max(1));
        let reached = self.tempo.tick_at_seconds(self.tempo.seconds_at(self.start) + seconds);
        let bar = (self.tempo.bar_at(reached) + 1).clamp(self.first_bar, self.last_bar);
        format!("bar {bar} of {}{speed}", self.last_bar)
    }

    /// How far through the song part, 0 to 1.
    #[must_use]
    pub fn fraction(&self) -> f64 {
        let frames = self.progress.frames.load(Ordering::Relaxed);
        (frames as f64 / self.song_frames.max(1) as f64).min(1.0)
    }
}

