//! The clip stage: a soft clipper in front of the limiter, shaving the
//! first few decibels of each peak so the limiter has less to take.
//!
//! Modern loud masters do this (Ozone's soft clip, Pro-L's aggressive
//! style, a clipper into a limiter on every loud record): a clipper is
//! instant and costs a peak a little grit, a limiter is smooth and costs it
//! a little pump, and sharing the work between them is louder for less of
//! either. `clip` says how much: the bend starts that many decibels under
//! the line, and no peak is ever taken down by more than that many — the
//! clipper shaves the tops, the limiter takes the rest.
//!
//! Run at four times the rate through two linear-phase halfbands, since a
//! clip at the session's rate folds its harmonics back as inharmonic tones
//! (a 5 kHz tone clipped at 48 kHz: aliases at −11 dBc), and twice was
//! measured not enough either (−55 dBc under 20 kHz on that tone pushed
//! 12 dB over; four times: −77). Off, the input passes through a plain delay
//! as long as the filters' pairs, so the latency never moves and the two
//! ways line up: turning it on or off crossfades between them over 20 ms,
//! with nothing to comb.

use crate::glide::Smoother;
use crate::oversample::{LinearPhase, LinearPhaseWide, Oversampler};

use crate::frame_delay::FrameDelay;
use super::params::CLIP_DELAY;

/// How long turning the clipper on or off crosses over.
const BLEND_SECONDS: f64 = 0.020;
/// Frames the filters run on the input before a clipper turned on is heard:
/// enough for both histories to hold nothing but this signal.
const PRIME_FRAMES: usize = 2 * CLIP_DELAY + 2;

pub(super) struct Clip {
    /// Each channel's way to twice the rate and back, then from twice to
    /// four times and back.
    oversamplers: [Oversampler<LinearPhase>; 2],
    inner: [Oversampler<LinearPhaseWide>; 2],
    /// Each stage's second oversampled point, carried to the next one: a
    /// decimator is fed one point late so its centre lands on its input's
    /// own samples rather than half-way between them, and the stages carry
    /// exactly [`CLIP_DELAY`] samples, as their dry twin does.
    carry: [f64; 2],
    inner_carry: [f64; 2],
    dry: FrameDelay,
    /// The most the clipper takes off a peak, as a gain: 1 is no clipping.
    /// The bend starts that far under the line too.
    knee: Smoother,
    knee_a: f64,
    /// How much of the clipped way is heard, 0..1, linear so it lands.
    blend: Smoother,
    blend_step: f64,
    /// Frames still to prime before the blend may rise.
    priming: usize,
    /// Whether the filters are running.
    running: bool,
}

impl Clip {
    pub(super) fn new(sample_rate: f64, glide_a: f64) -> Self {
        Self {
            oversamplers: [Oversampler::new(), Oversampler::new()],
            inner: [Oversampler::new(), Oversampler::new()],
            carry: [0.0; 2],
            inner_carry: [0.0; 2],
            dry: FrameDelay::new(CLIP_DELAY),
            knee: Smoother { value: 1.0, target: 1.0 },
            knee_a: glide_a,
            blend: Smoother::default(),
            blend_step: 1.0 / (BLEND_SECONDS * sample_rate),
            priming: 0,
            running: false,
        }
    }

    pub(super) fn clear(&mut self) {
        self.oversamplers.iter_mut().for_each(Oversampler::clear);
        self.inner.iter_mut().for_each(Oversampler::clear);
        self.carry = [0.0; 2];
        self.inner_carry = [0.0; 2];
        self.dry.clear();
        self.priming = 0;
        self.running = self.blend.target > 0.0;
        self.blend.snap(self.blend.target);
    }

    /// The clipper's share of the peak, in dB: zero is off.
    pub(super) fn set(&mut self, clip_db: f32) {
        let on = clip_db > 0.0;
        self.blend.target = if on { 1.0 } else { 0.0 };
        if on {
            self.knee.target = f64::from(crate::meter::level_of(-clip_db));
        }
        if on && !self.running {
            self.running = true;
            self.priming = PRIME_FRAMES;
        }
    }

    /// Every glide straight to its target, for a session load.
    pub(super) fn snap(&mut self) {
        self.knee.snap(self.knee.target);
        self.blend.snap(self.blend.target);
        self.priming = 0;
    }

    /// One frame in, held back [`CLIP_DELAY`] samples and, where the clipper
    /// is on, bent under `line`.
    #[inline]
    pub(super) fn next(&mut self, x: [f32; 2], line: f32) -> [f32; 2] {
        let dry = self.dry.next(x);
        if !self.running {
            return dry;
        }
        let knee = self.knee.advance(self.knee_a);
        let wet = [0, 1].map(|c| self.clip(c, f64::from(x[c]), f64::from(line), knee));
        let blend = if self.priming > 0 {
            self.priming -= 1;
            self.blend.value
        } else {
            self.blend.advance_linear(self.blend_step)
        };
        if blend <= 0.0 && self.blend.target <= 0.0 {
            self.running = false;
            return dry;
        }
        if blend >= 1.0 {
            return wet.map(|v| v as f32);
        }
        [0, 1].map(|c| blend.mul_add(wet[c] - f64::from(dry[c]), f64::from(dry[c])) as f32)
    }

    /// One channel through the clipper at four times the rate.
    #[inline]
    fn clip(&mut self, channel: usize, x: f64, line: f64, most: f64) -> f64 {
        let (a, b) = self.oversamplers[channel].upsample(x);
        let a = self.quad(channel, a, line, most);
        let b = self.quad(channel, b, line, most);
        let late = std::mem::replace(&mut self.carry[channel], b);
        self.oversamplers[channel].downsample(late, a)
    }

    /// One point at twice the rate through the second stage: up to four
    /// times, bent, and back, fed one point late as the first stage is.
    #[inline]
    fn quad(&mut self, channel: usize, v: f64, line: f64, most: f64) -> f64 {
        let inner = &mut self.inner[channel];
        let (a, b) = inner.upsample(v);
        let bend = |u: f64| soft_clip(u, most * line, most);
        let late = std::mem::replace(&mut self.inner_carry[channel], bend(b));
        inner.downsample(late, bend(a))
    }
}

/// The curve, above `knee`: the excess over it bent by the house's
/// saturating curve, blended with the straight line `most` of the way up,
/// so it leaves the knee with no corner and never takes a peak down by more
/// than `most` (as a gain) however far over it goes. Under the knee,
/// untouched. No logarithm per sample.
#[inline]
fn soft_clip(x: f64, knee: f64, most: f64) -> f64 {
    let a = x.abs();
    if a <= knee {
        return x;
    }
    let over = a / knee;
    (knee * most.mul_add(over, (1.0 - most) * (1.0 + crate::level::tanh_bounded(over - 1.0)))).copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The curve leaves the quiet alone, leaves the knee with no corner,
    /// rises all the way, and never takes more than its most.
    #[test]
    fn the_curve_bends_without_a_corner_and_takes_no_more_than_its_most() {
        let (knee, most) = (0.5, 0.5);
        assert_eq!(soft_clip(0.3, knee, most), 0.3);
        assert_eq!(soft_clip(-0.5, knee, most), -0.5);
        let mut last = 0.0;
        for i in 0..10_000 {
            let x = 0.5 + i as f64 / 100.0;
            let y = soft_clip(x, knee, most);
            assert!(y > last && y <= x && y >= x * most, "at {x}: {y}");
            last = y;
        }
        let slope = (soft_clip(0.5 + 1e-7, knee, most) - soft_clip(0.5, knee, most)) / 1e-7;
        assert!((slope - 1.0).abs() < 1e-3, "a corner at the knee: slope {slope}");
        assert_eq!(soft_clip(0.7, knee, 1.0), 0.7, "a most of one is no clipping");
    }
}
