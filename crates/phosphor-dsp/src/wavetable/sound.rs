//! Everything one control tick works out for a voice's sound, and what the
//! voice slides across the tick from it: what the per-sample loop in
//! [`super::voice`] plays from. [`super::control`] fills it.

use super::filter::{Kind, Settings as FilterSettings, Targets};
use super::panel::{FILTERS, OSCS};
use super::route::{Mode, Road, Route};
use super::sub_noise::NoiseKind;
use super::table::read::{Band, Lanes};
use super::tick::{Fade, Ramp, Switch};
use super::unison::{Settings as Unison, Stack};
use super::warp::Warp;
use super::Context;

/// One source beside the oscillators, as a tick sets it: how present it is
/// — switched in or out under a note, it fades — its two channel gains
/// slid across the tick, and where it goes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Side {
    pub presence: Fade,
    pub left: Ramp,
    pub right: Ramp,
    pub road: Road,
}

impl Default for Side {
    fn default() -> Self {
        Self { presence: Fade::default(), left: Ramp::default(), right: Ramp::default(), road: Road::new(Route::First) }
    }
}

/// One oscillator, as a tick sets it.
#[derive(Debug, Clone, Copy)]
pub(super) struct OscSound {
    /// How present it is in the mix: switched in or out under a note, it
    /// fades.
    pub presence: Fade,
    /// Run at all: heard, or read by the other oscillator's warp.
    pub runs: bool,
    pub stack: Stack,
    pub lanes: Lanes,
    /// A swapped table fading out: the lanes it is read through and its
    /// share of the sound.
    pub old_lanes: Lanes,
    pub old_share: Ramp,
    pub position: Ramp,
    /// How far unison spread moves each voice off the position: the scale
    /// and the shift of [`super::matrix::Spread`], slid.
    pub spread_scale: Ramp,
    pub spread_shift: Ramp,
    pub level: Ramp,
    pub warp: Warp,
    pub warp_amount: Ramp,
    /// The most times faster than the note the band lets the table be
    /// read: what sync is held to.
    pub reach: f64,
    pub oversampled: bool,
    /// The warp's type, the stack's size and the oversampling in force:
    /// each changed under a note dips the oscillator out and back.
    pub switch: Switch<(Warp, usize, bool)>,
    pub road: Road,
}

/// What one filter slides across a tick toward its targets.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Slide {
    g: [Ramp; 3],
    k: [Ramp; 2],
}

impl Slide {
    /// Aim at `t` over the `samples` left in the tick, or land on it.
    pub fn aim(&mut self, t: &Targets, samples: usize, snap: bool) {
        let ramps = self.g.iter_mut().zip(t.g).chain(self.k.iter_mut().zip(t.k));
        for (ramp, target) in ramps {
            super::control::aim(ramp, target as f32, samples, snap);
        }
    }

    /// This sample's targets, every ramp moved on whichever the type reads.
    #[inline]
    pub fn next(&mut self) -> Targets {
        Targets { g: self.g.each_mut().map(|r| f64::from(r.next())), k: self.k.each_mut().map(|r| f64::from(r.next())) }
    }
}

/// One filter, as a tick sets it.
#[derive(Debug, Clone, Copy)]
pub(super) struct FilterSound {
    /// How present it is: switched in or out under a note, it crossfades
    /// between what goes in and what comes out.
    pub presence: Fade,
    /// The type and the doubled rate in force: either changed under a
    /// note crosses to what goes in and back.
    pub switch: Switch<(Kind, bool)>,
    pub settings: FilterSettings,
    pub slide: Slide,
}

/// Everything one tick works out for a voice's sound.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sound {
    pub oscs: [OscSound; OSCS],
    pub sub: Side,
    /// The sub's shape in force, dipped across like any switch.
    pub sub_frame: Switch<usize>,
    pub sub_lanes: Lanes,
    pub sub_step: u32,
    pub noise: Side,
    /// The noise's type in force.
    pub noise_kind: Switch<NoiseKind>,
    pub colour: f64,
    pub tilt: f64,
    pub clock: f64,
    pub filters: [FilterSound; FILTERS],
    pub mode: Mode,
    pub balance: Ramp,
    pub amp: Ramp,
}

impl Sound {
    /// A voice's first sound: everything at rest, the stacks and lanes for
    /// one voice of the first level, to be set by its first tick.
    pub(super) fn new(ctx: &Context<'_>) -> Self {
        let lone = Stack::new(Unison { count: 1, cents: 0.0, spread: 0.0, blend: 0.0, width: 0.0, pan: 0.0 });
        let rest = Band { level: 0, upper: 0.0 };
        let osc = |o: usize| OscSound {
            presence: Fade::default(),
            runs: false,
            stack: lone,
            lanes: Lanes::new(ctx.tables[o], rest),
            old_lanes: Lanes::new(ctx.tables[o], rest),
            old_share: Ramp::default(),
            position: Ramp::default(),
            spread_scale: Ramp::default(),
            spread_shift: Ramp::default(),
            level: Ramp::default(),
            warp: Warp::Off,
            warp_amount: Ramp::default(),
            reach: 1.0,
            oversampled: false,
            switch: Switch::new((Warp::Off, 1, false)),
            road: Road::new(Route::First),
        };
        let settings = FilterSettings {
            kind: Kind::Lp12,
            hz: 20_000.0,
            g: 1.0,
            resonance: 0.0,
            drive: None,
            mix: 1.0,
            pan: 0.0,
            gains: [0.0; 3],
            oversampled: false,
            dc_pole: ctx.dc_pole,
        };
        Self {
            oscs: std::array::from_fn(osc),
            sub: Side::default(),
            sub_frame: Switch::new(0),
            sub_lanes: Lanes::new(ctx.shapes, rest),
            sub_step: 0,
            noise: Side::default(),
            noise_kind: Switch::new(NoiseKind::White),
            colour: 0.0,
            tilt: 1.0,
            clock: 0.0,
            filters: [FilterSound { presence: Fade::default(), switch: Switch::new((Kind::Lp12, false)), settings, slide: Slide::default() }; FILTERS],
            mode: Mode::Serial,
            balance: Ramp::default(),
            amp: Ramp::default(),
        }
    }
}
