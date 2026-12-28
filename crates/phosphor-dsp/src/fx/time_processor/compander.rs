//! The compander: a 2:1 compressor before the lines and a 2:1 expander after
//! them, the law of the gain-control chip the hardware used for both.
//!
//! A bucket brigade has about 60 dB between its noise and its clip. Squeezed
//! 2:1 on the way in and stretched 2:1 on the way out, the line carries
//! twice the range in decibels, and its noise falls by as much as the
//! signal it rides under: an idle line's hiss lands near −140 dB. The
//! compressor's detector watches its own output (feedback) and the
//! expander's its own input (feedforward), as on the chip, so for a steady
//! signal the two gains are exact inverses and the round trip is unity.
//! What they disagree about is change: the compressor answers in half its
//! detector's time and the expander in the whole of it, and between them
//! sit the line and its filters. That disagreement is the breathing the
//! hardware's repeats had, and here it comes from the same place rather
//! than from an effect added on top.
//!
//! Both detectors are a full-wave rectifier into one pole, the chip's
//! averaging detector. The time constant is the manual's unknown; 10 ms is
//! the chip's own application value, and an estimate.

/// What the detector reads from a full-scale sine: its average rectified
/// level, 2/π. A full-scale sine passes the compressor at unity and reaches
/// the stages at their clip, which is how the hardware was lined up.
pub(super) const REFERENCE: f64 = std::f64::consts::FRAC_2_PI;
/// Its inverse, so the expander multiplies rather than divides.
const PER_REFERENCE: f64 = std::f64::consts::FRAC_PI_2;

/// The most the compressor will lift a quiet signal: 30 dB, reached 60 dB
/// under full scale. Past it a quieter input is no longer raised, so
/// silence and the hiss under it are never pumped up without limit. The
/// expander has no such floor, so below −60 dBFS the round trip is no
/// longer unity but a downward expansion — 2:1 below that point, which
/// takes a fading tail and the line's hiss down together rather than
/// leaving the hiss at −72 dB under nothing.
const MOST_GAIN: f64 = 31.622_776_601_683_79;

/// The detectors' time constant, in seconds.
pub(super) const DETECTOR_SECONDS: f64 = 0.010;

/// The compressor: its detector watches what it lets out.
#[derive(Clone, Copy, Default)]
pub(super) struct Compressor {
    level: f64,
}

impl Compressor {
    /// One sample. `a` is the detector's one-pole coefficient.
    #[inline]
    pub(super) fn tick(&mut self, x: f64, a: f64) -> f64 {
        let y = x * REFERENCE / self.level.max(REFERENCE / MOST_GAIN);
        self.level = a.mul_add(y.abs() - self.level, self.level);
        y
    }

    pub(super) fn flush(&mut self) {
        if self.level < super::filters::DENORMAL_FLOOR {
            self.level = 0.0;
        }
    }
}

/// The expander: its detector watches what comes in.
#[derive(Clone, Copy, Default)]
pub(super) struct Expander {
    level: f64,
}

impl Expander {
    #[inline]
    pub(super) fn tick(&mut self, x: f64, a: f64) -> f64 {
        self.level = a.mul_add(x.abs() - self.level, self.level);
        x * self.level * PER_REFERENCE
    }

    pub(super) fn flush(&mut self) {
        if self.level < super::filters::DENORMAL_FLOOR {
            self.level = 0.0;
        }
    }
}
