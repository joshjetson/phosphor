//! How late Tune is, from its settings alone: the one copy of the
//! arithmetic, read by the engine when it is built and by the mixer's
//! delay compensation, which needs the answer without asking the audio
//! thread.
//!
//! The corrector's head stays within half a period of a fixed delay (see
//! `engine`), so the delay is the head's margin plus half the longest
//! period the range hears: 5.1 ms for a high voice, 13.4 ms for a bass at
//! 48 kHz. It moves only with the range, never with the pitch or a knob —
//! turning the speed never re-plans the mix.

use super::engine::margin;
use super::params::{range_of, Range};

/// The delay of `range` at `sample_rate`, samples.
#[must_use]
pub fn range_latency(range: Range, sample_rate: f64) -> usize {
    margin(sample_rate) + longest_period(range, sample_rate).div_ceil(2)
}

/// The longest period `range` hears, samples.
pub(super) fn longest_period(range: Range, sample_rate: f64) -> usize {
    (sample_rate / range.hertz().0).ceil() as usize
}

/// Session samples of delay at `params`.
#[must_use]
pub fn latency(params: &[f32], sample_rate: f64) -> usize {
    range_latency(range_of(params), sample_rate)
}

/// The most delay Tune takes on by turning its controls: the bass range's.
#[must_use]
pub fn most_latency(sample_rate: f64) -> usize {
    Range::ALL.iter().map(|&r| range_latency(r, sample_rate)).max().unwrap_or(0)
}
