//! The three modes' engines, built once and run by mode: tape's searched
//! splices, the harmonizer's swept line, and clean's spectral stretch. Only
//! the mode sounding — and, while a change crosses over, the one leaving —
//! runs.

use super::harmonizer::Harmonizer;
use super::latency::{self, Shape};
use super::params::{Mode, DELAY_MAX_MS};
use super::ring::Ring;
use super::spectral::Spectral;
use super::splice::Splicer;

/// What every engine is told each frame, already glided.
#[derive(Debug, Clone, Copy)]
pub(super) struct Controls {
    /// The shifted rate: two to the semitones over twelve.
    pub(super) rate: f64,
    /// The detuned pair's ratio either side; one for none.
    pub(super) spread: f64,
    /// The harmonizer's loop gain, 0 to 0.95.
    pub(super) feedback: f64,
    /// The harmonizer's delay, in session samples.
    pub(super) delay: f64,
}

/// Every mode's engine.
pub(super) struct Engines {
    tape: Splicer,
    harmonizer: Harmonizer,
    spectral: Spectral,
}

impl Engines {
    /// Every engine at a session rate. Allocates.
    pub(super) fn new(sample_rate: f64) -> Self {
        let behind = |mode| latency::reader_behind(mode, sample_rate);
        Self {
            tape: Splicer::new(Shape::tape(sample_rate), behind(Mode::Tape)),
            harmonizer: Harmonizer::new(
                latency::inner(latency::HARMONIZER_WINDOW_SECONDS, sample_rate),
                behind(Mode::Harmonizer),
                (sample_rate * f64::from(DELAY_MAX_MS) / 1000.0).ceil() as usize,
                latency::inner(latency::HARMONIZER_FADE_SECONDS, sample_rate),
                (
                    latency::inner(latency::TAPE_SEARCH_SECONDS, sample_rate),
                    latency::search_step(sample_rate),
                    latency::inner(latency::SEARCH_LEAD_SECONDS, sample_rate),
                ),
            ),
            spectral: Spectral::new(sample_rate, latency::core_latency(Mode::Clean, sample_rate), latency::ratio_reach().0),
        }
    }

    /// Silence before now, for every engine that keeps a history of its
    /// own.
    pub(super) fn clear(&mut self) {
        self.spectral.clear();
    }

    /// Whether clean mode keeps the formants where they were.
    pub(super) fn keep_formants(&mut self, keep: bool) {
        self.spectral.keep_formants(keep);
    }

    /// Start `mode`'s engine reading from the next frame, at `rate`. Call
    /// before that frame goes in. Tape and the harmonizer start at once;
    /// clean is primed first ([`Engines::prime_clean`]) and so arrives
    /// ready, or — not yet ready, a change that could not wait — starts
    /// whole, all its work in this one call.
    pub(super) fn start(&mut self, mode: Mode, input: &Ring, rate: f64) {
        match mode {
            Mode::Tape => self.tape.start(input, rate),
            Mode::Harmonizer => self.harmonizer.start(input),
            Mode::Clean if self.spectral.is_ready() => self.spectral.arrive(),
            Mode::Clean => self.spectral.start(rate),
        }
    }

    /// Start every engine afresh from the next frame, right after a clear:
    /// clean with nothing to take in, the others as ever.
    pub(super) fn start_fresh(&mut self, mode: Mode, input: &Ring, rate: f64) {
        match mode {
            Mode::Clean => self.spectral.fresh(rate),
            other => self.start(other, input, rate),
        }
    }

    /// Get clean ready to sound `wait` frames from the next one.
    pub(super) fn prime_clean(&mut self, rate: f64, wait: usize) {
        self.spectral.begin(rate, wait);
    }

    /// The same right after a clear, with only silence behind.
    pub(super) fn prime_clean_fresh(&mut self, rate: f64, wait: usize) {
        self.spectral.begin_fresh(rate, wait);
    }

    /// Take in one input frame, whatever mode sounds, for the engines that
    /// keep their own history — and feed clean while it gets ready.
    #[inline]
    pub(super) fn remember(&mut self, frame: [f64; 2], rate: f64) {
        self.spectral.remember(frame[0] as f32, frame[1] as f32);
        self.spectral.prime(rate);
    }

    /// One frame of `mode`'s wet: `frame` the input that has just gone
    /// into `input`.
    #[inline]
    pub(super) fn next(&mut self, mode: Mode, input: &Ring, frame: [f64; 2], c: Controls) -> [f64; 2] {
        match mode {
            Mode::Tape => self.tape.next(input, c.rate),
            Mode::Harmonizer => self.harmonizer.next(frame, c.rate, c.spread, c.feedback, c.delay),
            Mode::Clean => self.spectral.next(c.rate),
        }
    }
}
