//! One style's way from the required gains to a gain: the window's
//! minimum, the release, and the two boxes.

use super::params::{look_max, seconds_to_samples, REACH};
use super::release::Release;
use super::smooth::{split, BoxAverage};
use super::styles::Style;
use super::window::GainRing;
use crate::min_deque::MinDeque;

/// The backing-off every gain under one gets, so that the rounding of a
/// division and a multiply cannot land a sample a hair over the line (the
/// safety limiter's idea, with room for one more step).
const BACKOFF: f64 = 1.0 - 4.0 * f32::EPSILON as f64;

/// A style's window, in samples at the session's rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape {
    pub(super) look: usize,
    hold: usize,
    /// Samples the required gains wait before the window reads them, so a
    /// shorter look lines up with the fixed delay.
    pub(super) pad: usize,
    pub(super) window: usize,
}

impl Shape {
    pub(super) fn of(style: &Style, sample_rate: f64) -> Self {
        let most = look_max(sample_rate);
        let look = seconds_to_samples(f64::from(style.look_ms) / 1000.0, sample_rate).min(most);
        let hold = (f64::from(style.hold_ms) / 1000.0 * sample_rate).round() as usize;
        Self { look, hold, pad: most - look, window: look + 2 * REACH + hold + 1 }
    }
}

pub(super) struct Lane {
    deque: MinDeque,
    release: Release,
    boxes: [BoxAverage; 2],
    /// The release's last `look_max + 1` gains, written round at the clock,
    /// for a change of style to rebuild the boxes from.
    past: Box<[f64]>,
    /// Scratch for that rebuild: the new window's minima, then the first
    /// box's averages.
    scratch: [Box<[f64]>; 2],
    pub(super) shape: Shape,
}

impl Lane {
    /// Room for any style's window at `sample_rate`. Allocates.
    pub(super) fn new(sample_rate: f64, widest: usize, shape: Shape) -> Self {
        let most = look_max(sample_rate);
        let mut lane = Self {
            deque: MinDeque::new(widest),
            release: Release::new(),
            boxes: [BoxAverage::new(most + 1), BoxAverage::new(most + 1)],
            past: vec![1.0; (most + 1).next_power_of_two()].into_boxed_slice(),
            scratch: [vec![1.0; most + 1].into_boxed_slice(), vec![1.0; most + 1].into_boxed_slice()],
            shape,
        };
        lane.clear();
        lane
    }

    /// No reduction anywhere.
    pub(super) fn clear(&mut self) {
        self.deque.clear();
        self.release.clear();
        self.past.fill(1.0);
        let (first, second) = split(self.shape.look + 1);
        self.boxes[0].clear(first);
        self.boxes[1].clear(second);
    }

    pub(super) fn set_release(&mut self, style: &Style, release_ms: f32, sample_rate: f64) {
        self.release.set(style.recovery, release_ms, sample_rate);
    }

    /// Become `shape`, starting from `from`'s release and recent gains, as
    /// though this lane had been working in the new shape all along — but
    /// never higher than `from` was, so the change lets no peak through.
    /// Built from the gains already in the ring, in one bounded pass: at
    /// most the widest window plus the longest look-ahead, once.
    pub(super) fn take_over(&mut self, from: &Lane, shape: Shape, ring: &GainRing, now: u64) {
        self.release = from.release;
        self.past.copy_from_slice(&from.past);
        self.reshape(shape, ring, now);
    }

    /// Become `shape` in place: rebuild the window from the ring, lower the
    /// release's recent gains to what it allows, and refill the boxes.
    pub(super) fn reshape(&mut self, shape: Shape, ring: &GainRing, now: u64) {
        let Shape { look, pad, window, .. } = shape;
        // The new window's minimum at each of the last `look + 1` samples.
        let first = now - (look + pad + window - 1) as u64;
        let recorded = now - (look + pad) as u64;
        self.deque.clear();
        for index in first..=now - pad as u64 {
            self.deque.push(index, ring.gain(index), (index + 1).saturating_sub(window as u64));
            if index >= recorded {
                self.scratch[0][(index - recorded) as usize] = f64::from(self.deque.min());
            }
        }
        // The release's gains no higher than the new window allows, written
        // back so the next change starts from them.
        let mask = self.past.len() - 1;
        for k in 0..=look {
            let at = (now - (look - k) as u64) as usize & mask;
            let lowered = self.past[at].min(self.scratch[0][k]);
            self.past[at] = lowered;
            self.scratch[0][k] = lowered;
        }
        self.release.cap(self.scratch[0][look]);
        // The boxes as they would stand had they seen those gains.
        let (n1, n2) = split(look + 1);
        let [gains, averages] = &mut self.scratch;
        let history = &gains[..=look];
        // The first box's average at each of the last `n2` samples, slid
        // along one sample at a time: a sum kept, not re-added, so the whole
        // rebuild is linear in the look-ahead.
        let mut sum: f64 = history[..n1].iter().sum();
        for (k, slot) in averages[..n2].iter_mut().enumerate() {
            if k > 0 {
                sum += history[n1 - 1 + k] - history[k - 1];
            }
            *slot = sum / n1 as f64;
        }
        self.boxes[0].fill(n1, history);
        self.boxes[1].fill(n2, &averages[..n2]);
        self.shape = shape;
    }

    /// The gain for the sample leaving now, the ring's newest entry being
    /// `now`.
    #[inline]
    pub(super) fn next(&mut self, ring: &GainRing, now: u64) -> f64 {
        let index = now - self.shape.pad as u64;
        let oldest = (index + 1).saturating_sub(self.shape.window as u64);
        self.deque.push(index, ring.gain(index), oldest);
        let e = self.release.next(f64::from(self.deque.min()));
        let mask = self.past.len() - 1;
        self.past[now as usize & mask] = e;
        let first = self.boxes[0].next(e, now);
        let g = self.boxes[1].next(first, now);
        if g >= 1.0 { 1.0 } else { g * BACKOFF }
    }
}
