//! BASS: low, mono, moving.

use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

/// The LFO division a patch locks to: an eighth note.
const EIGHTH: usize = 11;

pub(super) const PATCHES: &[Recipe] = &[
    ("Reese", |p| {
        let a = |field| osc_param(0, field);
        p.unison(0, 2).set(a(osc::DETUNE), 0.4).set(a(osc::WIDTH), 0.5);
        p.switch(P_SUB_ON, true).set(P_SUB_LEVEL, 0.6);
        p.filter(Kind::Lp24).cutoff(650.0).set(filter_param(0, filt::RES), 0.2);
        p.env(0, [0.005, 1.0, 1.0, 0.08]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.15);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.1);
        p.mono(0.04);
    }),
    ("Sub Bass", |p| {
        p.table(0, const { index_of("Basic Shapes") }, 0.0);
        p.switch(P_SUB_ON, true).set(P_SUB_LEVEL, 0.6);
        p.cutoff(2_000.0);
        p.env(0, [0.002, 1.0, 1.0, 0.06]);
        p.mono(0.03);
    }),
    ("Growl", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Sine Fold") }, 0.3).unison(0, 3).set(a(osc::DETUNE), 0.2);
        p.filter(Kind::Lp24).cutoff(1_200.0).set(filter_param(0, filt::RES), 0.3).set(filter_param(0, filt::DRIVE), 0.4);
        p.env(0, [0.003, 1.0, 1.0, 0.1]).env(1, [0.002, 0.35, 0.2, 0.2]);
        p.lfo(0, Shape::Triangle, Some(EIGHTH), Mode::Retrig);
        p.route(Source::Lfo1, a(osc::POS), 0.4);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.3);
        p.route(Source::Wheel, a(osc::POS), 0.3);
        p.mono(0.02);
    }),
    ("Wobble", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Saw Square") }, 0.2).unison(0, 2).set(a(osc::DETUNE), 0.25);
        p.switch(P_SUB_ON, true).pick(P_SUB_SHAPE, 3, SUB_SHAPES).set(P_SUB_LEVEL, 0.5);
        p.filter(Kind::Lp24).cutoff(200.0).set(filter_param(0, filt::RES), 0.45);
        p.env(0, [0.003, 1.0, 1.0, 0.1]);
        p.lfo(0, Shape::Sine, Some(EIGHTH), Mode::Retrig);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.55);
        p.route(Source::Wheel, filter_param(0, filt::RES), 0.2);
        p.mono(0.02);
    }),
];
