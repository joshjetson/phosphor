//! From how high each interval reaches to the gain each sample leaves
//! with: the required gain, then a style's lane (`lane`) — and, while the
//! style changes, two lanes crossfaded.
//!
//! # Why the line holds
//!
//! The sample leaving now, `m`, entered [`DETECT_DELAY`] `+ REACH + look_max`
//! samples ago. Its required gain was written to the ring when it was
//! [`DETECT_DELAY`] samples old, and is read back `pad = look_max − look`
//! later, so every style's window lines up with the one fixed delay. The
//! window spans `look + 2·REACH + hold + 1` required gains, and the boxes
//! average its minimum over the last `look + 1` samples; working the
//! indices through, every value averaged into the gain of any sample from
//! `m − REACH` to `m + REACH + hold` covers `m`'s own required gain. So the
//! gain over the whole stretch the meter's filter reads around a peak is no
//! higher than that peak allows, and the hold keeps it so after.
//!
//! A change of style rebuilds a second lane in the new shape from the
//! ring, no higher anywhere than the first, and crossfades to it: a mix of
//! two gains that each hold the line holds it too, and the fade turns what
//! would be a step — a longer look suddenly seeing a peak sooner — into a
//! ramp.

use super::lane::{Lane, Shape};
use super::params::{look_max, DETECT_DELAY, REACH};
use super::styles::{Style, STYLES};
use super::window::GainRing;

/// Where a peak is aimed, as a share of the ceiling: 0.0017 dB under it.
///
/// The gain is held no higher than a peak allows across the whole reach of
/// the meter's filter, but it is not flat there, and a filter whose taps
/// change sign can read a gain that dips under some taps as a touch more
/// level than the peak itself. That second-order term measured at most
/// 0.0007 dB, in the fastest style, over a battery of bright noise at three
/// rates and three drives; aiming this far under lands the meter's reading
/// under the line rather than on it, which no ear can hear the cost of.
pub(super) const AIM: f32 = 1.0 - 2.0e-4;

/// How long a change of style crosses over, in seconds.
const FADE_SECONDS: f64 = 0.010;

/// The reduction, sized for one rate.
pub(super) struct Reduction {
    sample_rate: f64,
    ring: GainRing,
    lanes: [Lane; 2],
    /// The lane sounding.
    active: usize,
    /// How far the crossover to the other lane has come, while one runs.
    fading: Option<f64>,
    fade_step: f64,
    /// A change of style asked for while one was crossing over: taken up
    /// when that one lands.
    pending: Option<Shape>,
    look_max: usize,
    /// The interval before this one's required gain: a sample is shaped by
    /// the interval on either side of it.
    before: f32,
    /// Samples since the start, from a ring's depth in, so every look back
    /// lands on a written value.
    clock: u64,
}

impl Reduction {
    /// Every buffer the slowest style needs at `sample_rate`. Allocates.
    pub(super) fn new(sample_rate: f64, style: &Style) -> Self {
        let look_max = look_max(sample_rate);
        let widest = STYLES.iter().map(|s| Shape::of(s, sample_rate).window).max().unwrap_or(1);
        let ring = GainRing::new(look_max + widest + REACH + 2);
        let shape = Shape::of(style, sample_rate);
        let mut reduction = Self {
            sample_rate,
            clock: ring.depth() as u64,
            ring,
            lanes: [Lane::new(sample_rate, widest, shape), Lane::new(sample_rate, widest, shape)],
            active: 0,
            fading: None,
            fade_step: 1.0 / (FADE_SECONDS * sample_rate),
            pending: None,
            look_max,
            before: 1.0,
        };
        reduction.clear(1.0);
        reduction
    }

    /// No reduction anywhere, every past ceiling `ceiling`. A change of
    /// style under way lands at once: there is nothing to cross over from.
    pub(super) fn clear(&mut self, ceiling: f32) {
        self.ring.clear(ceiling);
        // The count starts again, so everything scheduled by it — the boxes'
        // fresh sums — falls where it does in a render that starts here.
        self.clock = self.ring.depth() as u64;
        if self.fading.take().is_some() {
            self.active = 1 - self.active;
        }
        if let Some(shape) = self.pending.take() {
            self.lanes[self.active].shape = shape;
        }
        self.lanes.iter_mut().for_each(Lane::clear);
        self.before = 1.0;
    }

    /// The style and release to work with. A new shape crosses over (see
    /// the module docs); `at_once` takes it straight away, for a session
    /// load, where there is nothing playing to cross over from.
    pub(super) fn set(&mut self, style: &Style, release_ms: f32, at_once: bool) {
        for lane in &mut self.lanes {
            lane.set_release(style, release_ms, self.sample_rate);
        }
        let shape = Shape::of(style, self.sample_rate);
        let heading = self.pending.or_else(|| self.fading.map(|_| self.lanes[1 - self.active].shape)).unwrap_or(self.lanes[self.active].shape);
        if at_once {
            self.pending = None;
            if self.fading.take().is_some() {
                self.active = 1 - self.active;
            }
            if self.lanes[self.active].shape != shape {
                self.lanes[self.active].reshape(shape, &self.ring, self.clock);
            }
        } else if shape != heading {
            if self.fading.is_some() {
                self.pending = Some(shape);
            } else {
                self.begin(shape);
            }
        }
    }

    /// Start crossing over to a lane in `shape`.
    fn begin(&mut self, shape: Shape) {
        let (active, other) = self.lanes.split_at_mut(1);
        let (from, to) = if self.active == 0 { (&active[0], &mut other[0]) } else { (&other[0], &mut active[0]) };
        to.take_over(from, shape, &self.ring, self.clock);
        self.fading = Some(0.0);
    }

    /// One interval's reach in, at the ceiling now; out, the gain for the
    /// sample leaving now.
    #[inline]
    pub(super) fn next(&mut self, reach: f32, ceiling: f32) -> f32 {
        let aim = ceiling * AIM;
        let this = if reach > aim { aim / reach } else { 1.0 };
        let required = this.min(self.before);
        self.before = this;
        self.clock += 1;
        self.ring.write(self.clock, required, ceiling);
        let g = self.lanes[self.active].next(&self.ring, self.clock);
        let Some(f) = self.fading else { return g as f32 };
        let incoming = self.lanes[1 - self.active].next(&self.ring, self.clock);
        let f = (f + self.fade_step).min(1.0);
        let mixed = f.mul_add(incoming - g, g);
        if f >= 1.0 {
            self.active = 1 - self.active;
            self.fading = None;
            if let Some(shape) = self.pending.take() {
                self.begin(shape);
            }
        } else {
            self.fading = Some(f);
        }
        mixed as f32
    }

    /// The ceiling the sample leaving now was held to: the higher of the
    /// two its required gain was worked out against. While the ceiling
    /// moves, samples already on their way keep the line they were limited
    /// to, so the belt clamps to that rather than clipping them.
    #[inline]
    pub(super) fn line_now(&self) -> f32 {
        let at = self.clock - (REACH + self.look_max) as u64;
        self.ring.ceiling(at).max(self.ring.ceiling(at - 1))
    }

    /// Samples behind the detector's input the sample leaving now is.
    pub(super) fn delay(&self) -> usize {
        DETECT_DELAY + REACH + self.look_max
    }
}
