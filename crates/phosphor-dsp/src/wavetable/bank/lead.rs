//! LEAD: up front, with the wheel on something worth reaching for.

use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Supersaw", |p| {
        let a = |field| osc_param(0, field);
        p.unison(0, 7).set(a(osc::DETUNE), 0.5).set(a(osc::SPREAD), 0.3).set(a(osc::BLEND), 0.8).set(a(osc::WIDTH), 1.0);
        p.cutoff(8_000.0);
        p.env(0, [0.005, 1.0, 1.0, 0.3]);
        p.route(Source::Wheel, a(osc::DETUNE), 0.3);
    }),
    ("Square Lead", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Saw Square") }, 1.0);
        p.filter(Kind::Lp24).cutoff(3_000.0).set(filter_param(0, filt::RES), 0.2);
        p.env(0, [0.003, 1.0, 1.0, 0.12]).env(1, [0.001, 0.4, 0.2, 0.3]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.25);
        // Vibrato on the wheel: a 5.5 Hz sine on the fine tune, faded in.
        p.lfo(0, Shape::Sine, None, Mode::Retrig).lfo_hz(0, 5.5).lfo_rise(0, 0.4);
        p.route(Source::Lfo1, a(osc::FINE), 0.06).via(Source::Wheel, 1.0);
        p.mono(0.08);
    }),
    ("Mono Glide", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Pulse Narrow") }, 0.4).unison(0, 3).set(a(osc::DETUNE), 0.25);
        p.cutoff(5_000.0);
        p.env(0, [0.004, 1.0, 1.0, 0.15]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 0.3);
        p.route(Source::Lfo1, a(osc::POS), 0.2);
        p.route(Source::Wheel, a(osc::POS), 0.4);
        // Gliding on every key, overlapping or not.
        p.mono(0.15).pick(P_GLIDE_MODE, 0, 2);
    }),
];
