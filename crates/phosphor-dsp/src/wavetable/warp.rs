//! The warps: what an oscillator does to its table as it reads it.
//!
//! Most are a map of the phase — the cycle read faster here and slower
//! there — and those maps are smooth all the way round: their slope never
//! jumps, not even where the cycle starts again, because a jump in the
//! slope is a corner in the sound, whose harmonics run on past any band.
//! A smooth map only stretches the table's spectrum, by its steepest slope,
//! and the band is chosen for that stretch ([`Shaping::stretch`]), so a
//! warped table aliases no more than a plain one.
//!
//! Two warps jump on purpose — sync restarts the cycle, flip turns it over
//! — and each says where ([`Shaping::edges`]): the oscillator softens the
//! jump with the band-limited step and the corner it makes with the
//! band-limited corner, both measured off the table itself. Quantize steps
//! the phase and means to sound it. The last three take the other
//! oscillator as it was a sample before: as a phase offset (FM), or a gain
//! (AM, ring).
//!
//! The family is phaseshaping's (Kleimola, Lazzarini, Timoney and
//! Välimäki, SMC 2010); every map and bound here is our own.

use crate::reading::Reading;
use crate::turns::{cos_turns, sin_turns};

/// A warp, in the order of the panel's selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warp {
    Off,
    Sync,
    SyncWindow,
    BendUp,
    BendDown,
    BendBoth,
    PulseWidth,
    Asym,
    Mirror,
    Flip,
    Quantize,
    Fm,
    Am,
    Ring,
}

impl Warp {
    pub const ALL: [Self; 14] = [
        Self::Off,
        Self::Sync,
        Self::SyncWindow,
        Self::BendUp,
        Self::BendDown,
        Self::BendBoth,
        Self::PulseWidth,
        Self::Asym,
        Self::Mirror,
        Self::Flip,
        Self::Quantize,
        Self::Fm,
        Self::Am,
        Self::Ring,
    ];

    const LABELS: [&'static str; 11] = [
        "off", "sync", "sync window", "bend +", "bend -", "bend +/-", "pulse width", "asym", "mirror", "flip", "quantize",
    ];

    /// The selector's word on oscillator `osc` (0 is A): the three that
    /// read the other oscillator name it.
    #[must_use]
    pub fn label(self, osc: usize) -> &'static str {
        const FROM_B: [&str; 3] = ["fm from b", "am from b", "ring from b"];
        const FROM_A: [&str; 3] = ["fm from a", "am from a", "ring from a"];
        let at = self as usize;
        match at.checked_sub(Self::LABELS.len()) {
            None => Self::LABELS[at],
            Some(other) if osc == 0 => FROM_B[other],
            Some(other) => FROM_A[other],
        }
    }

    /// Whether it reads the other oscillator.
    #[must_use]
    pub const fn uses_other(self) -> bool {
        matches!(self, Self::Fm | Self::Am | Self::Ring)
    }

    /// Whether `auto` oversampling runs it at twice the rate: every warp.
    ///
    /// Measured on held notes (`tests::warps`), each makes something a band
    /// cannot hold somewhere on the keyboard — sync's restart and flip's
    /// turn everywhere, the smooth maps' farthest sidebands in the top
    /// octaves — and twice the rate takes it away. Chosen by the warp and
    /// never by its amount, so a sweep up from nothing does not change the
    /// rate under a held note.
    #[must_use]
    pub const fn wants_oversampling(self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// An oscillator's oversampling switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hq {
    Auto,
    On,
    Off,
}

impl Hq {
    pub const ALL: [Self; 3] = [Self::Auto, Self::On, Self::Off];
    pub const LABELS: [&'static str; 3] = ["auto", "on", "off"];

    /// Whether an oscillator on `warp` runs at twice the rate.
    #[must_use]
    pub const fn oversampled(self, warp: Warp) -> bool {
        match self {
            Self::Auto => warp.wants_oversampling(),
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// How many times a cycle sync reads its table at the amount's top.
pub const SYNC_MAX: f64 = 16.0;
/// How far a bend moves the slope from one: it runs from `1 − BEND_MAX`
/// to `1 + BEND_MAX` times the note, always forward.
const BEND_MAX: f64 = 0.9;
/// The narrowest share of the cycle a full pulse width reads the table in.
const NARROWEST: f64 = 0.05;
/// How much of the pulse width's travel its ends take to round off: from
/// there on the read slows to nothing at both ends of the pulse.
const PULSE_ROUNDING: f64 = 0.1;
/// Quantize's steps at no amount and at the top, as powers of two.
const QUANTIZE_STEPS: (f64, f64) = (8.0, 1.0);
/// The phase offset, in cycles, FM swings by at the top on a full-scale
/// modulator.
pub const FM_DEPTH: f64 = 1.0;

/// A warp at an amount, worked out once a sample for every unison voice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shaping {
    pub warp: Warp,
    /// The amount, 0..1.
    pub amount: f64,
    /// What the amount works out to for this warp: a ratio, a bend, a
    /// width, a point in the cycle, a step count or a depth.
    k: f64,
    /// The pulse width's rounding, 0..1.
    round: f64,
}

/// Where the table is read for one point of the cycle, what the point is
/// multiplied by, and how fast the read moves there (cycles of the table a
/// cycle of the note).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Read {
    pub phase: f64,
    pub gain: f64,
    pub rate: f64,
}

/// A jump the warp makes: where in the cycle (0..1), and the reads either
/// side of it, whose difference is its height and whose slopes' difference
/// its corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub at: f64,
    pub before: Read,
    pub after: Read,
}

impl Shaping {
    /// `warp` at `amount`, sync held to `reach` — the most times faster
    /// than the note the band lets the table be read, past which even the
    /// table's fundamental would fold.
    #[must_use]
    pub fn new(warp: Warp, amount: f64, reach: f64) -> Self {
        let a = amount.clamp(0.0, 1.0);
        let k = match warp {
            Warp::Sync | Warp::SyncWindow => (1.0 + (SYNC_MAX - 1.0) * a).min(reach.max(1.0)),
            Warp::BendUp | Warp::BendDown | Warp::BendBoth | Warp::Asym => BEND_MAX * a,
            Warp::PulseWidth => 1.0 - (1.0 - NARROWEST) * a,
            Warp::Flip => 1.0 - a,
            Warp::Quantize => (QUANTIZE_STEPS.0 + (QUANTIZE_STEPS.1 - QUANTIZE_STEPS.0) * a).exp2().round(),
            Warp::Fm => FM_DEPTH * a,
            Warp::Off | Warp::Mirror | Warp::Am | Warp::Ring => a,
        };
        let round = if warp == Warp::PulseWidth { ((1.0 - k) / PULSE_ROUNDING).min(1.0) } else { 0.0 };
        Self { warp, amount: a, k, round }
    }

    /// Whether it leaves the table as it is: the plain read.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        match self.warp {
            Warp::Off => true,
            Warp::Quantize => false,
            _ => self.amount == 0.0,
        }
    }

    /// What the amount knob reads on this warp, where it says more than a
    /// percentage: sync's ratio, the pulse's width, quantize's steps — and
    /// nothing at all with the warp off.
    #[must_use]
    pub fn reading(&self) -> Option<Reading> {
        match self.warp {
            Warp::Off => Some(Reading::Off),
            Warp::Sync | Warp::SyncWindow => Some(Reading::Times(self.k)),
            Warp::PulseWidth => Some(Reading::Share(self.k)),
            Warp::Quantize => Some(Reading::Steps(self.k as usize)),
            _ => None,
        }
    }

    /// How many times faster than the note the map ever reads the table —
    /// the factor the band is chosen for. `hz` is the oscillator's pitch
    /// and `other_hz` the other oscillator's, which FM and the products
    /// spread the spectrum by.
    #[must_use]
    pub fn stretch(&self, hz: f64, other_hz: f64) -> f64 {
        let k = self.k;
        let by_other = other_hz / hz.max(1.0e-9);
        match self.warp {
            _ if self.is_plain() => 1.0,
            Warp::Sync | Warp::SyncWindow => k,
            Warp::BendUp | Warp::BendDown | Warp::BendBoth | Warp::Asym => 1.0 + k,
            Warp::PulseWidth => (1.0 + self.round) / k,
            // The mirrored read's steepest is π: half the cosine's swing,
            // a whole turn a cycle.
            Warp::Mirror => std::f64::consts::PI,
            Warp::Flip | Warp::Quantize | Warp::Off => 1.0,
            // Carson's rule: the deviation, `2π·depth` times the
            // modulator's pitch, and the modulator's pitch past it.
            Warp::Fm => 1.0 + (std::f64::consts::TAU * k + 1.0) * by_other,
            // Sum tones reach the modulator's pitch further up.
            Warp::Am | Warp::Ring => 1.0 + self.amount * by_other,
        }
    }

    /// Where the table is read at cycle position `t` (0..1), and the gain.
    /// `other` is the other oscillator's last sample, for the last three.
    #[inline]
    #[must_use]
    pub fn read(&self, t: f64, other: f64) -> Read {
        let k = self.k;
        let at = |phase: f64, rate: f64| Read { phase, gain: 1.0, rate };
        match self.warp {
            Warp::Off | Warp::Mirror | Warp::Am | Warp::Ring => at(t, 1.0),
            Warp::Sync => at((t * k).fract(), k),
            Warp::SyncWindow => {
                // A smooth window, nothing at the restart and flat there,
                // so the restart needs no softening.
                let w = 4.0 * t * (1.0 - t);
                Read { phase: (t * k).fract(), gain: w * w, rate: k }
            }
            // The slope swings about one by `k`: fast where the cycle
            // starts (+), fast in its middle (−), twice a cycle (±), or
            // fast through its first half (asym).
            Warp::BendUp => at(t + k * sin_turns(t) / std::f64::consts::TAU, 1.0 + k * cos_turns(t)),
            Warp::BendDown => at(t - k * sin_turns(t) / std::f64::consts::TAU, 1.0 - k * cos_turns(t)),
            Warp::BendBoth => at(t + k * sin_turns(2.0 * t) / (2.0 * std::f64::consts::TAU), 1.0 + k * cos_turns(2.0 * t)),
            Warp::Asym => at(t + k * (1.0 - cos_turns(t)) / std::f64::consts::TAU, 1.0 + k * sin_turns(t)),
            // The whole cycle in the first `k` of the period, its ends
            // rounded so the read slows to nothing into them, then its
            // first point held: the cycle ends where it began.
            Warp::PulseWidth if t < k => {
                let x = t / k;
                let r = self.round;
                at(x - r * sin_turns(x) / std::f64::consts::TAU, (1.0 - r * cos_turns(x)) / k)
            }
            Warp::PulseWidth => at(0.0, 0.0),
            Warp::Flip => Read { phase: t, gain: if t < k { 1.0 } else { -1.0 }, rate: 1.0 },
            Warp::Quantize => at((t * k).floor() / k, 0.0),
            Warp::Fm => at((t + k * other).rem_euclid(1.0), 1.0),
        }
    }

    /// The mirrored read's second phase and its share: the cycle forward
    /// and back again, turning smoothly at each end, mixed in by the
    /// amount.
    #[inline]
    #[must_use]
    pub fn mirrored(&self, t: f64) -> Option<(f64, f64)> {
        (self.warp == Warp::Mirror).then(|| (0.5 - 0.5 * cos_turns(t), self.amount))
    }

    /// The gain the products put on the read, from the other oscillator's
    /// last sample.
    #[inline]
    #[must_use]
    pub fn product(&self, other: f64) -> f64 {
        let a = self.amount;
        match self.warp {
            Warp::Am => 1.0 - a + a * (0.5 + 0.5 * other),
            Warp::Ring => 1.0 - a + a * other,
            _ => 1.0,
        }
    }

    /// The jumps the warp makes in a cycle, at most two.
    #[must_use]
    pub fn edges(&self) -> [Option<Edge>; 2] {
        let k = self.k;
        let read = |phase: f64, gain: f64, rate: f64| Read { phase, gain, rate };
        match self.warp {
            // The restart: from the end of the last read back to the start.
            Warp::Sync if !self.is_plain() => [Some(Edge { at: 0.0, before: read(k.fract(), 1.0, k), after: read(0.0, 1.0, k) }), None],
            // The turn, and the turn back at the cycle's start.
            Warp::Flip if !self.is_plain() => [
                Some(Edge { at: k, before: read(k, 1.0, 1.0), after: read(k, -1.0, 1.0) }),
                Some(Edge { at: 0.0, before: read(0.0, -1.0, 1.0), after: read(0.0, 1.0, 1.0) }),
            ],
            _ => [None, None],
        }
    }
}
