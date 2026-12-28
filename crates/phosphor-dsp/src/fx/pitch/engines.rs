//! The three modes' engines, built once and run by mode: tape's splices,
//! the harmonizer's, and (in its stage) the spectral engine. Only the mode
//! sounding — and, while a change crosses over, the one leaving — runs.

use super::harmonizer::Harmonizer;
use super::latency::{self, Shape};
use super::params::{Mode, DELAY_MAX_MS};
use super::ring::Ring;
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
            ),
        }
    }

    /// Start `mode`'s engine reading `input` from the next frame, at
    /// `rate`. Call before that frame goes in.
    pub(super) fn start(&mut self, mode: Mode, input: &Ring, rate: f64) {
        match mode {
            Mode::Tape => self.tape.start(input, rate),
            Mode::Harmonizer => self.harmonizer.start(input),
            Mode::Clean => {}
        }
    }

    /// One frame of `mode`'s wet: `frame` the input that has just gone
    /// into `input`, `dry` standing in for the engine still to come.
    #[inline]
    pub(super) fn next(&mut self, mode: Mode, input: &Ring, frame: [f64; 2], dry: [f64; 2], c: Controls) -> [f64; 2] {
        match mode {
            Mode::Tape => self.tape.next(input, c.rate),
            Mode::Harmonizer => self.harmonizer.next(frame, c.rate, c.spread, c.feedback, c.delay),
            Mode::Clean => dry,
        }
    }
}
