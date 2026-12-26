//! PAD: slow, wide, never still.

use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

/// The LFO division a slow sweep locks to: two bars of 4/4.
const TWO_BARS: usize = 2;

pub(super) const PATCHES: &[Recipe] = &[
    ("Glass Pad", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Sine to Saw") }, 0.25).unison(0, 4);
        p.set(a(osc::DETUNE), 0.3).set(a(osc::SPREAD), 0.3).set(a(osc::WIDTH), 1.0);
        p.cutoff(6_000.0);
        p.env(0, [0.8, 2.0, 0.8, 2.5]).env(1, [1.5, 3.0, 0.4, 2.0]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.12);
        p.route(Source::Lfo1, a(osc::POS), 0.25);
        p.route(Source::Env2, a(osc::POS), 0.2);
    }),
    ("Hollow Pad", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Hollow Sweep") }, 0.2).unison(0, 3).set(a(osc::DETUNE), 0.3);
        p.switch(P_NOISE_ON, true).pick(P_NOISE_TYPE, 1, NOISE_TYPES).set(P_NOISE_LEVEL, 0.3);
        p.filter(Kind::Lp24).cutoff(3_500.0).set(filter_param(0, filt::RES), 0.15);
        p.env(0, [1.2, 2.0, 0.9, 3.0]);
        p.lfo(0, Shape::Sine, Some(TWO_BARS), Mode::Free);
        p.route(Source::Lfo1, a(osc::POS), 0.6);
    }),
    ("Dark Pad", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Saw Square") }, 0.5).unison(0, 5).set(a(osc::DETUNE), 0.4).set(a(osc::BLEND), 0.6);
        p.filter(Kind::Ladder).cutoff(700.0).set(filter_param(0, filt::RES), 0.35);
        p.env(0, [1.5, 3.0, 1.0, 3.5]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.08);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.15);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.2);
    }),
];
