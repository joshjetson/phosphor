//! The audio interface's input, on its way to the tracks.
//!
//! The device delivers input on a callback of its own, on a thread of its
//! own, at a rhythm of its own. A ring sits between that callback and the
//! output callback that runs the mixer: the input side pushes what the
//! microphone heard, the output side takes exactly one block of it per
//! block it renders. Single producer, single consumer, sized once when the
//! stream opens — nothing on either side ever waits or allocates.
//!
//! Every input the device has goes through, up to [`MAX_INPUTS`], and
//! never fewer than two: a one-channel device leaves input 2 silent. The
//! ring's width is the device's, fixed when the stream opens, and a track
//! chooses one input or a pair of them from it.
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

/// The fewest channels a ring carries: inputs 1 and 2, so a one-channel
/// device has an input 2 to choose, silent.
pub const LEAST_WIDTH: usize = 2;

/// The most inputs carried to the tracks. An eight-input interface has all
/// of its own; a wider one keeps its first eight.
pub const MAX_INPUTS: usize = 8;

/// How wide the ring is for a device with `channels` inputs.
#[must_use]
pub fn ring_width(channels: u16) -> usize {
    usize::from(channels).clamp(LEAST_WIDTH, MAX_INPUTS)
}

/// How much input the ring holds, in seconds. Far more than a block — the
/// two callbacks start at different moments and do not always alternate —
/// and the excess is trimmed away (see [`InputReceiver::pop_block`]), so
/// the size buys slack, not latency.
const RING_SECONDS: usize = 2;

/// What a track takes from the interface: one input, or a pair of them.
///
/// Kept as the number a song stores, in threes — each pair of inputs gives
/// its first, its second, then the two together — so in1, in2 and 1+2 are
/// 0, 1 and 2 as they always were, and in3, in4 and 3+4 follow on. A song
/// saved before there were more than two opens unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputChoice(u8);

/// Every choice there can be: three to each pair of inputs.
const CHOICES: u8 = (MAX_INPUTS / 2 * 3) as u8;

// The names the first three had when they were the only three, kept so
// that code and songs saying `InputChoice::Stereo` still read as they did.
#[allow(non_upper_case_globals)]
impl InputChoice {
    /// Input 1, mono. Where a microphone or a guitar usually goes.
    pub const One: Self = Self(0);
    /// Input 2, mono.
    pub const Two: Self = Self(1);
    /// Inputs 1 and 2 as a stereo pair.
    pub const Stereo: Self = Self(2);
    /// What the computer itself plays — a browser, a music app — rather
    /// than the interface: see [`crate::computer_audio`]. Stereo.
    pub const Computer: Self = Self(COMPUTER);
}

/// The number a song stores for [`InputChoice::Computer`]: far past any
/// interface's inputs, so more of those one day never reach it. A version
/// from before it reads it as input 1.
const COMPUTER: u8 = 128;

impl InputChoice {
    pub const ALL: [Self; CHOICES as usize] = {
        let mut all = [Self(0); CHOICES as usize];
        let mut i = 0;
        while i < CHOICES {
            all[i as usize] = Self(i);
            i += 1;
        }
        all
    };

    /// How it is stored in the track's switches.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        self.0
    }

    /// Anything unknown is input 1.
    #[must_use]
    pub const fn from_u8(value: u8) -> Self {
        if value < CHOICES || value == COMPUTER {
            Self(value)
        } else {
            Self::One
        }
    }

    /// Whether it is the computer's own sound rather than the interface.
    #[must_use]
    pub const fn is_computer(self) -> bool {
        self.0 == COMPUTER
    }

    /// The inputs it takes, counted from 0, as left and right: the same
    /// one twice for a mono input. The computer's sound is a ring of its
    /// own, left and right.
    #[must_use]
    pub const fn sides(self) -> (usize, usize) {
        if self.is_computer() {
            return (0, 1);
        }
        let first = (self.0 / 3) as usize * 2;
        match self.0 % 3 {
            0 => (first, first),
            1 => (first + 1, first + 1),
            _ => (first, first + 1),
        }
    }

    /// Whether it is a pair of inputs rather than one.
    #[must_use]
    pub const fn is_pair(self) -> bool {
        self.is_computer() || self.0 % 3 == 2
    }

    /// Channels a recording of it has.
    #[must_use]
    pub const fn channels(self) -> u16 {
        if self.is_pair() {
            2
        } else {
            1
        }
    }

    /// How many inputs a device needs for this choice to hear anything.
    #[must_use]
    pub const fn needs(self) -> u16 {
        self.sides().1 as u16 + 1
    }

    /// The one after this, round those a device with `inputs` channels
    /// has — never fewer than in1, in2 and 1+2, so a one-channel device
    /// still offers the three it always did, and says what is missing.
    #[must_use]
    pub const fn next_within(self, inputs: u16) -> Self {
        let limit = if (inputs as usize) < LEAST_WIDTH { LEAST_WIDTH as u16 } else { inputs };
        let next = Self::from_u8(self.0 + 1);
        if next.0 == 0 || next.needs() > limit {
            Self::One
        } else {
            next
        }
    }

    /// The next a track's input steps to: round the interface's inputs as
    /// [`InputChoice::next_within`] goes, then the computer's sound before
    /// input 1 again where the computer's sound can be had.
    #[must_use]
    pub const fn next_in_cycle(self, inputs: u16, computer: bool) -> Self {
        if self.is_computer() {
            return Self::One;
        }
        let next = self.next_within(inputs);
        if next.0 == 0 && computer {
            Self::Computer
        } else {
            next
        }
    }

    /// This choice's part of one frame of the interface, as a left/right
    /// pair: a mono input is heard in the middle, and an input the frame
    /// does not have is silence.
    #[inline]
    #[must_use]
    pub fn frame(self, frame: &[f32]) -> (f32, f32) {
        let (left, right) = self.sides();
        let at = |i: usize| frame.get(i).copied().unwrap_or(0.0);
        (at(left), at(right))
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
    /// The interface's own meters, before any track: one a pair of
    /// inputs, inputs 1 and 2 first.
    pub meters: [VuLevels; MAX_INPUTS / 2],
    /// Set when any input touched full scale; the screen clears it after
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
            meters: std::array::from_fn(|_| VuLevels::new()),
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
    /// Inputs a frame of the ring carries.
    width: usize,
    /// One frame on its way in: the device's first `width` inputs, and
    /// silence past a device that has fewer.
    frame: [f32; MAX_INPUTS],
}

/// The output callback's end of the ring.
pub struct InputReceiver {
    ring: ringbuf::HeapCons<f32>,
    status: Arc<InputStatus>,
    /// Inputs a frame of the ring carries.
    width: usize,
    /// Frames taken since the stream began.
    popped: u64,
    /// The round trip, smoothed, in frames.
    round_trip: f64,
    /// Whether the input has delivered anything yet. Until it has, a short
    /// ring is the two streams starting at different moments, not the
    /// input falling behind, and is not counted.
    flowing: bool,
    /// Frames the ring gathers before it is read, and gathers again after
    /// running dry: none for an interface, whose blocks come as evenly as
    /// the output's, and a few tens of milliseconds for a capture of the
    /// computer's sound, which hands its sound over in uneven bursts — see
    /// [`InputReceiver::with_cushion`].
    cushion: usize,
    /// Whether the cushion has been gathered.
    primed: bool,
}

/// A linked pair for a two-input ring running at `sample_rate`, and the
/// status both ends report into.
#[must_use]
pub fn input_ring(sample_rate: u32) -> (InputSender, InputReceiver, Arc<InputStatus>) {
    wide_input_ring(sample_rate, LEAST_WIDTH)
}

/// [`input_ring`], `width` inputs wide — see [`ring_width`].
#[must_use]
pub fn wide_input_ring(sample_rate: u32, width: usize) -> (InputSender, InputReceiver, Arc<InputStatus>) {
    let width = width.clamp(LEAST_WIDTH, MAX_INPUTS);
    let status = Arc::new(InputStatus::new(sample_rate));
    // A whole number of frames, and every push, pop and skip moves whole
    // frames: so the ring's free and filled lengths are always a multiple
    // of the width, a frame is pushed whole or not at all, and input 1
    // never slides into input 2's place.
    let capacity = sample_rate.max(1) as usize * RING_SECONDS * width;
    let (ring, cons) = HeapRb::<f32>::new(capacity).split();
    (
        InputSender { ring, status: Arc::clone(&status), pushed: 0, width, frame: [0.0; MAX_INPUTS] },
        InputReceiver {
            ring: cons,
            status: Arc::clone(&status),
            width,
            popped: 0,
            round_trip: 0.0,
            flowing: false,
            cushion: 0,
            primed: true,
        },
        status,
    )
}

impl InputSender {
    /// Hand the ring one device block: `data` interleaved in the device's
    /// own `channels`, its first frame captured `captured_ago` before now.
    ///
    /// Frame by frame into the inputs the tracks read. A full ring drops
    /// the rest of the block and counts it — the output side has stopped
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
        // Only the device's own inputs are ever written into the frame, so
        // the rest of it stays the silence it was made with.
        let take = channels.min(self.width);
        for frame in data.chunks_exact(channels) {
            self.frame[..take].copy_from_slice(&frame[..take]);
            if self.ring.push_slice(&self.frame[..self.width]) < self.width {
                self.status.overruns.fetch_add(1, Ordering::Relaxed);
                break;
            }
            self.pushed += 1;
        }
    }
}

impl InputReceiver {
    /// Inputs a frame of it carries: what the mixer's input block is laid
    /// out in while this is the input.
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// Gather `frames` before reading, and again after running dry: for a
    /// source whose sound arrives in bursts. The round trip measured
    /// includes the cushion, so recordings are placed by it all the same.
    #[must_use]
    pub fn with_cushion(mut self, frames: usize) -> Self {
        self.cushion = frames;
        self.primed = frames == 0;
        self
    }

    /// Fill `out` — interleaved inputs, [`InputReceiver::width`] to a
    /// frame, one output block's worth — from the ring. A ring that is
    /// short fills with silence and counts an underrun; a ring holding far
    /// more than the device needs drops its oldest frames, so the input is
    /// never heard later than it has to be. `heard_in` is how long until
    /// the block being rendered reaches the speakers, which the round trip
    /// is measured against.
    pub fn pop_block(&mut self, out: &mut [f32], heard_in: Duration) {
        let width = self.width;
        let frames = out.len() / width;
        // Never more than a few blocks behind: two callbacks that started
        // at different moments would otherwise keep that difference as
        // latency for as long as the stream runs.
        // A cushion is kept whole, and the bursts either side of it.
        let keep = (frames * 4).max(2048).max(self.cushion * 3) * width;
        let excess = self.ring.occupied_len().saturating_sub(keep + frames * width);
        let dropped = self.ring.skip(excess - excess % width);
        self.popped += (dropped / width) as u64;

        // Gathering the cushion: silence until there is a block past it.
        if !self.primed {
            if self.ring.occupied_len() < (self.cushion + frames) * width {
                out.fill(0.0);
                self.meter(out);
                return;
            }
            self.primed = true;
        }

        let first = self.popped;
        let got = self.ring.pop_slice(out);
        let got = got - got % width;
        self.popped += (got / width) as u64;
        if got < out.len() {
            out[got..].fill(0.0);
            if self.flowing {
                self.status.underruns.fetch_add(1, Ordering::Relaxed);
            }
            // Run dry: gathered again, so one late burst is one gap rather
            // than a gap at every block from then on.
            self.primed = self.cushion == 0;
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
        let width = self.width;
        let mut peak = [0.0f32; MAX_INPUTS];
        for frame in block.chunks_exact(width) {
            for (p, s) in peak.iter_mut().zip(frame) {
                *p = p.max(s.abs());
            }
        }
        let frames = block.len() / width;
        let release = crate::engine::vu_release(frames, self.status.sample_rate as f32);
        for (meter, pair) in self.status.meters.iter().zip(peak[..width.next_multiple_of(2)].as_chunks::<2>().0) {
            meter.publish(pair[0], pair[1], release);
        }
        if peak.iter().any(|&p| p >= CLIP_LEVEL) {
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

    /// A song's stored input reads as it always did, and the inputs past
    /// two follow on in threes.
    #[test]
    fn choices_keep_their_stored_numbers_and_reach_past_two() {
        assert_eq!((InputChoice::One.to_u8(), InputChoice::Two.to_u8(), InputChoice::Stereo.to_u8()), (0, 1, 2));
        assert_eq!(InputChoice::from_u8(3).sides(), (2, 2), "3 is in3");
        assert_eq!(InputChoice::from_u8(4).sides(), (3, 3), "4 is in4");
        assert_eq!(InputChoice::from_u8(5).sides(), (2, 3), "5 is 3+4");
        assert_eq!(InputChoice::from_u8(200), InputChoice::One, "an unknown number is input 1");
        assert_eq!(InputChoice::from_u8(5).needs(), 4);
        let frame = [0.1, 0.2, 0.3, 0.4];
        assert_eq!(InputChoice::from_u8(5).frame(&frame), (0.3, 0.4));
        assert_eq!(InputChoice::from_u8(3).frame(&frame[..2]), (0.0, 0.0), "an input the frame lacks is silence");
    }

    /// The track's picker goes as far as the device: round the first three
    /// on a one- or two-input device, as it always did, and on through
    /// in3, in4 and 3+4 on a four-input one.
    #[test]
    fn the_cycle_stops_at_the_devices_inputs() {
        let walk = |inputs: u16| {
            let mut at = InputChoice::One;
            let mut seen = vec![at];
            loop {
                at = at.next_within(inputs);
                if at == InputChoice::One {
                    return seen;
                }
                seen.push(at);
            }
        };
        let labels = |inputs| walk(inputs).iter().map(|c| c.to_u8()).collect::<Vec<_>>();
        assert_eq!(labels(1), [0, 1, 2]);
        assert_eq!(labels(2), [0, 1, 2]);
        assert_eq!(labels(4), [0, 1, 2, 3, 4, 5]);
        assert_eq!(labels(3), [0, 1, 2, 3], "a three-input device has in3 and no pair past it");
        assert_eq!(labels(64).len(), InputChoice::ALL.len());
        // A song on in3 opened on a two-input device steps back to in1.
        assert_eq!(InputChoice::from_u8(3).next_within(2), InputChoice::One);
    }

    #[test]
    fn a_wide_ring_carries_every_input_and_pads_a_narrow_device() {
        let (mut tx, mut rx, _) = wide_input_ring(48_000, ring_width(4));
        assert_eq!(rx.width(), 4);
        tx.push(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8], 4, Duration::ZERO);
        let mut out = [0.0f32; 8];
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);
        // Wider than the most carried: its first eight.
        assert_eq!(ring_width(18), MAX_INPUTS);
        assert_eq!(ring_width(1), LEAST_WIDTH);
        // A three-input device in a ring of three: whole frames, no drift.
        let (mut tx, mut rx, _) = wide_input_ring(48_000, 3);
        tx.push(&[0.1, 0.2, 0.3], 3, Duration::ZERO);
        let mut out = [9.0f32; 3];
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out, [0.1, 0.2, 0.3]);
    }

    /// The computer's sound keeps its own number through a song, reads its
    /// ring's two sides, and comes after the interface's last input in
    /// the cycle only where it can be had.
    #[test]
    fn the_computer_is_a_stereo_choice_after_the_last_input() {
        let computer = InputChoice::from_u8(InputChoice::Computer.to_u8());
        assert!(computer.is_computer() && computer.is_pair() && computer.channels() == 2);
        assert_eq!(computer.frame(&[0.25, -0.5]), (0.25, -0.5));
        assert!(!InputChoice::ALL.contains(&computer), "the computer counted as an interface input");
        let walk = |inputs: u16, offered: bool| {
            let mut at = InputChoice::One;
            let mut seen = vec![at.to_u8()];
            loop {
                at = at.next_in_cycle(inputs, offered);
                if at == InputChoice::One {
                    return seen;
                }
                seen.push(at.to_u8());
            }
        };
        assert_eq!(walk(2, true), [0, 1, 2, 128]);
        assert_eq!(walk(4, true), [0, 1, 2, 3, 4, 5, 128]);
        assert_eq!(walk(2, false), [0, 1, 2], "offered where it can't be had");
    }

    /// A bursty source is gathered before it is read: silence until a
    /// cushion and a block are in, then the sound in order — and after
    /// running dry, gathered again rather than broken at every block.
    #[test]
    fn a_cushioned_ring_gathers_before_it_is_read() {
        let (mut tx, rx, status) = input_ring(48_000);
        let mut rx = rx.with_cushion(100);
        let mut out = [9.0f32; 2 * 64];
        let burst: Vec<f32> = (0..150).flat_map(|i| [i as f32, 0.0]).collect();
        tx.push(&burst, 2, Duration::ZERO);
        rx.pop_block(&mut out, Duration::ZERO);
        assert!(out.iter().all(|&s| s == 0.0), "read before the cushion was in");
        tx.push(&(150..200).flat_map(|i| [i as f32, 0.0]).collect::<Vec<_>>(), 2, Duration::ZERO);
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[2 * 63], 63.0, "the gathered sound came out of order");
        // 136 left: two blocks, then dry — one counted gap, then gathering.
        rx.pop_block(&mut out, Duration::ZERO);
        rx.pop_block(&mut out, Duration::ZERO);
        rx.pop_block(&mut out, Duration::ZERO);
        assert_eq!(status.underruns.load(Ordering::Relaxed), 1);
        tx.push(&[1.0; 2 * 64], 2, Duration::ZERO);
        rx.pop_block(&mut out, Duration::ZERO);
        assert!(out.iter().all(|&s| s == 0.0), "read again before the cushion was gathered");
        assert_eq!(status.underruns.load(Ordering::Relaxed), 1, "gathering counted as falling behind");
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
