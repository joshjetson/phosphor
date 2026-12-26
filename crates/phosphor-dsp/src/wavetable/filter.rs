//! A voice's filter: one selector of types, a drive in front, a dry/wet mix
//! and a balance after, in stereo because unison makes a voice stereo.
//!
//! The two-pole types are the crate's state-variable filter; the four-pole
//! ones are two of its sections in a row, the first resonant and the second
//! at the Butterworth partner Q, so with no resonance a 24 dB slope is
//! exactly flat to its corner. The ladder is the Juno's IR3109 model. The
//! corner is worked once a control tick and slid from sample to sample, a
//! division a sample rather than a `tan`.

use std::f64::consts::FRAC_1_SQRT_2;

use crate::filter::{Svf, SvfCoeffs};
use crate::juno::ladder::Ladder;
use crate::level::tanh_bounded;

/// The filter types, in the order of the panel's selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Lp12,
    Lp24,
    Ladder,
    Hp12,
    Hp24,
    Bp12,
    Bp24,
    Notch,
    Peak,
}

impl Kind {
    pub const ALL: [Self; 9] =
        [Self::Lp12, Self::Lp24, Self::Ladder, Self::Hp12, Self::Hp24, Self::Bp12, Self::Bp24, Self::Notch, Self::Peak];

    pub const LABELS: [&'static str; 9] = ["lp 12", "lp 24", "ladder", "hp 12", "hp 24", "bp 12", "bp 24", "notch", "peak"];

    /// Two sections in a row.
    #[must_use]
    pub const fn is_four_pole(self) -> bool {
        matches!(self, Self::Lp24 | Self::Hp24 | Self::Bp24)
    }

    /// The first section's Q with no resonance: flat for a two-pole, the
    /// fourth-order Butterworth's sharper pair for a four-pole.
    #[must_use]
    pub const fn flat_q(self) -> f64 {
        match self {
            Self::Lp24 | Self::Hp24 => BUTTERWORTH_4.1,
            _ => FRAC_1_SQRT_2,
        }
    }

    /// How a section's three outputs `(low, band, high)` mix into this
    /// type's, `k` its damping — the bandpass is the normalised one, a
    /// constant 0 dB at its centre whatever the Q.
    #[must_use]
    pub const fn mix(self, k: f64) -> (f64, f64, f64) {
        match self {
            Self::Lp12 | Self::Lp24 | Self::Ladder => (1.0, 0.0, 0.0),
            Self::Hp12 | Self::Hp24 => (0.0, 0.0, 1.0),
            Self::Bp12 | Self::Bp24 => (0.0, k, 0.0),
            Self::Notch => (1.0, 0.0, 1.0),
            Self::Peak => (1.0, 0.0, -1.0),
        }
    }
}

/// The Q of a fourth-order Butterworth's two sections: the gentle one, then
/// the sharp one.
pub const BUTTERWORTH_4: (f64, f64) = (0.541_196_100_146_197, 1.306_562_964_876_377);

/// One tick's worth of the filter, worked from the panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub kind: Kind,
    /// The prewarped corner, `tan(π·corner/fs)`.
    pub g: f64,
    /// The resonance, 0..1.
    pub resonance: f64,
    /// The drive's input gain, `None` with the drive out of the path.
    pub drive: Option<f64>,
    pub mix: f64,
    /// The balance after, −1..1.
    pub pan: f64,
}

impl Settings {
    /// The two sections' damping (1/Q): the first set by the resonance, the
    /// second — used only by the four-pole types — fixed, or for the
    /// bandpass, the first's again.
    #[must_use]
    pub fn damping(&self) -> (f64, f64) {
        let first = 1.0 / super::curves::resonance_q(self.resonance as f32, self.kind.flat_q());
        let second = match self.kind {
            Kind::Bp24 => first,
            _ => 1.0 / BUTTERWORTH_4.0,
        };
        (first, second)
    }
}

/// One channel's memory.
#[derive(Debug, Clone)]
struct Channel {
    first: Svf,
    second: Svf,
    ladder: Ladder,
}

impl Channel {
    fn new() -> Self {
        Self { first: Svf::new(), second: Svf::new(), ladder: Ladder::new() }
    }
}

/// A voice's filter: both channels' memory.
#[derive(Debug, Clone)]
pub struct Filter {
    channels: [Channel; 2],
}

impl Default for Filter {
    fn default() -> Self {
        Self { channels: [Channel::new(), Channel::new()] }
    }
}

/// The coefficients one sample runs on: slid between ticks.
#[derive(Debug, Clone, Copy)]
pub struct Coeffs {
    first: SvfCoeffs,
    second: SvfCoeffs,
    g: f64,
    k1: f64,
}

impl Coeffs {
    /// For `kind` at a corner of `g` and the dampings `(k1, k2)`: the
    /// second section's only where there is one — a division a sample.
    #[must_use]
    pub fn new(kind: Kind, g: f64, (k1, k2): (f64, f64)) -> Self {
        let first = SvfCoeffs::from_g(g, k1);
        let second = if kind.is_four_pole() { SvfCoeffs::from_g(g, k2) } else { first };
        Self { first, second, g, k1 }
    }
}

impl Filter {
    /// A new note on a silent voice: nothing left ringing from the last
    /// one, but a ladder set to self-oscillate starts already ringing, as
    /// the Juno's does.
    pub fn start(&mut self, kind: Kind, resonance: f64) {
        for channel in &mut self.channels {
            *channel = Channel::new();
            if kind == Kind::Ladder {
                channel.ladder.start(resonance);
            }
        }
    }

    /// One stereo sample through the filter.
    #[inline]
    pub fn tick(&mut self, (left, right): (f64, f64), s: &Settings, c: &Coeffs) -> (f64, f64) {
        let wet = |channel: &mut Channel, dry: f64| {
            let x = match s.drive {
                Some(gain) => tanh_bounded(dry * gain) / gain.sqrt(),
                None => dry,
            };
            let out = match s.kind {
                Kind::Ladder => channel.ladder.process(x, c.g, s.resonance),
                kind => {
                    let (low, band, high) = kind.mix(c.k1);
                    let mut y = section(&mut channel.first, x, c.first, (low, band, high));
                    if kind.is_four_pole() {
                        y = section(&mut channel.second, y, c.second, (low, band, high));
                    }
                    y
                }
            };
            dry + (out - dry) * s.mix
        };
        let (l, r) = (wet(&mut self.channels[0], left), wet(&mut self.channels[1], right));
        // A balance, not a pan: the centre is both channels whole.
        ((1.0 - s.pan).min(1.0) * l, (1.0 + s.pan).min(1.0) * r)
    }
}

/// One section, its outputs mixed.
#[inline]
fn section(svf: &mut Svf, x: f64, c: SvfCoeffs, (low, band, high): (f64, f64, f64)) -> f64 {
    let (l, b, h) = svf.tick_with(x, c);
    low * l + band * b + high * h
}

/// The corner the voice can ask for: just short of Nyquist, past which the
/// prewarp runs away.
#[must_use]
pub fn prewarped(hz: f64, sample_rate: f64) -> f64 {
    crate::juno::ladder::gain_for(hz, sample_rate)
}
