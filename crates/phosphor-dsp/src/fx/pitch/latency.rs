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

use super::harmonizer::LINE_MIN;
use super::params::{mode_of, Mode, CENTS_RANGE, SEMI_RANGE};

/// Tape's grains: 40 ms, a new one every 10 ms, so four heads sound at
/// once under raised cosines that sum to a constant. Four rather than two
/// because shifting down reads the input slower than it arrives: with two
/// heads an octave down, every instant is read by one grain only, at
/// whatever weight that grain has there — measured, a click came out
/// anywhere from 41 dB down to full level. With four, every instant is read
/// at least twice even at the lowest shift.
pub(super) const TAPE_HOP_SECONDS: f64 = 0.010;
pub(super) const TAPE_HEADS: usize = 4;
/// How far either side of its place a tape splice may move to find the
/// point where the waveform already matches: a period of 29.4 Hz across,
/// so an 808's sub and a five-string bass's low B (31 Hz) find a join a
/// whole period on. A span shorter than a note's period has no matching
/// place in it at most joins, and the note comes out beside its pitch:
/// measured with 8 ms either side (62.5 Hz), a 41.2 Hz low E a fourth up
/// put nothing on the wanted pitch at all. The reach is latency, 17 ms
/// either side costing tape 9 ms more than 8 did. The harmonizer's joins
/// search the same span, all of it on the later side of their place (see
/// `harmonizer`), which costs it memory rather than latency.
pub(super) const TAPE_SEARCH_SECONDS: f64 = 0.017;
/// How long before a join is due its search is set going, to be done a
/// share a sample by then: three 48 kHz blocks of 128, so even there a
/// search is spread over three or four, and inside the time between one
/// join and the next — tape's 10 ms hop, and the 13 ms between a
/// harmonizer reader's wraps at its fastest.
pub(super) const SEARCH_LEAD_SECONDS: f64 = 0.008;

/// Inner samples between the samples a search reads: the rate over 48 kHz,
/// so a search reads the 96 kHz a 48 kHz session's inner rate is, and costs
/// the same at any rate (see `search`).
pub(super) fn search_step(sample_rate: f64) -> usize {
    (sample_rate / 48_000.0).round().max(1.0) as usize
}

/// The span the harmonizer's heads sweep: 30 ms, so a head reads a long
/// stretch between its jumps back and the delay it adds is half that.
pub(super) const HARMONIZER_WINDOW_SECONDS: f64 = 0.030;
/// How long the harmonizer's fades — a reader going home, the detuned pair
/// coming in or going out — take.
pub(super) const HARMONIZER_FADE_SECONDS: f64 = 0.020;

/// Session samples of delay the 2× filter pair adds on the way in and out:
/// the halfband's 2.4 samples, as `oversample` measures it, to the nearest
/// sample. Pinned by the measured-latency tests.
pub(super) const PAIR_DELAY: usize = 2;

/// Session samples the spectral engine is fed at a time. Fixed, so its
/// output never depends on the host's block size.
pub(super) const CHUNK: usize = 64;

/// The fastest and slowest a reader ever runs: the furthest shift either
/// way, semitones and cents together.
pub(super) fn ratio_reach() -> (f64, f64) {
    let octaves = (f64::from(SEMI_RANGE) + f64::from(CENTS_RANGE) / 100.0) / 12.0;
    (octaves.exp2(), (-octaves).exp2())
}

/// A span of seconds in whole inner samples.
pub(super) fn inner(seconds: f64, sample_rate: f64) -> usize {
    (seconds * 2.0 * sample_rate).round() as usize
}

/// The shape of a splice engine's grains, in inner samples: a new grain
/// every `hop`, `heads` of them sounding at once, each `heads × hop` long.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shape {
    pub(super) hop: usize,
    pub(super) heads: usize,
    /// How far either side of its nominal place a join may move.
    pub(super) reach: usize,
    /// The fastest and slowest any reader runs.
    pub(super) fastest: f64,
    pub(super) slowest: f64,
    /// Inner samples between the samples a join's search reads, and how
    /// far ahead of the join it is set going.
    pub(super) step: usize,
    pub(super) lead: usize,
}

impl Shape {
    /// Tape's grains at a session rate.
    pub(super) fn tape(sample_rate: f64) -> Self {
        let (fastest, slowest) = ratio_reach();
        Self {
            hop: inner(TAPE_HOP_SECONDS, sample_rate),
            heads: TAPE_HEADS,
            reach: inner(TAPE_SEARCH_SECONDS, sample_rate),
            fastest,
            slowest,
            step: search_step(sample_rate),
            lead: inner(SEARCH_LEAD_SECONDS, sample_rate),
        }
    }

    /// Inner samples a grain lasts.
    pub(super) fn grain(&self) -> usize {
        self.heads * self.hop
    }

    /// Inner samples from a grain's start to its middle — the place it
    /// reads exactly `L` behind, and the length of its rise.
    pub(super) fn centre(&self) -> f64 {
        self.grain() as f64 / 2.0
    }

    /// Inner samples behind the write head the grains must read at a ratio
    /// of one, so that everything they need is written when they need it.
    ///
    /// A grain starts at inner time `t` reading from `s = t − L + c·(1 − r)
    /// + o`, centred (`c` is [`Shape::centre`]) so at a ratio of one it reads
    /// exactly `L` behind, and moves `r` a sample for `2c` samples:
    ///
    /// * **What it plays** must be written as it plays it:
    ///   `L ≥ c·max(r − 1, 1 − r) + |o| + REACH`.
    /// * **What a join compares**, when it searches: the input under the
    ///   new grain's rise, `c·r` long, from the newest grain's continuation
    ///   and from every candidate. The continuation's stretch ends
    ///   `c − hop + r·hop` past `t − L`; a candidate's ends `c` past it.
    ///   `L` must be at least each, plus `S + REACH`.
    pub(super) fn behind(&self) -> usize {
        let c = self.centre();
        let play = c * (self.fastest - 1.0).max(1.0 - self.slowest);
        let compare = if self.reach > 0 { (c + (self.fastest - 1.0) * self.hop as f64).max(c) } else { 0.0 };
        play.max(compare).ceil() as usize + self.reach + REACH + 1
    }

    /// The longest stretch of input a join at `rate` can compare, reading
    /// `behind` inner samples late: as far past the new grain's rise as
    /// what is written allows, so a low note is compared over several
    /// periods rather than one. Never less than the rise's own stretch.
    pub(super) fn window(&self, behind: usize, rate: f64) -> usize {
        let room = behind as f64 - (self.reach + REACH + 1) as f64;
        let (c, hop) = (self.centre(), self.hop as f64);
        let after_continuation = room - (c - hop) - rate * hop + c * rate;
        let after_candidate = room - c * (1.0 - rate);
        after_continuation.min(after_candidate).max(c * rate).floor() as usize
    }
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
/// whether it splits its work across the interval: 120 ms every 30 ms,
/// split. Chosen by measurement, 48 kHz, through the whole clean path:
///
/// | window | chord, worst | bass + chord, worst | worst 128-frame block |
/// |---|---|---|---|
/// | 120 ms, split | −46.0 dB | −36.7 dB (ideal −37.0) | 4.7% |
/// | 120 ms | −45.9 dB | −36.7 dB | 14.2% |
/// | 80 ms | −13.5 dB | −14.9 dB | 4.5–9.1% |
/// | 60 ms | +0.9 dB | −2.1 dB | 4.2–7.5% |
///
/// A shorter window cannot tell the notes of a chord apart, and the pitch
/// no longer needs a long one (the resampler gives the bass its pitch), so
/// only the chords decide — and they need 120 ms. Splitting the work costs
/// an interval of delay (252 ms in all against 189) and cuts the worst
/// block to a third, which is the difference between a small device keeping
/// up and not.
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

/// Inner samples behind the write head a mode's readers read at a ratio of
/// one: all of its latency, but for the harmonizer's delay line's shortest
/// read, which comes after its heads.
#[must_use]
pub(super) fn reader_behind(mode: Mode, sample_rate: f64) -> usize {
    inner_latency(mode, sample_rate) - if mode == Mode::Harmonizer { 2 * LINE_MIN } else { 0 }
}

/// A mode's latency in session samples before the filter pair.
pub(super) fn core_latency(mode: Mode, sample_rate: f64) -> usize {
    let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
    match mode {
        Mode::Tape => Shape::tape(fs).behind().div_ceil(2),
        // At home a head reads half the window behind its shortest delay,
        // which is the kernel's reach.
        Mode::Harmonizer => (inner(HARMONIZER_WINDOW_SECONDS, fs) / 2 + REACH + 1).div_ceil(2) + LINE_MIN,
        Mode::Clean => {
            let (window, interval, split) = spectral_window(fs);
            let (input, output) = stretcher_latency(window, interval, split);
            spectral_reach(input, output, ratio_reach().1)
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

/// How many chunks the spectral engine is fed for every chunk of time
/// while it gets ready to sound: four times the work for a tenth of a
/// second, rather than all of it in one block.
pub(super) const PRIME_SPEED: i64 = 4;

/// Session samples of input the stretcher takes in before clean can sound:
/// a whole window and interval of warm-up before the first frame read, and
/// everything from there to now.
pub(super) fn prime_span(sample_rate: f64) -> usize {
    let (window, interval, _) = spectral_window(sample_rate);
    core_latency(Mode::Clean, sample_rate) + window + interval + CHUNK
}

/// Session samples from a change into clean to the moment clean starts to
/// sound — and the rest of the mix, held back for it, moves with it: long
/// enough to take in [`prime_span`] at [`PRIME_SPEED`], with a chunk to
/// spare. About a tenth of a second.
#[must_use]
pub fn prime_frames(sample_rate: f64) -> usize {
    (prime_span(sample_rate).div_ceil(PRIME_SPEED as usize)).div_ceil(CHUNK) * CHUNK + CHUNK
}

/// Session samples a change of controls to `params` waits before it
/// crosses over: [`prime_frames`] into clean, none into the other modes,
/// whose engines start at once.
#[must_use]
pub fn change_wait(params: &[f32], sample_rate: f64) -> usize {
    if mode_of(params) == Mode::Clean { prime_frames(sample_rate) } else { 0 }
}

/// The most delay any mode adds: how late a turn of the mode can make the
/// path the shifter is on, which the mix keeps room for.
#[must_use]
pub fn most_latency(sample_rate: f64) -> usize {
    Mode::ALL.iter().map(|&mode| mode_latency(mode, sample_rate)).max().unwrap_or(0)
}
