//! A voice's filter: one selector of types, a drive in front, a dry/wet mix
//! and a balance after, in stereo because unison makes a voice stereo.
//!
//! The two-pole types are the crate's state-variable filter; the four-pole
//! ones are two of its sections in a row, the first resonant and the second
//! at the Butterworth partner Q, so with no resonance a 24 dB slope is
//! exactly flat to its corner. The ladder is the Juno's IR3109 model; the
//! combs and the formant filter are this instrument's own ([`super::comb`],
//! [`super::formant`]). Whatever the type, a tick works out the same five
//! numbers ([`Targets`]) and the voice slides them from sample to sample,
//! so the per-sample cost is a division or three rather than a `tan`.

use std::f64::consts::FRAC_1_SQRT_2;

use super::comb::{Comb, FEEDBACK_MAX};
use super::formant;
use crate::filter::{Svf, SvfCoeffs};
use crate::dc_block::DcBlock;
use crate::juno::ladder::Ladder;
use crate::level::tanh_bounded;
use crate::oversample::Oversampler;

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
    CombPlus,
    CombMinus,
    Formant,
}

impl Kind {
    pub const ALL: [Self; 12] = [
        Self::Lp12,
        Self::Lp24,
        Self::Ladder,
        Self::Hp12,
        Self::Hp24,
        Self::Bp12,
        Self::Bp24,
        Self::Notch,
        Self::Peak,
        Self::CombPlus,
        Self::CombMinus,
        Self::Formant,
    ];

    pub const LABELS: [&'static str; 12] =
        ["lp 12", "lp 24", "ladder", "hp 12", "hp 24", "bp 12", "bp 24", "notch", "peak", "comb +", "comb -", "formant"];

    /// Two sections in a row.
    #[must_use]
    pub const fn is_four_pole(self) -> bool {
        matches!(self, Self::Lp24 | Self::Hp24 | Self::Bp24)
    }

    /// A comb, either way round.
    #[must_use]
    pub const fn is_comb(self) -> bool {
        matches!(self, Self::CombPlus | Self::CombMinus)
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
    /// constant 0 dB at its centre whatever the Q, as are the formant's
    /// bands.
    #[must_use]
    pub const fn mix(self, k: f64) -> (f64, f64, f64) {
        match self {
            Self::Lp12 | Self::Lp24 | Self::Ladder => (1.0, 0.0, 0.0),
            Self::Hp12 | Self::Hp24 => (0.0, 0.0, 1.0),
            Self::Bp12 | Self::Bp24 | Self::Formant => (0.0, k, 0.0),
            Self::Notch => (1.0, 0.0, 1.0),
            Self::Peak => (1.0, 0.0, -1.0),
            Self::CombPlus | Self::CombMinus => (0.0, 0.0, 0.0),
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
    /// The corner, key tracking applied, in hertz: a comb's pitch; on the
    /// formant filter, where along the vowels it sits.
    pub hz: f64,
    /// The prewarped corner, `tan(π·corner/fs)`.
    pub g: f64,
    /// The resonance, 0..1.
    pub resonance: f64,
    /// The drive's input gain, `None` with the drive out of the path.
    pub drive: Option<f64>,
    pub mix: f64,
    /// The balance after, −1..1.
    pub pan: f64,
    /// The formant filter's three band levels at its vowel (see
    /// [`Settings::formant_gains`]); nothing for the other types.
    pub gains: [f64; 3],
    /// Run at twice the rate ([`Settings::folds`]), its corners and the
    /// comb's delay worked for that rate — and coupled out through a DC
    /// blocker of pole `dc_pole`, as a bent wave can carry an offset.
    pub oversampled: bool,
    pub dc_pole: f64,
}

/// What the voice slides from sample to sample: up to three corners and
/// two dampings — a comb's delay in samples and its feedback in their
/// place, the formant's three bands and their shared damping.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Targets {
    pub g: [f64; 3],
    pub k: [f64; 2],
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

    /// Whether a filter of `kind`, with a `drive` in front of it, bends what
    /// passes — the ladder's curves in its loop, the drive's before it — and
    /// so makes harmonics without end, which at the session's rate would
    /// fold back as tones the note does not have (measured on a held C6:
    /// a driven filter at -51 dB, the ladder at -76, against -101 and -120
    /// at twice the rate). Such a filter runs at twice the rate, through
    /// the crate's halfband; and since a bent wave that is not symmetric
    /// carries an offset, it is coupled out through the DC blocker.
    #[must_use]
    pub fn folds(kind: Kind, drive: Option<f64>) -> bool {
        kind == Kind::Ladder || drive.is_some()
    }

    /// The formant filter's band levels at the vowel `hz` puts it on — a
    /// tick's work, not a sample's; nothing for the other types.
    #[must_use]
    pub fn formant_gains(kind: Kind, hz: f64) -> [f64; 3] {
        if kind == Kind::Formant {
            formant::bands(formant_morph(hz)).map(|(_, gain)| gain)
        } else {
            [0.0; 3]
        }
    }

    /// The numbers a tick aims the filter at, at `sample_rate`, `damping`
    /// being [`Settings::damping`] — passed in so a tick can remember it,
    /// the corner moving every tick under an envelope and the resonance
    /// hardly ever.
    #[must_use]
    pub fn targets(&self, sample_rate: f64, damping: (f64, f64)) -> Targets {
        match self.kind {
            Kind::CombPlus | Kind::CombMinus => {
                let feedback = FEEDBACK_MAX * self.resonance.clamp(0.0, 1.0);
                let sign = if self.kind == Kind::CombPlus { 1.0 } else { -1.0 };
                Targets { g: [sample_rate / self.hz.max(1.0), 0.0, 0.0], k: [sign * feedback, 0.0] }
            }
            Kind::Formant => {
                let bands = formant::bands(formant_morph(self.hz));
                Targets { g: bands.map(|(hz, _)| prewarped(hz, sample_rate)), k: [formant::damping(self.resonance), 0.0] }
            }
            _ => Targets { g: [self.g, 0.0, 0.0], k: [damping.0, damping.1] },
        }
    }
}

/// Where along the vowels a corner of `hz` puts the formant filter: the
/// cutoff knob's travel, A at its bottom and U at its top, so key tracking
/// and every sweep of the cutoff move the vowel.
#[must_use]
pub fn formant_morph(hz: f64) -> f64 {
    f64::from(super::curves::cutoff_knob(hz)) * formant::MORPH_SPAN
}

/// One channel's memory, and its halfband for when the filter runs at twice
/// the rate.
#[derive(Debug, Clone)]
struct Channel {
    first: Svf,
    second: Svf,
    third: Svf,
    ladder: Ladder,
    comb: Comb,
    twice: Oversampler,
    coupling: DcBlock,
}

impl Channel {
    fn new() -> Self {
        Self {
            first: Svf::new(),
            second: Svf::new(),
            third: Svf::new(),
            ladder: Ladder::new(),
            comb: Comb::default(),
            twice: Oversampler::new(),
            coupling: DcBlock::new(),
        }
    }

    /// Silent again, the comb's line kept at its size.
    fn clear(&mut self) {
        let comb = std::mem::take(&mut self.comb);
        *self = Self { comb, ..Self::new() };
        self.comb.clear();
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
    sections: [SvfCoeffs; 3],
    g: f64,
    k1: f64,
}

impl Coeffs {
    /// For `kind` at the slid targets `t`: only the sections the type runs
    /// are worked — a division apiece.
    #[must_use]
    pub fn new(kind: Kind, t: &Targets) -> Self {
        let (g, k1) = (t.g[0], t.k[0]);
        let first = if kind.is_comb() { SvfCoeffs::from_g(0.0, 1.0) } else { SvfCoeffs::from_g(g, k1) };
        let sections = match kind {
            k if k.is_four_pole() => [first, SvfCoeffs::from_g(g, t.k[1]), first],
            Kind::Formant => [first, SvfCoeffs::from_g(t.g[1], k1), SvfCoeffs::from_g(t.g[2], k1)],
            _ => [first; 3],
        };
        Self { sections, g, k1 }
    }
}

impl Filter {
    /// Room for the comb at `sample_rate`, run at twice it when driven:
    /// where the instrument is started.
    pub fn prepare(&mut self, sample_rate: f64) {
        self.channels.iter_mut().for_each(|c| c.comb.prepare(2.0 * sample_rate));
    }

    /// A new note on a silent voice: nothing left ringing from the last
    /// one, but a ladder set to self-oscillate starts already ringing, as
    /// the Juno's does.
    pub fn start(&mut self, kind: Kind, resonance: f64) {
        for channel in &mut self.channels {
            channel.clear();
            if kind == Kind::Ladder {
                channel.ladder.start(resonance);
            }
        }
    }

    /// One stereo sample through the filter.
    #[inline]
    pub fn tick(&mut self, (left, right): (f64, f64), s: &Settings, c: &Coeffs) -> (f64, f64) {
        let [l_channel, r_channel] = &mut self.channels;
        let (l, r) = (l_channel.wet(left, s, c), r_channel.wet(right, s, c));
        // A balance, not a pan: the centre is both channels whole.
        ((1.0 - s.pan).min(1.0) * l, (1.0 + s.pan).min(1.0) * r)
    }
}

impl Channel {
    /// One sample of this channel — at twice the rate when the filter bends
    /// what passes, the dry sample taken up and the mix brought down
    /// together, so dry and wet keep the halfband's delay alike.
    #[inline]
    fn wet(&mut self, dry: f64, s: &Settings, c: &Coeffs) -> f64 {
        if !s.oversampled {
            return self.at_rate(dry, s, c);
        }
        let (first, second) = self.twice.upsample(dry);
        let (a, b) = (self.at_rate(first, s, c), self.at_rate(second, s, c));
        let out = self.twice.downsample(a, b);
        self.coupling.tick(out, s.dc_pole)
    }

    /// One sample at the rate the filter runs at: the drive, the type, the
    /// mix.
    #[inline]
    fn at_rate(&mut self, dry: f64, s: &Settings, c: &Coeffs) -> f64 {
        let x = match s.drive {
            Some(gain) => tanh_bounded(dry * gain) / gain.sqrt(),
            None => dry,
        };
        let out = match s.kind {
            Kind::Ladder => self.ladder.process(x, c.g, s.resonance),
            Kind::CombPlus | Kind::CombMinus => self.comb.tick(x, c.g, c.k1),
            Kind::Formant => {
                let mix = s.kind.mix(c.k1);
                s.gains[0] * section(&mut self.first, x, c.sections[0], mix)
                    + s.gains[1] * section(&mut self.second, x, c.sections[1], mix)
                    + s.gains[2] * section(&mut self.third, x, c.sections[2], mix)
            }
            kind => {
                let mix = kind.mix(c.k1);
                let mut y = section(&mut self.first, x, c.sections[0], mix);
                if kind.is_four_pole() {
                    y = section(&mut self.second, y, c.sections[1], mix);
                }
                y
            }
        };
        dry + (out - dry) * s.mix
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
