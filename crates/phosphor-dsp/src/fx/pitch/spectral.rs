//! The spectral engine, for clean mode: the signal time-stretched by the
//! ratio with its pitch kept, then read back at the ratio through the same
//! exact resampler the splices use. The stretch is `audio-stretch`, the
//! house's one spectral engine (`stretch::smooth` renders loops with it);
//! the pitch comes from the resampler, because the stretcher's own
//! transpose measured 10 to 45 cents out on low notes and this way is
//! exact by construction.
//!
//! # Keeping the delay constant
//!
//! The stretcher is fed the input in fixed chunks of [`CHUNK`] frames —
//! never the host's blocks, since it decides silence per call — and asked
//! for the ratio's worth of output each time, the fraction carried. Its
//! output frame `m` holds the input from `P(m − out) − in` frames, where
//! `P` is where the input stood when frame `m` was made and `in`, `out` are
//! its own latencies. So to hear the input from `L` frames ago at frame
//! `t`, the reader reads the stretched stream at `M(t − L + in) + out`,
//! `M` being `P` turned round: a line through each chunk, rising at that
//! chunk's ratio. At a steady ratio the reader then moves exactly the ratio
//! a frame — exact pitch — and whatever the ratio does, what is heard is
//! always the input from exactly `L` frames ago.
//!
//! # Starting mid-song
//!
//! The stretcher takes in a window of input before what it gives out is
//! whole, and clean is heard a quarter second late, so a start — the mode
//! chosen, the bypass lifted — feeds it the input's own history from well
//! before the first frame it will be read for. All at once that was a
//! third of a small block, so it is spread: [`Spectral::begin`] sets the
//! stretcher going on the history, [`Spectral::prime`] feeds it
//! [`PRIME_SPEED`] chunks a chunk of time until it has caught up, and only
//! then, a tenth of a second on (`prime_frames`), does clean sound — the
//! change crossing over from the mode before, the rest of the mix with it.
//! [`Spectral::fresh`] is the start after a clear, with no history to take
//! in; [`Spectral::start`], all at once, is the last resort.

use audio_stretch::{AudioInput, AudioOutput, Stretch};

use crate::clock_kernel::{Kernel, KERNEL};
use crate::oversample::Decimator;
use crate::stretch::smooth::SEED;

use super::latency::{prime_span, spectral_window, stretcher_latency, CHUNK, PRIME_SPEED};
use super::level::Level;
use super::ring::Ring;

/// Input frames before `L` the first frame out after a start holds, so the
/// reader's kernel and the way into the stretched ring have settled before
/// they are read.
const MARGIN: i64 = 48;
/// Frames between chunks while catching up: half a chunk, so two go in for
/// every one that arrives.
const CATCH_UP: i64 = CHUNK as i64 / 2;

/// The input at the session's rate, for the stretcher to be fed from.
struct History {
    data: [Vec<f32>; 2],
    mask: usize,
}

impl History {
    fn new(frames: usize) -> Self {
        let capacity = frames.max(CHUNK).next_power_of_two();
        Self { data: [vec![0.0; capacity], vec![0.0; capacity]], mask: capacity - 1 }
    }

    fn at(&self, channel: usize, frame: i64) -> f32 {
        if frame < 0 { 0.0 } else { self.data[channel][frame as usize & self.mask] }
    }
}

/// A stretch of the history from `from` on, as the stretcher's input.
struct From<'a> {
    history: &'a History,
    from: i64,
}

impl AudioInput<f32> for From<'_> {
    fn channels(&self) -> usize {
        2
    }

    fn sample(&self, channel: usize, index: usize) -> f32 {
        self.history.at(channel, self.from + index as i64)
    }
}

/// The scratch one call's output lands in.
struct Out<'a>(&'a mut [Vec<f32>; 2]);

impl AudioOutput<f32> for Out<'_> {
    fn channels(&self) -> usize {
        2
    }

    fn sample(&self, channel: usize, index: usize) -> f32 {
        self.0[channel][index]
    }

    fn set_sample(&mut self, channel: usize, index: usize, value: f32) {
        self.0[channel][index] = value;
    }
}

/// The stretcher, movable to the audio thread.
///
/// `Stretch` is not `Send` for one reason: the custom frequency map a
/// caller may give it is a boxed closure with no `Send` bound. This engine
/// never gives it one — `set_freq_map` allocates, and the pitch here comes
/// from the resampler — so the field stays `None` for the stretcher's whole
/// life, and everything else in it is plain owned buffers.
struct Stretcher(Stretch);

// SAFETY: see the type's notes — the only field that is not `Send` is the
// frequency map, which is never set, so the stretcher owns nothing that is
// tied to a thread. Read `Stretch`'s fields again on any upgrade of
// `audio-stretch`: a new field that is not `Send` would make this unsound.
unsafe impl Send for Stretcher {}

/// Where one chunk's output sits in the stretched stream: the frame it
/// would start at were frames fractional, and the ratio it was made at.
#[derive(Debug, Clone, Copy, Default)]
struct Anchor {
    at: f64,
    ratio: f64,
}

/// The spectral engine.
pub(super) struct Spectral {
    stretch: Stretcher,
    /// The stretcher's own latencies: input frames, output frames.
    latency: (usize, usize),
    /// Session frames from an input frame to when it is heard, before the
    /// 2× filter pair.
    behind: f64,
    history: History,
    /// Input frames written to the history so far.
    written: i64,
    out: [Vec<f32>; 2],
    /// The stretched stream at the inner rate.
    stretched: Ring,
    /// Each chunk's place in the stretched stream, a ring by chunk.
    anchors: Vec<Anchor>,
    /// The input frame chunk 0 of this start began at, and the ratio the
    /// stream is taken to have run at before it.
    grid: i64,
    before: Anchor,
    /// The next input frame to feed, the chunks fed since the start, and
    /// when the last went in.
    fed: i64,
    chunks: i64,
    last_fed: i64,
    /// Where the next chunk's output starts in the stretched stream.
    ideal: f64,
    keep_formants: bool,
    level: Level,
    down: [Decimator; 2],
    kernel: &'static Kernel,
    /// While getting ready to sound: the input frame the priming began at,
    /// and the one by which it has caught up.
    priming: Option<(i64, i64)>,
    /// Input frames the stretcher takes in before clean sounds, and the
    /// first input frame whose output the level match learns from — after
    /// a priming, the stretcher's first window, which it made half blind.
    span: i64,
    warm_up: i64,
    learn_from: i64,
}

impl Spectral {
    /// An engine at a session rate, hearing the input `behind` frames late
    /// (before the filter pair), its ratio never past `fastest`. Allocates.
    pub(super) fn new(sample_rate: f64, behind: usize, fastest: f64) -> Self {
        let (window, interval, split) = spectral_window(sample_rate);
        let mut stretch = Stretch::with_seed(SEED);
        stretch.configure(2, window, interval, split);
        let latency = stretcher_latency(window, interval, split);
        let most_out = (CHUNK as f64 * fastest).ceil() as usize + 2;
        // The reader's reach back into the stretched stream, in its frames.
        let lookback = ((behind - latency.0) as f64 * fastest) as usize + latency.1 + 4 * CHUNK;
        let chunks_back = (behind / CHUNK + 4).next_power_of_two();
        Self {
            stretch: Stretcher(stretch),
            latency,
            behind: behind as f64,
            history: History::new(2 * behind + window + 2 * CHUNK),
            written: 0,
            out: [vec![0.0; most_out], vec![0.0; most_out]],
            stretched: Ring::new(2 * lookback),
            anchors: vec![Anchor::default(); chunks_back],
            grid: 0,
            before: Anchor::default(),
            fed: 0,
            chunks: 0,
            last_fed: 0,
            ideal: 0.0,
            keep_formants: false,
            level: Level::new(sample_rate),
            down: [Decimator::new(); 2],
            kernel: &KERNEL,
            priming: None,
            span: prime_span(sample_rate) as i64,
            warm_up: (window + interval) as i64,
            learn_from: i64::MIN,
        }
    }

    /// Drop every history: silence before, nothing fed, nothing made.
    pub(super) fn clear(&mut self) {
        self.history.data.iter_mut().for_each(|d| d.fill(0.0));
        self.written = 0;
        self.stretch.0.reset();
        self.stretched.clear();
        self.level.reset();
        self.priming = None;
    }

    /// Set the stream going at input frame `from`, the stretcher empty:
    /// chunk 0 starts there, and the stream before it is taken to have run
    /// at `ratio`.
    fn restart(&mut self, from: i64, ratio: f64) {
        self.stretch.0.reset();
        self.learn_from = i64::MIN;
        self.ideal = self.stretched.written() as f64 / 2.0;
        self.grid = from;
        self.before = Anchor { at: self.ideal, ratio };
        self.fed = from;
        self.chunks = 0;
        self.down = [Decimator::new(); 2];
    }

    /// Start from the next frame with nothing before it — right after a
    /// clear, where the history is silence and a stretcher that has taken
    /// in nothing is exactly one that has taken in that silence.
    pub(super) fn fresh(&mut self, ratio: f64) {
        self.priming = None;
        self.restart(self.written, ratio);
    }

    /// Get ready to sound `wait` frames from the next one: the stretcher set
    /// going from far enough back in the history that, fed at
    /// [`PRIME_SPEED`] by [`Spectral::prime`], it is warm and caught up by
    /// then. Call before the next frame is remembered.
    pub(super) fn begin(&mut self, ratio: f64, wait: usize) {
        let ready = self.written + wait as i64;
        self.restart(ready - self.span, ratio);
        // The level learnt afresh, from the first output the stretcher made
        // with a whole window of input behind it.
        self.level.reset();
        self.learn_from = self.grid + self.warm_up;
        self.priming = Some((self.written, ready));
    }

    /// While priming, after each frame remembered: feed the chunks the
    /// pace allows and the history holds. A comparison a frame, a chunk at
    /// a time — the same work whatever blocks the frames come in.
    #[inline]
    pub(super) fn prime(&mut self, ratio: f64) {
        let Some((began, _)) = self.priming else { return };
        let allowed = (self.written - began) * PRIME_SPEED / CHUNK as i64 + 1;
        while self.chunks < allowed && self.fed + CHUNK as i64 <= self.written {
            self.feed(ratio, self.written - 1);
        }
    }

    /// Whether priming has caught up and clean can sound from the next
    /// frame.
    pub(super) fn is_ready(&self) -> bool {
        self.priming.is_some_and(|(_, ready)| self.written >= ready && self.fed + CHUNK as i64 > self.written)
    }

    /// Sound from the next frame, the priming done: the way out filled with
    /// the frames before, so it starts mid-signal.
    pub(super) fn arrive(&mut self) {
        self.priming = None;
        self.down = [Decimator::new(); 2];
        for frame in self.written - 16..self.written {
            self.read(frame);
        }
    }

    /// Keep one input frame, whatever mode is sounding, so a start can
    /// prime the stretcher on what the input has been.
    #[inline]
    pub(super) fn remember(&mut self, left: f32, right: f32) {
        let at = self.written as usize & self.history.mask;
        self.history.data[0][at] = left;
        self.history.data[1][at] = right;
        self.written += 1;
    }

    /// Whether formants are kept where they were rather than moved with
    /// the pitch: the stretch moves them by one over the ratio first, and
    /// the resampler moves them back.
    pub(super) fn keep_formants(&mut self, keep: bool) {
        self.keep_formants = keep;
    }

    /// Start from the next frame remembered, at `ratio`, all at once: seek
    /// the stretcher on the history so its first frame out is the input
    /// from [`MARGIN`] frames before the reader's first, and feed it two
    /// chunks so the reader has frames ahead of it. Most of a millisecond
    /// in one call: the last resort for clean asked to sound before a
    /// priming has finished, which the shifter's own waits are there to
    /// make never happen. Call before the next frame is remembered.
    pub(super) fn start(&mut self, ratio: f64) {
        self.priming = None;
        self.learn_from = i64::MIN;
        let (input, output) = self.latency;
        let seek = input + (output as f64 / ratio).ceil() as usize;
        let first_out = self.written - self.behind as i64 - MARGIN;
        let fed = first_out + seek as i64;
        self.stretch.0.output_seek(&From { history: &self.history, from: fed - seek as i64 }, seek);
        self.ideal = self.stretched.written() as f64 / 2.0;
        self.grid = fed;
        self.before = Anchor { at: self.ideal, ratio };
        self.fed = fed;
        self.chunks = 0;
        // Two chunks at once: enough frames ahead of the reader to last
        // until the catch-up's next chunk, half a chunk on.
        self.feed(ratio, self.written - 1);
        self.feed(ratio, self.written - 1);
        // The way out filled with the frames before the first, which the
        // margin has already made, so it starts mid-signal.
        self.arrive();
    }

    /// One frame out, the last frame remembered being the newest input, the
    /// ratio now `ratio`: a chunk fed when one is due, then the stretched
    /// stream read where the input from exactly the engine's delay ago
    /// sits, brought down to the session's rate.
    #[inline]
    pub(super) fn next(&mut self, ratio: f64) -> [f64; 2] {
        let now = self.written - 1;
        let due = self.fed + CHUNK as i64 <= now + 1;
        if due && (self.fed + CHUNK as i64 == now + 1 || now - self.last_fed >= CATCH_UP) {
            self.feed(ratio, now);
        }
        self.read(now)
    }

    /// The stretched stream read for output frame `frame` — where the
    /// input from the engine's delay before it sits — and brought down.
    #[inline]
    fn read(&mut self, frame: i64) -> [f64; 2] {
        let u = frame as f64 - self.behind + self.latency.0 as f64;
        let out = self.latency.1 as f64;
        let first = self.stretched.read(2.0 * (self.place(u) + out), self.kernel);
        let second = self.stretched.read(2.0 * (self.place(u + 0.5) + out), self.kernel);
        [self.down[0].downsample(first[0], second[0]), self.down[1].downsample(first[1], second[1])]
    }

    /// `M(u)`: where the output made as input frame `u` went in sits in the
    /// stretched stream.
    #[inline]
    fn place(&self, u: f64) -> f64 {
        let offset = u - self.grid as f64;
        let chunk = (offset / CHUNK as f64).floor() as i64;
        if chunk < 0 {
            return self.before.at + offset * self.before.ratio;
        }
        let anchor = self.anchors[chunk as usize & (self.anchors.len() - 1)];
        anchor.at + (offset - (chunk * CHUNK as i64) as f64) * anchor.ratio
    }

    /// Feed the stretcher the next chunk at `ratio`, at input frame `now`.
    fn feed(&mut self, ratio: f64, now: i64) {
        let slot = self.chunks as usize & (self.anchors.len() - 1);
        self.anchors[slot] = Anchor { at: self.ideal, ratio };
        let start = self.ideal;
        self.ideal += CHUNK as f64 * ratio;
        let frames = (self.ideal.floor() - start.floor()) as usize;
        let formant = if self.keep_formants { (1.0 / ratio) as f32 } else { 1.0 };
        self.stretch.0.set_formant_factor(formant, false);
        self.stretch.0.process(&From { history: &self.history, from: self.fed }, CHUNK, &mut Out(&mut self.out), frames);
        // The level match: the output brought to the level of the input it
        // holds, the stretcher's latency back, which the history still has.
        let (input, output) = self.latency;
        let holds = self.fed - input as i64 - (output as f64 / ratio) as i64;
        if holds < self.learn_from {
            self.level.pass(&mut self.out, frames);
        } else {
            let power = (holds..holds + CHUNK as i64)
                .map(|f| (0..2).map(|c| f64::from(self.history.at(c, f)).powi(2)).sum::<f64>())
                .sum::<f64>()
                / (2 * CHUNK) as f64;
            self.level.apply(&mut self.out, frames, power);
        }
        for i in 0..frames {
            self.stretched.push(f64::from(self.out[0][i]), f64::from(self.out[1][i]));
        }
        self.fed += CHUNK as i64;
        self.chunks += 1;
        self.last_fed = now;
    }
}
