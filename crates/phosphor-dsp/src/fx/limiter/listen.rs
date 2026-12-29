//! Listening: what the speakers play while the player judges the limiter
//! — never what is saved, rendered or exported.
//!
//! * **matched**: the output turned to the loudness the input had before
//!   the gain, measured as BS.1770 hears it (K-weighted, over the last three
//!   seconds, in and out). Louder always sounds better for a moment, so a
//!   limiter heard louder than its input cannot be judged; heard at the same
//!   loudness, what is left is what it did to the sound. Unlike a plain
//!   "minus the gain", it also gives back what the limiter itself took away.
//! * **delta**: only what the clipper and the limiter take away, the input
//!   (after the gain) held back by the latency minus the output, heard at
//!   the input's own level. Distortion and pumping are easy to hear on their
//!   own and hard to hear in the mix.
//!
//! The switch is not a control: it comes from the panel through the meter's
//! monitor (see the effect's adapter), a render's limiter is always built
//! with it off, and the panel switches it off when it closes. While the
//! panel is open the loudness is measured, so matching starts at once.

use crate::glide::Smoother;
use crate::meter::kweight::{lufs_of, Quarters};

use crate::frame_delay::FrameDelay;

/// The monitor's settings, as the panel writes them: a mode in the low two
/// bits, and whether the panel is watching.
pub const LISTEN_OFF: u8 = 0;
pub const LISTEN_MATCHED: u8 = 1;
pub const LISTEN_DELTA: u8 = 2;
pub const LISTEN_WATCHED: u8 = 4;

/// The most matching turns the output up or down, in dB: down a long way (a
/// limiter driven hard is much louder than what went in), up a little (a
/// limiter that takes more than it adds).
const MATCH_DOWN_DB: f64 = -24.0;
const MATCH_UP_DB: f64 = 6.0;
/// How quickly the matching gain follows, as a one-pole time.
const MATCH_SECONDS: f64 = 0.3;

/// What the speakers are given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listen {
    /// The limiter's output, as rendered.
    Off,
    /// The output at the input's loudness.
    Matched,
    /// What it takes away.
    Delta,
}

impl Listen {
    /// The mode a monitor setting asks for; anything unknown is off.
    #[must_use]
    pub fn from_monitor(bits: u8) -> Self {
        match bits & 3 {
            LISTEN_MATCHED => Self::Matched,
            LISTEN_DELTA => Self::Delta,
            _ => Self::Off,
        }
    }
}

pub(super) struct Listener {
    /// The input after the gain, held back by the whole latency: the
    /// reference the delta subtracts the output from.
    reference: FrameDelay,
    /// The drive each frame took, held back as long, to bring the delta
    /// back to the input's level.
    drives: FrameDelay,
    mode: Listen,
    /// Whether to measure: the panel is watching, or matching is on.
    measuring: bool,
    /// The loudness going in (before the gain) and coming out.
    loud_in: Quarters,
    loud_out: Quarters,
    /// The matching gain, linear, gliding to where the measurements say.
    matching: Smoother,
    matching_a: f64,
}

impl Listener {
    pub(super) fn new(latency: usize, sample_rate: f64) -> Self {
        let rate = sample_rate.round() as u32;
        Self {
            reference: FrameDelay::new(latency),
            drives: FrameDelay::new(latency),
            mode: Listen::Off,
            measuring: false,
            loud_in: Quarters::new(rate),
            loud_out: Quarters::new(rate),
            matching: Smoother { value: 1.0, target: 1.0 },
            matching_a: 1.0 - (-1.0 / (MATCH_SECONDS * sample_rate)).exp(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.reference.clear();
        self.drives.clear();
        self.loud_in.clear();
        self.loud_out.clear();
        self.matching.snap(1.0);
    }

    /// The panel's monitor, once a block: the mode, and whether to measure.
    pub(super) fn set(&mut self, monitor: u8) {
        self.mode = Listen::from_monitor(monitor);
        let measuring = monitor & LISTEN_WATCHED != 0 || self.mode == Listen::Matched;
        if measuring && !self.measuring {
            // A fresh look: what was measured before the panel last closed is
            // another moment of the song.
            self.loud_in.clear();
            self.loud_out.clear();
            self.matching.snap(1.0);
        }
        self.measuring = measuring;
    }

    /// One frame: `input` before the gain, `driven` after it with the
    /// `drive` it took, `out` the limiter's output for the frame `latency`
    /// earlier. Answers what to play.
    #[inline]
    pub(super) fn next(&mut self, input: [f32; 2], (driven, drive): ([f32; 2], f32), out: [f32; 2]) -> [f32; 2] {
        let reference = self.reference.next(driven);
        let [drive_then, _] = self.drives.next([drive, 0.0]);
        if self.measuring {
            let closed = self.loud_in.feed(input[0], input[1]) | self.loud_out.feed(out[0], out[1]);
            if closed {
                self.matching.target = match_gain(self.loud_in.so_far(), self.loud_out.so_far());
            }
        }
        match self.mode {
            Listen::Off => out,
            Listen::Matched => {
                let g = self.matching.advance(self.matching_a) as f32;
                [out[0] * g, out[1] * g]
            }
            // At the input's level, not the drive's: what is taken away,
            // heard as loud as it was before the gain pushed it, so
            // switching to it is not a blast of twenty-odd dB.
            Listen::Delta => {
                let level = if drive_then > 0.0 { drive_then.recip() } else { 1.0 };
                [(reference[0] - out[0]) * level, (reference[1] - out[1]) * level]
            }
        }
    }
}

/// The gain that brings the output's loudness to the input's, held within
/// [`MATCH_DOWN_DB`] .. [`MATCH_UP_DB`]; none while either is silence.
fn match_gain(input: Option<f64>, output: Option<f64>) -> f64 {
    let floor = 1e-12;
    match (input.filter(|&e| e > floor), output.filter(|&e| e > floor)) {
        (Some(i), Some(o)) => 10f64.powf((lufs_of(i) - lufs_of(o)).clamp(MATCH_DOWN_DB, MATCH_UP_DB) / 20.0),
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The match brings the output to the input's loudness, within its
    /// limits, and leaves silence alone.
    #[test]
    fn the_match_is_the_loudness_difference() {
        let quarter = |db: f64| 10f64.powf((db + 0.691) / 10.0);
        let g = match_gain(Some(quarter(-20.0)), Some(quarter(-14.0)));
        assert!((20.0 * g.log10() + 6.0).abs() < 1e-9);
        let held = match_gain(Some(quarter(-40.0)), Some(quarter(-6.0)));
        assert!((20.0 * held.log10() - MATCH_DOWN_DB).abs() < 1e-9);
        assert_eq!(match_gain(None, Some(quarter(-6.0))), 1.0);
    }
}
