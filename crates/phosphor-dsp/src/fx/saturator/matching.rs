//! The automatic gain's second half: the music's own loudness, matched.
//!
//! The first half is exact and instant — the curve's level on a sine at
//! −12 dBFS, at the drive set (`curve_gain`) — so a turn of the drive never
//! jumps the level. But a curve driven hard squares everything off to its
//! rail, and how loud a squared-off signal is depends on what went in: a
//! chord of saws, whose peaks stand well above its body, came out 4.6 dB
//! louder than it went in at 18 dB of drive, matched on a sine alone. So
//! the wet, already matched on the sine, is held to the input's loudness
//! by the slow ratio of their two mean squares — a third of a second each,
//! both channels together so the image stays put — within ±12 dB, and
//! held still whenever the input is silent, so a gap between notes never
//! winds it up.

/// How long each mean square remembers, in seconds.
const MEMORY_SECONDS: f64 = 0.3;
/// The most the correction moves either way, as a gain: ±12 dB.
const MOST: f64 = 3.981_071_705_534_973;
/// A mean square under this (−80 dBFS) is silence, and moves nothing.
const QUIET: f64 = 1.0e-8;

/// The two mean squares and the correction they make.
#[derive(Debug, Clone, Copy)]
pub(super) struct Matching {
    input: f64,
    output: f64,
    a: f64,
    gain: f64,
}

impl Matching {
    pub(super) fn new() -> Self {
        Self { input: 0.0, output: 0.0, a: 1.0, gain: 1.0 }
    }

    pub(super) fn set_rate(&mut self, sample_rate: f64) {
        self.a = 1.0 - (-1.0 / (MEMORY_SECONDS * sample_rate)).exp();
    }

    /// Back to no correction.
    pub(super) fn clear(&mut self) {
        self.input = 0.0;
        self.output = 0.0;
        self.gain = 1.0;
    }

    /// One frame: the dry's and the wet's power (both channels summed),
    /// and the correction for the wet now.
    #[inline]
    pub(super) fn tick(&mut self, dry_power: f64, wet_power: f64) -> f64 {
        self.input += self.a * (dry_power - self.input);
        self.output += self.a * (wet_power - self.output);
        if self.input > QUIET && self.output > QUIET {
            self.gain = (self.input / self.output).sqrt().clamp(1.0 / MOST, MOST);
        }
        self.gain
    }
}
