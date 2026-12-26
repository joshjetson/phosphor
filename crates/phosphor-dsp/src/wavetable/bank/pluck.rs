//! PLUCK: a strike and a fall, the filter or the table closing behind it.

use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Pluck", |p| {
        let a = |field| osc_param(0, field);
        p.unison(0, 2).set(a(osc::DETUNE), 0.2);
        p.filter(Kind::Lp24).cutoff(400.0).set(filter_param(0, filt::RES), 0.25);
        p.env(0, [0.001, 0.45, 0.0, 0.35]).curves(0, 0.0, 0.6).env(1, [0.001, 0.25, 0.0, 0.2]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.55);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.15);
    }),
    ("Reso Pluck", |p| {
        p.table(0, const { index_of("Resonance") }, 0.0);
        p.cutoff(9_000.0);
        p.env(0, [0.001, 0.8, 0.0, 0.5]).env(1, [0.001, 0.6, 0.0, 0.4]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.7);
    }),
];
