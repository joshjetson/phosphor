//! From a capture's callback to the ring the engine reads: the sound made
//! stereo, converted to the engine's rate, and stamped with when it was
//! captured — all on the capture's own thread, never the audio thread.
//!
//! The conversion is handed in ([`MakeConvert`]): the engine knows nothing
//! of DSP, and the application gives it the import's own band-limited
//! converter, run a block at a time, so a 48 kHz capture in a 44.1 kHz
//! song keeps its pitch and its length to the frame. Its work is bounded
//! by the block it is given.

use std::sync::Arc;
use std::time::Duration;

use crate::audio_input::{wide_input_ring, InputReceiver, InputSender, InputStatus, LEAST_WIDTH};

/// A running rate conversion: stereo frames in, every output frame they
/// complete appended to the vector. Answers where the first of them falls,
/// in input frames from the start of the block given (negative by the
/// filter's reach), or `None` when none was completed.
pub type Convert = Box<dyn FnMut(&[f32], &mut Vec<f32>) -> Option<f64> + Send>;

/// What makes a [`Convert`] from one rate (the first) to another.
pub type MakeConvert = Arc<dyn Fn(u32, u32) -> Convert + Send + Sync>;

/// How much of the computer's sound the ring gathers before the engine
/// reads it, in seconds. A capture hands its sound over in bursts — tens
/// of milliseconds at a time on macOS — where an interface's input comes
/// a block at a time, as evenly as the output; this rides out the gaps
/// between them, and recordings are placed by it like any other latency.
const CUSHION_SECONDS: f64 = 0.05;

/// The ring a capture of the computer's sound fills, at `rate`: stereo,
/// with its cushion.
#[must_use]
pub fn computer_ring(rate: u32) -> (InputSender, InputReceiver, Arc<InputStatus>) {
    let (sender, receiver, status) = wide_input_ring(rate, LEAST_WIDTH);
    let cushion = (CUSHION_SECONDS * f64::from(rate)) as usize;
    (sender, receiver.with_cushion(cushion), status)
}

/// A capture's way into the ring.
pub(crate) struct Feed {
    sender: InputSender,
    make: MakeConvert,
    convert: Convert,
    /// The rate the capture delivers at, and the engine's.
    from: u32,
    to: u32,
    /// One block made stereo and interleaved, at the capture's rate...
    stereo: Vec<f32>,
    /// ...and at the engine's.
    converted: Vec<f32>,
}

impl Feed {
    /// A feed into `sender` from a capture at `from` frames a second, for
    /// an engine at `to`, converting with what `make` makes.
    pub(crate) fn new(sender: InputSender, from: u32, to: u32, make: MakeConvert) -> Self {
        let convert = make(from, to);
        Self { sender, make, convert, from, to, stereo: Vec::new(), converted: Vec::new() }
    }

    /// The capture now delivers at `from`: a converter for it, if that is
    /// news. A capture says its rate with every block, and a system may
    /// change it under a running capture.
    fn deliver_at(&mut self, from: u32) {
        if from != self.from && from > 0 {
            self.from = from;
            self.convert = (self.make)(from, self.to);
        }
    }

    /// One block in separate channels at `from`: `left` and `right` — the
    /// same slice twice for a mono capture — its first frame captured
    /// `captured_ago` before now.
    pub(crate) fn planar(&mut self, left: &[f32], right: &[f32], from: u32, captured_ago: Duration) {
        self.deliver_at(from);
        self.stereo.clear();
        self.stereo.extend(left.iter().zip(right).flat_map(|(&l, &r)| [l, r]));
        self.send(captured_ago);
    }

    /// One block interleaved in `channels` at `from`: its first two
    /// channels, or its one twice.
    pub(crate) fn interleaved(&mut self, data: &[f32], channels: usize, from: u32, captured_ago: Duration) {
        self.deliver_at(from);
        let channels = channels.max(1);
        self.stereo.clear();
        self.stereo.extend(data.chunks_exact(channels).flat_map(|frame| [frame[0], frame[channels.min(2) - 1]]));
        self.send(captured_ago);
    }

    /// The block in `stereo`, converted and into the ring. The first frame
    /// out falls before or after the block's first frame by the converter's
    /// reach, and is stamped by when that instant was captured.
    fn send(&mut self, captured_ago: Duration) {
        self.converted.clear();
        let Some(at) = (self.convert)(&self.stereo, &mut self.converted) else { return };
        let ago = captured_ago.as_secs_f64() - at / f64::from(self.from.max(1));
        self.sender.push(&self.converted, LEAST_WIDTH, Duration::from_secs_f64(ago.max(0.0)));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The converter the application hands in: the DSP crate's, here only
    /// as a test's dependency.
    pub(crate) fn sinc() -> MakeConvert {
        Arc::new(|from, to| {
            let mut streaming = phosphor_dsp::resample::Streaming::new(from, to);
            Box::new(move |input: &[f32], out: &mut Vec<f32>| streaming.push(input, out))
        })
    }

    /// A capture at the engine's rate goes straight in, its mono made a
    /// middle; one at 48 kHz in a 44.1 kHz engine comes out 44.1 frames for
    /// every 48 — the same length of time.
    #[test]
    fn a_capture_lands_in_the_ring_at_the_engines_rate() {
        let (sender, mut receiver, _) = wide_input_ring(48_000, LEAST_WIDTH);
        let mut feed = Feed::new(sender, 48_000, 48_000, sinc());
        feed.planar(&[0.5, 0.25], &[0.5, 0.25], 48_000, Duration::ZERO);
        feed.interleaved(&[0.1, 0.2, 0.9, 0.3, 0.4, 0.9], 3, 48_000, Duration::ZERO);
        let mut out = [0.0f32; 8];
        receiver.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out, [0.5, 0.5, 0.25, 0.25, 0.1, 0.2, 0.3, 0.4]);

        // Told 44.1 at the start, it hears 48 with the first block and
        // converts: a second in is a second out, short by the converter's
        // reach still waiting for its last taps.
        let (sender, mut receiver, _) = wide_input_ring(44_100, LEAST_WIDTH);
        let mut feed = Feed::new(sender, 44_100, 44_100, sinc());
        let second = vec![1.0f32; 48_000];
        feed.planar(&second, &second, 48_000, Duration::ZERO);
        let mut out = vec![0.0f32; 2 * 44_100];
        receiver.pop_block(&mut out, Duration::ZERO);
        let made = out.as_chunks::<2>().0.iter().filter(|f| f[0] > 0.25 && f[1] > 0.25).count();
        assert!((44_000..44_100).contains(&made), "{made} frames for a second");
        let settled = &out[2 * 1_000..2 * 43_000];
        assert!(settled.iter().all(|&s| (s - 1.0).abs() < 1e-3), "the level moved in conversion");
    }
}
