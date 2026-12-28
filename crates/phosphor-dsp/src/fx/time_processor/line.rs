//! One delay path, as the hardware had two: the compressor, the anti-alias
//! filter, the bucket brigade with what its stages do to the signal and
//! the hiss they add, and the reconstruction filter.
//!
//! The expander is not here. On the hardware it sits after the two paths
//! are panned and mixed, so it expands what is heard rather than each path
//! on its own, and that is where it is here too (see the processor).

use crate::bucket::Bucket;
use crate::level::tanh_bounded;
use crate::noise::Noise;

use super::compander::{Compressor, DETECTOR_SECONDS};
use super::filters::{AntiAlias, FilterDesign, Reconstruction};

/// The history each line keeps: a power of two past the longest delay at
/// the fastest rate the processor runs at, 50 ms at 192 kHz.
pub(super) const RING: usize = 16_384;

/// The stages' gentle curve: odd order only, since the hardware's two
/// paths run in antiphase and cancel the even ones. Sized so the whole
/// processor reads the manual's typical 0.2% at 1 kHz, 2 dB under the
/// clip, through the compander.
const CUBIC: f64 = 0.0118;
/// Where the stages' swing starts to give out, and the most it can be. A
/// full-scale input reaches the stages at one, as the hardware was lined
/// up — their clip, past which nothing goes, so through the expander no
/// steady sound can come out over full scale — and the knee starts just
/// under it.
const STAGE_KNEE: f64 = 0.9;
const STAGE_CEILING: f64 = 1.0;

/// The hiss the stages add, as an RMS under a full-scale sine across the
/// audio band: the chip's own figure, 70 dB, and an estimate of this unit.
const HISS_DB: f64 = -72.0;
/// The audio band the hiss level is quoted in, so the hiss is the same at
/// every rate the processor runs at.
const HISS_BAND_HZ: f64 = 18_000.0;

/// Linear to `knee`, then bending smoothly — continuous in slope — towards
/// `ceiling`, which it never passes whatever goes in. The stages' clip and
/// the mixer's rail ahead of the line are both this.
#[inline]
pub(super) fn knee(v: f64, knee: f64, ceiling: f64) -> f64 {
    let over = v.abs() - knee;
    if over <= 0.0 {
        return v;
    }
    let room = ceiling - knee;
    (knee + room * tanh_bounded(over / room)).copysign(v)
}

/// What the stages do to each value they carry.
#[inline]
pub(super) fn stage(v: f64) -> f64 {
    knee((-CUBIC * v * v).mul_add(v, v), STAGE_KNEE, STAGE_CEILING)
}

/// What the lines share at one rate.
#[derive(Clone, Copy)]
pub(super) struct Voicing {
    pub(super) filters: FilterDesign,
    /// The detectors' one-pole coefficient.
    pub(super) detector: f64,
    /// The hiss's scale per sample of uniform noise.
    pub(super) hiss: f64,
}

impl Voicing {
    pub(super) fn new(rate: f64) -> Self {
        // A full-scale sine's RMS, then down to the hiss, then spread over
        // the whole band the rate carries; uniform noise in ±1 is 1/√3 RMS.
        let band = (0.5 * rate / HISS_BAND_HZ).sqrt();
        let rms = std::f64::consts::FRAC_1_SQRT_2 * crate::level::db_to_gain(HISS_DB) * band;
        Self {
            filters: FilterDesign::new(rate),
            detector: 1.0 - (-1.0 / (DETECTOR_SECONDS * rate)).exp(),
            hiss: rms * 3f64.sqrt(),
        }
    }
}

/// One delay path's memory.
pub(super) struct Line {
    compressor: Compressor,
    anti_alias: AntiAlias,
    bucket: Bucket,
    noise: Noise,
    seed: u32,
    reconstruction: Reconstruction,
    /// The loudest the line's input — the input and the feedback summed —
    /// has been since the panel last asked: what the headroom meter shows,
    /// metered where the hardware's was, ahead of the compressor. A steady
    /// input at one is what brings the stages to their clip.
    drive: f64,
}

impl Line {
    /// A path of `stages` at `rate`. Allocates its history, once.
    pub(super) fn new(stages: usize, rate: f64, seed: u32) -> Self {
        Self {
            compressor: Compressor::default(),
            anti_alias: AntiAlias::default(),
            bucket: Bucket::new(stages, RING, rate),
            noise: Noise::new(seed),
            seed,
            reconstruction: Reconstruction::default(),
            drive: 0.0,
        }
    }

    pub(super) fn set_rate(&mut self, rate: f64) {
        self.bucket.set_rate(rate);
    }

    /// Everything to rest, the clock steady at `delay` samples, and the
    /// hiss back at the start of its stream so a render repeats.
    pub(super) fn reset(&mut self, delay: f64) {
        self.compressor = Compressor::default();
        self.anti_alias = AntiAlias::default();
        self.bucket.reset(delay);
        self.noise = Noise::new(self.seed);
        self.reconstruction = Reconstruction::default();
    }

    pub(super) fn flush(&mut self) {
        self.compressor.flush();
        self.anti_alias.flush();
        self.reconstruction.flush();
    }

    /// One sample in, one out, at a clock set for `delay` samples. A
    /// `chained` line is the second of two in series: it is fed the first
    /// line's output, already compressed and band-limited, as the
    /// hardware's second bucket brigade was fed straight from the first.
    /// Its compressor then waits, and a route change back gives it the
    /// transit and a settling time to find the music before it is heard
    /// (see the pair's route change).
    #[inline]
    pub(super) fn tick(&mut self, x: f64, chained: bool, delay: f64, v: &Voicing) -> f64 {
        let x = if chained {
            x
        } else {
            self.drive = self.drive.max(x.abs());
            self.anti_alias.tick(self.compressor.tick(x, v.detector), &v.filters)
        };
        let held = self.bucket.tick(x, delay, stage);
        self.reconstruction.tick(self.noise.tick().mul_add(v.hiss, held), &v.filters)
    }

    /// How loud the line's input has been since the last ask, 1 being what
    /// brings the stages to their clip, and start counting again.
    pub(super) fn take_drive(&mut self) -> f64 {
        std::mem::take(&mut self.drive)
    }
}
