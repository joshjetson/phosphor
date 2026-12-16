//! A render on its way, as whoever is waiting for it reads it: the panel's
//! progress line, and the headless export's terminal.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use super::Job;
use crate::render::Progress;
use crate::timeline::{bars_covering, TICKS_PER_BAR};

/// A render on its way, and how far it has got.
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

