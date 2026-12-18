//! The sampler era's machines: what an E-mu SP-1200 or an Akai MPC60 does to
//! a sound on its way out.
//!
//! The kits built on this are not drum machines in the 808 sense. They are a
//! record, a sampler and a producer: a drum lifted off a break, cut into
//! 12-bit words, and played back through the converter and output filters of
//! one particular box. Much of what makes sampler-era drums sound the way
//! they do is that box, so it is modelled once here and every sampler-era kit plays
//! through it. A kit supplies the recording — one word at a time, at the
//! recording's own rate — and a [`Machine`] saying which box and which output.
//!
//! # The SP-1200
//!
//! * **26.04 kHz, 12-bit linear.** Nyquist is 13.02 kHz, and nothing filters
//!   the signal before it is sampled: whatever the record had above that folds
//!   back down. The recording is generated here at exactly the word instants,
//!   with no anti-aliasing, which is that.
//! * **Pitch by dropping samples.** The DAC always runs at 26.04 kHz; tuning
//!   moves a fractional read address by `ratio` per tick and plays the word
//!   it lands in, with no interpolation. Below 1 words repeat at irregular
//!   intervals, above 1 they are skipped. The jitter is the grain.
//! * **The pitched-down trick.** Sample memory was 2.5 s a sound, so
//!   producers recorded a 33 at 45 and tuned it back down, a ratio of about
//!   0.71-0.75. The recording then holds fewer words for the same sound, the
//!   effective rate is `26.04 kHz × ratio`, and the top octave goes dark and
//!   grainy. A [`Machine`] with `ratio` below 1 is exactly that: the kit's
//!   recording is generated at the faster speed, which is the same as
//!   generating it in heard time at `26.04 kHz × ratio` — see [`Machine::fs`].
//! * **The outputs.** Outs 1 and 2 run through an SSM2044 four-pole low-pass
//!   with its own decaying cutoff envelope; outs 3 to 6 through a fixed
//!   analog low-pass reported around 6-8 kHz; outs 7 and 8 through nothing at
//!   all, so the zero-order hold's images above 13 kHz reach the mixer. Which
//!   output a sound left by is part of the sound.
//!
//! # The MPC60
//!
//! Twelve bits again, but *non-linear*: the converter companded, so its
//! quantisation noise follows the signal down rather than sitting under the
//! tail at a fixed level — thicker and smoother than the SP's grain. 40 kHz,
//! and a gentle two-pole at the top of the band.
//!
//! # The panel
//!
//! TUNE on a strip is the sampler's pitch slider, so it moves the playback
//! ratio: pitch and length together, as dropping samples does.

use super::super::*;
use super::room::{Line, Room};

/// The SP-1200's DAC clock.
pub(crate) const SP_RATE: f64 = 26_040.0;
/// The MPC60's.
pub(crate) const MPC60_RATE: f64 = 40_000.0;
/// Both machines store twelve bits; they differ in how.
const WORD_BITS: u32 = 12;
/// Where the SP's outs 3-6 roll off.
pub(crate) const SP_FIXED_HZ: f64 = 7_500.0;
/// Where the MPC60's output stage does.
const MPC60_OUT_HZ: f64 = 16_000.0;
/// The µ in the MPC60's compander.
const MU: f64 = 255.0;
/// The most words one DAC tick can read. A ratio past this many is a tuning
/// no panel position reaches; the bound is what keeps the loop finite.
const MOST_WORDS: u32 = 4;

/// What follows the converter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Output {
    /// SP-1200 outs 1-2: the SSM2044 four-pole, its cutoff falling from
    /// `from` to `to` Hz with time constant `tau` seconds.
    Swept { from: f64, to: f64, tau: f64 },
    /// A fixed two-pole at this many Hz: the SP's outs 3-6 at
    /// [`SP_FIXED_HZ`], and the MPC60's gentle one at the top of the band.
    Fixed(f64),
    /// SP-1200 outs 7-8: the hold, straight out.
    Raw,
}

/// How a word is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Word {
    Linear,
    Companded,
}

/// One box, one output, one tuning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Machine {
    /// The DAC clock.
    pub(crate) rate: f64,
    /// The playback ratio the sound was set to when it was sampled.
    pub(crate) ratio: f64,
    pub(crate) word: Word,
    pub(crate) out: Output,
}

impl Machine {
    pub(crate) const fn sp(ratio: f64, out: Output) -> Self {
        Self { rate: SP_RATE, ratio, word: Word::Linear, out }
    }

    pub(crate) const fn mpc60() -> Self {
        Self { rate: MPC60_RATE, ratio: 1.0, word: Word::Companded, out: Output::Fixed(MPC60_OUT_HZ) }
    }

    /// The recording's word rate in heard time: how many words make one
    /// second of the sound as it is played back at `ratio`. A kit generates
    /// its recording at this rate, with every frequency and time in it written
    /// as heard.
    pub(crate) fn fs(self) -> f64 {
        self.rate * self.ratio
    }

    fn convert(self, x: f64) -> f64 {
        match self.word {
            Word::Linear => crate::word::quantize(x, WORD_BITS),
            Word::Companded => companded(x, WORD_BITS),
        }
    }
}

/// One word through a continuous µ-law compander at `bits`.
///
/// Not [`compand`]: that one is the eight-bit segmented G.711 format the
/// LinnDrum's and the DMX's AM6070 converters store, and its step table is
/// that format's. The MPC60 kept twelve bits through its own non-linear
/// converter, so this is the curve itself — compress, cut to `bits`, expand —
/// which has the property that matters: a step size that follows the signal.
pub(crate) fn companded(x: f64, bits: u32) -> f64 {
    let ln = MU.ln_1p();
    let y = x.clamp(-1.0, 1.0);
    let compressed = y.signum() * (MU * y.abs()).ln_1p() / ln;
    let q = crate::word::quantize(compressed, bits);
    q.signum() * ((q.abs() * ln).exp() - 1.0) / MU
}

/// How hard a pad was hit, as a gain.
///
/// The drum machines in this rack take velocity onto an 808's trigger bus,
/// where the softest step is still 3.5 V of 13.5 — about 6 dB down at
/// velocity 40. Fine for an accent pattern, useless for a ghost note, and
/// ghost notes are half of a boom bap snare part. A sampler's pads scale the
/// sample, so this is a curve on the sample's level: velocity to the power
/// 1.75, which puts 40 at −17.6 dB, 64 at −10.4 and 100 at −3.6. The ACCENT
/// knob is how much of the curve reaches the pad, as it is on the machines:
/// at the bottom every hit is full level.
pub(crate) fn strike_level(accent: f64, velocity: f64) -> f64 {
    const CURVE: f64 = 1.75;
    let soft = velocity.clamp(0.0, 1.0).powf(CURVE);
    1.0 - accent.clamp(0.0, 1.0) * (1.0 - soft)
}

/// One voice's sampler: the machine's playback state, and the scratch the
/// kit's recording is generated with.
#[derive(Debug)]
pub(crate) struct Era {
    /// Fractional read address, in words, and the address of the next word
    /// not yet read.
    position: f64,
    next: f64,
    /// The word the DAC is holding.
    held: f64,
    /// The output stage: two two-poles, for the SP's four-pole.
    out: [Svf; 2],
    /// The recording's own oscillators, filters and envelope states. What
    /// each slot means is the sound's business; they are cleared per hit.
    pub(crate) phase: [f64; 6],
    pub(crate) svf: [Svf; 6],
    pub(crate) state: [f64; 6],
    /// A short delay line for a comb, read by how far back this hit has
    /// written — so, like the room, it needs no clearing.
    pub(crate) line: Line<512>,
    /// The room the recording was made in. Boxed: it is forty-odd kilobytes
    /// of delay line, allocated with the voice and never on the audio thread.
    pub(crate) room: Box<Room>,
}

impl Era {
    pub(crate) fn new() -> Self {
        Self {
            position: 0.0,
            next: 0.0,
            held: 0.0,
            out: [Svf::new(); 2],
            phase: [0.0; 6],
            svf: [Svf::new(); 6],
            state: [0.0; 6],
            line: Line::new(),
            room: Box::new(Room::new()),
        }
    }

    /// A new hit. The room is set by the sound that uses one.
    pub(crate) fn start(&mut self) {
        self.position = 0.0;
        self.next = 0.0;
        self.held = 0.0;
        self.out = [Svf::new(); 2];
        self.phase = [0.0; 6];
        self.svf = [Svf::new(); 6];
        self.state = [0.0; 6];
    }

    /// One DAC tick at playback ratio `play`: how many new words of the
    /// recording it reads. Every word is read in order, even one a ratio
    /// above 1 skips over, because the recording's filters need each of them;
    /// only the last is heard.
    pub(crate) fn due(&mut self, play: f64) -> u32 {
        let mut words = 0;
        while self.position >= self.next && words < MOST_WORDS {
            self.next += 1.0;
            words += 1;
        }
        // A ratio past the bound loses its extra words rather than falling
        // further and further behind.
        if self.position >= self.next {
            self.next = self.position.floor() + 1.0;
        }
        self.position += play;
        words
    }

    /// Store one word of the recording, as this machine stores it, and hold
    /// it on the DAC.
    pub(crate) fn latch(&mut self, x: f64, machine: Machine) {
        self.held = machine.convert(x);
    }

    /// The held word through the output the sound left by, at the host rate.
    /// `t` is seconds since the pad was hit, which is what the SP's filter
    /// envelope runs on.
    pub(crate) fn output(&mut self, machine: Machine, t: f64, sr: f64) -> f64 {
        let top = sr * 0.45;
        match machine.out {
            Output::Raw => self.held,
            Output::Fixed(hz) => self.out[0].lowpass(self.held, hz.min(top), 0.707, sr),
            Output::Swept { from, to, tau } => {
                let hz = (to + (from - to) * (-t / tau).exp()).min(top);
                // Butterworth's two sections for a four-pole.
                let a = self.out[0].lowpass(self.held, hz, 0.541, sr);
                self.out[1].lowpass(a, hz, 1.307, sr)
            }
        }
    }
}
