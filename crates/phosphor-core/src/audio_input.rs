//! The audio interface's input, on its way to the tracks.
//!
//! The device delivers input on a callback of its own, on a thread of its
//! own, at a rhythm of its own. A ring sits between that callback and the
//! output callback that runs the mixer: the input side pushes what the
//! microphone heard, the output side takes exactly one block of it per
//! block it renders. Single producer, single consumer, sized once when the
//! stream opens — nothing on either side ever waits or allocates.
//!
//! Two channels go through, whatever the device has: input 1 and input 2,
//! which is what a track chooses between. A one-channel device leaves
//! input 2 silent; a device with more keeps its first two.
//!
//! # How late the input is
//!
//! A sound the player makes in time with what they hear reaches the input
//! after a round trip: out through the output's buffers and converter, back
//! in through the input's, and through this ring in between. The recording
//! lands that late on the timeline unless it is moved back by the same
//! amount, so the trip is measured here, every block, from the times the
//! device reports: when the oldest frame of this block was captured, and
//! when the block about to be rendered will be heard.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::HeapRb;

use crate::engine::VuLevels;

/// Input channels carried to the tracks: input 1 and input 2.
pub const CHANNELS: usize = 2;

/// How much input the ring holds, in seconds. Far more than a block — the
/// two callbacks start at different moments and do not always alternate —
/// and the excess is trimmed away (see [`InputReceiver::pop_block`]), so
/// the size buys slack, not latency.
const RING_SECONDS: usize = 2;

/// What a track takes from the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputChoice {
    /// Input 1, mono. Where a microphone or a guitar usually goes.
    #[default]
    One,
    /// Input 2, mono.
    Two,
    /// Inputs 1 and 2 as a stereo pair.
    Stereo,
}

impl InputChoice {
    pub const ALL: [Self; 3] = [Self::One, Self::Two, Self::Stereo];

    /// How it is stored in the track's switches.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::One => 0,
            Self::Two => 1,
            Self::Stereo => 2,
        }
    }

    /// Anything unknown is input 1.
    #[must_use]
    pub const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Two,
            2 => Self::Stereo,
            _ => Self::One,
        }
    }

    /// Channels a recording of it has.
    #[must_use]
    pub const fn channels(self) -> u16 {
        match self {
            Self::Stereo => 2,
            _ => 1,
        }
    }


    /// The one after this, round the three.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::One => Self::Two,
            Self::Two => Self::Stereo,
            Self::Stereo => Self::One,
        }
    }

    /// This choice's frame of the interface's pair, as a left/right pair:
    /// a mono input is heard in the middle.
    #[inline]
    #[must_use]
    pub fn frame(self, pair: &[f32]) -> (f32, f32) {
        match self {
            Self::One => (pair[0], pair[0]),
            Self::Two => (pair[1], pair[1]),
            Self::Stereo => (pair[0], pair[1]),
        }
    }
}

/// What the input is doing, for the screen. Written by the two audio
/// callbacks, read by anyone.
#[derive(Debug)]
pub struct InputStatus {
    /// The clock both callbacks stamp against.
    origin: Instant,
    /// The rate the input runs at.
    pub sample_rate: u32,
    /// Blocks the output asked for that the input had not delivered yet:
    /// the input device fell behind, and silence was recorded instead.
    pub underruns: AtomicU32,
    /// Input that found the ring full and was dropped.
    pub overruns: AtomicU32,
    /// The measured round trip in frames — see the module's notes. Zero
    /// until it has been measured.
    pub round_trip: AtomicU32,
    /// The interface's own two meters, before any track.
    pub meter: VuLevels,
    /// Set when either input touched full scale; the screen clears it after
    /// holding the warning up long enough to be read.
    pub clipped: AtomicBool,
    /// When the most recent input block's first frame was captured, in
    /// nanoseconds since `origin` — signed, since the first block can have
    /// been captured before the clock started...
    capture_nanos: AtomicI64,
    /// ...and which frame that was, counting from the stream's start.
    capture_frame: AtomicU64,
}

impl InputStatus {
    fn new(sample_rate: u32) -> Self {
        Self {
            origin: Instant::now(),
            sample_rate,
            underruns: AtomicU32::new(0),
            overruns: AtomicU32::new(0),
            round_trip: AtomicU32::new(0),
            meter: VuLevels::new(),
            clipped: AtomicBool::new(false),
            capture_nanos: AtomicI64::new(0),
            capture_frame: AtomicU64::new(0),
        }
    }

    fn nanos_now(&self) -> i64 {
        self.origin.elapsed().as_nanos() as i64
    }
}

/// The input device's end of the ring.
pub struct InputSender {
    ring: ringbuf::HeapProd<f32>,
    status: Arc<InputStatus>,
    /// Frames pushed since the stream began.
    pushed: u64,
}

/// The output callback's end of the ring.
pub struct InputReceiver {
    ring: ringbuf::HeapCons<f32>,
    status: Arc<InputStatus>,
    /// Frames taken since the stream began.
    popped: u64,
    /// The round trip, smoothed, in frames.
    round_trip: f64,
    /// Whether the input has delivered anything yet. Until it has, a short
    /// ring is the two streams starting at different moments, not the
    /// input falling behind, and is not counted.
    flowing: bool,
}

/// A linked pair for an input running at `sample_rate`, and the status
/// both ends report into.
#[must_use]
pub fn input_ring(sample_rate: u32) -> (InputSender, InputReceiver, Arc<InputStatus>) {
    let status = Arc::new(InputStatus::new(sample_rate));
    // A whole number of pairs, and every push, pop and skip moves whole
    // pairs: so the ring's free and filled lengths are always even, a pair
    // is pushed whole or not at all, and input 1 never slides into input
    // 2's place.
    let capacity = sample_rate.max(1) as usize * RING_SECONDS * CHANNELS;
    let (ring, cons) = HeapRb::<f32>::new(capacity).split();
    (
        InputSender { ring, status: Arc::clone(&status), pushed: 0 },
        InputReceiver { ring: cons, status: Arc::clone(&status), popped: 0, round_trip: 0.0, flowing: false },
        status,
    )
}

impl InputSender {
    /// Hand the ring one device block: `data` interleaved in the device's
    /// own `channels`, its first frame captured `captured_ago` before now.
    ///
    /// Frame by frame into the pair the tracks read. A full ring drops the
    /// rest of the block and counts it — the output side has stopped
    /// taking, and blocking the device's thread would only lose more.
    pub fn push(&mut self, data: &[f32], channels: usize, captured_ago: Duration) {
        let channels = channels.max(1);
        let now = self.status.nanos_now();
        // Two stores, not one: the output side can read the time of one
        // block beside the frame of the next. That one measurement is off
        // by a block, and the smoothing in `measure` swallows it — cheaper
        // than a lock or a sequence count on both audio threads.
        self.status.capture_nanos.store(now - captured_ago.as_nanos() as i64, Ordering::Relaxed);
        self.status.capture_frame.store(self.pushed, Ordering::Relaxed);
        for frame in data.chunks_exact(channels) {
            let pair = [frame[0], if channels > 1 { frame[1] } else { 0.0 }];
            if self.ring.push_slice(&pair) < CHANNELS {
                self.status.overruns.fetch_add(1, Ordering::Relaxed);
                break;
            }
            self.pushed += 1;
        }
    }
}

impl InputReceiver {
    /// Fill `out` — interleaved input 1 and input 2, one output block's
    /// worth — from the ring. A ring that is short fills with silence and
    /// counts an underrun; a ring holding far more than the device needs
    /// drops its oldest frames, so the input is never heard later than it
    /// has to be. `heard_in` is how long until the block being rendered
    /// reaches the speakers, which the round trip is measured against.
    pub fn pop_block(&mut self, out: &mut [f32], heard_in: Duration) {
        let frames = out.len() / CHANNELS;
        // Never more than a few blocks behind: two callbacks that started
        // at different moments would otherwise keep that difference as
        // latency for as long as the stream runs.
        let keep = (frames * 4).max(2048) * CHANNELS;
        let excess = self.ring.occupied_len().saturating_sub(keep + frames * CHANNELS);
        let dropped = self.ring.skip(excess - excess % CHANNELS);
        self.popped += (dropped / CHANNELS) as u64;

        let first = self.popped;
        let got = self.ring.pop_slice(out);
        let got = got - got % CHANNELS;
        self.popped += (got / CHANNELS) as u64;
        if got < out.len() {
            out[got..].fill(0.0);
            if self.flowing {
                self.status.underruns.fetch_add(1, Ordering::Relaxed);
            }
        }
        if got > 0 {
            self.flowing = true;
            self.measure(first, heard_in);
        }
        self.meter(out);
    }

    /// The round trip of frame `first`: from its capture to the moment the
    /// block it is recorded against will be heard.
    fn measure(&mut self, first: u64, heard_in: Duration) {
        let rate = f64::from(self.status.sample_rate.max(1));
        let capture_nanos = self.status.capture_nanos.load(Ordering::Relaxed) as f64;
        let capture_frame = self.status.capture_frame.load(Ordering::Relaxed) as f64;
        let captured = capture_nanos + (first as f64 - capture_frame) / rate * 1e9;
        let heard = self.status.nanos_now() as f64 + heard_in.as_nanos() as f64;
        let trip = (heard - captured) / 1e9 * rate;
        if !(0.0..rate).contains(&trip) {
            return;
        }
        // Smoothed, because the two stamps come from two threads and a
        // single pair can straddle a callback.
        self.round_trip =
            if self.round_trip == 0.0 { trip } else { self.round_trip + (trip - self.round_trip) * 0.05 };
        self.status.round_trip.store(self.round_trip.round() as u32, Ordering::Relaxed);
    }

    fn meter(&self, block: &[f32]) {
        let mut peak = [0.0f32; CHANNELS];
        for pair in block.as_chunks::<CHANNELS>().0 {
            peak[0] = peak[0].max(pair[0].abs());
            peak[1] = peak[1].max(pair[1].abs());
        }
        let frames = block.len() / CHANNELS;
        let release = crate::engine::vu_release(frames, self.status.sample_rate as f32);
        self.status.meter.publish(peak[0], peak[1], release);
        if peak[0] >= CLIP_LEVEL || peak[1] >= CLIP_LEVEL {
            self.status.clipped.store(true, Ordering::Relaxed);
        }
    }
}

/// The level an input counts as clipped at: a hair under full scale,
/// because a converter driven into its rail reads back a code or two
/// short of it.
pub const CLIP_LEVEL: f32 = 0.999;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_comes_out_as_it_went_in_and_a_short_ring_is_silence() {
        let (mut tx, mut rx, status) = input_ring(48_000);
        // Before the input has said anything, an empty ring is the two
        // streams starting at different moments.
        let mut out = [9.0f32; 8];
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out, [0.0; 8]);
        assert_eq!(status.underruns.load(Ordering::Relaxed), 0, "a late start counted as falling behind");
        // A mono device: input 2 is silent. The first block with anything
        // in it is still the start.
        tx.push(&[0.1, 0.2, 0.3], 1, Duration::ZERO);
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out, [0.1, 0.0, 0.2, 0.0, 0.3, 0.0, 0.0, 0.0]);
        assert_eq!(status.underruns.load(Ordering::Relaxed), 0);
        // Once it is flowing, a short block is the input falling behind.
        tx.push(&[0.4], 1, Duration::ZERO);
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out, [0.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(status.underruns.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_wide_device_gives_its_first_two_channels() {
        let (mut tx, mut rx, _) = input_ring(48_000);
        tx.push(&[0.1, 0.2, 0.9, 0.3, 0.4, 0.9], 3, Duration::ZERO);
        let mut out = [0.0f32; 4];
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4]);
    }

    #[test]
    fn a_ring_far_ahead_drops_its_oldest_input() {
        let (mut tx, mut rx, _) = input_ring(48_000);
        let lots: Vec<f32> = (0..20_000).map(|i| i as f32).collect();
        tx.push(&lots, 1, Duration::ZERO);
        let mut out = vec![0.0f32; 128];
        rx.pop_block(&mut out, Duration::ZERO);
        // Kept: a few blocks' slack plus this block; the first frame out is
        // from near the end, not the start.
        assert!(out[0] > 10_000.0, "the oldest input was kept: {}", out[0]);
    }

    #[test]
    fn the_round_trip_is_the_time_from_capture_to_hearing() {
        let (mut tx, mut rx, status) = input_ring(48_000);
        // Captured 2 ms ago; heard 3 ms from now: 5 ms, 240 frames — plus
        // however long this machine took between the two calls, which a
        // busy test run can make a good deal more than nothing.
        let started = std::time::Instant::now();
        tx.push(&[0.0; 256], 1, Duration::from_millis(2));
        let mut out = [0.0f32; 512];
        rx.pop_block(&mut out, Duration::from_millis(3));
        let between = (started.elapsed().as_secs_f64() * 48_000.0).ceil() as u32;
        let trip = status.round_trip.load(Ordering::Relaxed);
        assert!((239..=241 + between).contains(&trip), "measured {trip} frames, {between} passed");
    }

    #[test]
    fn a_choice_reads_its_channels() {
        let pair = [0.25, -0.5];
        assert_eq!(InputChoice::One.frame(&pair), (0.25, 0.25));
        assert_eq!(InputChoice::Two.frame(&pair), (-0.5, -0.5));
        assert_eq!(InputChoice::Stereo.frame(&pair), (0.25, -0.5));
        for choice in InputChoice::ALL {
            assert_eq!(InputChoice::from_u8(choice.to_u8()), choice);
        }
    }
}
