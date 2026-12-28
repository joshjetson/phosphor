//! How late each mode is, worked out from the settings alone — the one
//! copy of the arithmetic, read by the engines when they are built and by
//! the mixer's delay compensation, which needs the answer without asking
//! the audio thread.
//!
//! Every engine reads at twice the session's rate (the "inner" rate), so
//! the reach of each mode is reckoned there and then rounded up to a whole
//! number of session samples. The declared latency is that, plus the delay
//! of the 2× filter pair the signal passes through on the way in and out.
//!
//! The latency of a mode is **constant**: it does not move with the pitch,
//! the glide or the mix, so turning a knob never re-plans the mix. Only a
//! change of mode does.

use crate::clock_kernel::REACH;

use super::params::{mode_of, Mode, CENTS_RANGE, SEMI_RANGE};

/// The tape mode's grain: long, so a splice comes round only 50 times a
/// second, and every one of them is searched.
pub(super) const TAPE_GRAIN_SECONDS: f64 = 0.040;
/// How far either side of its place a tape splice may move to find the
/// point where the waveform already matches: a period of 125 Hz.
pub(super) const TAPE_SEARCH_SECONDS: f64 = 0.008;
/// The harmonizer's grain: short and blind, as the first one's was.
pub(super) const HARMONIZER_GRAIN_SECONDS: f64 = 0.020;
/// The widest the detuned pair spreads either way, in cents.
pub const DETUNE_MAX_CENTS: f64 = 50.0;

/// Session samples of delay the 2× filter pair adds on the way in and out:
/// the halfband's 2.4 samples, as `oversample` measures it, to the nearest
/// sample. Pinned by the measured-latency tests.
pub(super) const PAIR_DELAY: usize = 2;

/// Session samples the spectral engine is fed at a time. Fixed, so its
/// output never depends on the host's block size.
pub(super) const CHUNK: usize = 64;

/// The fastest and slowest a reader ever runs: the furthest shift either
/// way, semitones and cents together.
pub(super) fn ratio_reach(extra_cents: f64) -> (f64, f64) {
    let octaves = (f64::from(SEMI_RANGE) + f64::from(CENTS_RANGE) / 100.0) / 12.0 + extra_cents / 1200.0;
    (octaves.exp2(), (-octaves).exp2())
}

/// A span of seconds in whole inner samples, even, so its half is whole
/// too: the session samples it spans, doubled.
pub(super) fn inner_even(seconds: f64, sample_rate: f64) -> usize {
    2 * (seconds * sample_rate).round().max(1.0) as usize
}

/// A span of seconds in whole inner samples.
pub(super) fn inner(seconds: f64, sample_rate: f64) -> usize {
    (seconds * 2.0 * sample_rate).round() as usize
}

/// The splice engine's reach behind the write head, in inner samples, for a
/// grain of `grain` with a search of `search` either side and readers no
/// faster than `fastest` and no slower than `slowest`.
///
/// A grain starts at inner time `t` reading from `s = t − L + H·(1 − r) + o`
/// — centred, so at a ratio of one it reads exactly `L` behind — and moves
/// `r` a sample for `G = 2H` samples. Two things must already be written
/// when it starts:
///
/// * **What it will play**, `L ≥ H·max(r − 1, 1 − r) + |o| + REACH`.
/// * **What the search compares**, when there is one: the old grain's
///   continuation over the whole crossfade reaches `H·r` past the place the
///   new grain starts, so `L ≥ H·r + S + REACH`.
pub(super) fn splice_reach(grain: usize, search: usize, fastest: f64, slowest: f64) -> usize {
    let half = (grain / 2) as f64;
    let play = half * (fastest - 1.0).max(1.0 - slowest);
    let compare = if search > 0 { half * fastest } else { 0.0 };
    play.max(compare).ceil() as usize + search + REACH + 1
}

/// The spectral engine's reach in session samples, for a stretcher whose
/// own latency is `input` samples of input plus `output` samples of output:
/// the input latency, the output latency at the slowest ratio (its output
/// is that much shorter, so it covers that much more input), the reader's
/// kernel at the slowest ratio, and the chunk the stretcher is fed in.
pub(super) fn spectral_reach(input: usize, output: usize, slowest: f64) -> usize {
    let kernel = REACH.div_ceil(2) + 1;
    input + ((output + kernel) as f64 / slowest).ceil() as usize + CHUNK
}

/// The stretcher's window and interval for a session rate, in samples, and
/// whether it splits its work across the interval. Chosen in the clean
/// mode's stage by measurement; see `spectral`.
pub(super) fn spectral_window(sample_rate: f64) -> (usize, usize, bool) {
    ((sample_rate * 0.12) as usize, (sample_rate * 0.03) as usize, true)
}

/// The stretcher's own latency for that window: half the window in, half
/// the window out, and an interval more out when the work is split. Pinned
/// against the stretcher's own report by a test.
pub(super) fn stretcher_latency(window: usize, interval: usize, split: bool) -> (usize, usize) {
    (window / 2, window / 2 + if split { interval } else { 0 })
}

/// Inner samples between the write head and the place a mode reads at a
/// ratio of one: the whole session-sample latency, less the filter pair,
/// doubled.
#[must_use]
pub(super) fn inner_latency(mode: Mode, sample_rate: f64) -> usize {
    2 * core_latency(mode, sample_rate)
}

/// A mode's latency in session samples before the filter pair.
fn core_latency(mode: Mode, sample_rate: f64) -> usize {
    let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
    match mode {
        Mode::Tape => {
            let (fastest, slowest) = ratio_reach(0.0);
            splice_reach(inner_even(TAPE_GRAIN_SECONDS, fs), inner(TAPE_SEARCH_SECONDS, fs), fastest, slowest).div_ceil(2)
        }
        Mode::Harmonizer => {
            let (fastest, slowest) = ratio_reach(DETUNE_MAX_CENTS);
            splice_reach(inner_even(HARMONIZER_GRAIN_SECONDS, fs), 0, fastest, slowest).div_ceil(2)
        }
        Mode::Clean => {
            let (window, interval, split) = spectral_window(fs);
            let (input, output) = stretcher_latency(window, interval, split);
            spectral_reach(input, output, ratio_reach(0.0).1)
        }
    }
}

/// Session samples of delay a pitch shifter at `params` adds at
/// `sample_rate`: what it reports to the mixer, and what the mixer holds
/// every other path back by.
#[must_use]
pub fn latency(params: &[f32], sample_rate: f64) -> usize {
    mode_latency(mode_of(params), sample_rate)
}

/// The same for a mode.
#[must_use]
pub fn mode_latency(mode: Mode, sample_rate: f64) -> usize {
    core_latency(mode, sample_rate) + PAIR_DELAY
}
