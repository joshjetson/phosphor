//! A consonant, not a note: s, sh, f, a breath. Shifting one does
//! nothing musical and can only smear it, so a hop that hisses lets the
//! correction go at once and the sound passes as it came.
//!
//! Two plain signs agree on a hiss: the waveform crosses zero often — more
//! than 2.5 thousand times a second each way, where a voiced vowel, its
//! energy in its pitch and its first formants, crosses a few hundred — and
//! the detector finds no clear period in it. Either alone is not enough: a
//! bright /i/ crosses often and is clearly periodic; a low hum is not
//! periodic enough for the detector on a bad hop and crosses seldom.

use crate::pitch::Reading;

/// Crossings a second, each way, over which a hop is noise-like.
const CROSSINGS_HZ: f64 = 2_500.0;
/// A reading at least this clear is a note, however often it crosses.
const CLEAR: f64 = 0.9;

#[derive(Debug, Clone, Default)]
pub(super) struct Hiss {
    /// Upward crossings counted over the hop so far.
    crossings: u32,
    /// Whether the last sample was above zero.
    above: bool,
}

impl Hiss {
    #[inline]
    pub fn sample(&mut self, x: f64) {
        let above = x > 0.0;
        self.crossings += u32::from(above && !self.above);
        self.above = above;
    }

    /// The hop just ended, `frames` long at `fs`, with its reading: whether
    /// it hissed. Starts the next hop's count.
    pub fn hop(&mut self, frames: usize, fs: f64, reading: Reading) -> bool {
        let rate = f64::from(std::mem::take(&mut self.crossings)) * fs / frames as f64;
        rate > CROSSINGS_HZ && !(reading.hz.is_some() && reading.clarity >= CLEAR)
    }

    /// Whether silence in would leave it as it is.
    pub fn is_still(&self) -> bool {
        self.crossings == 0 && !self.above
    }
}
