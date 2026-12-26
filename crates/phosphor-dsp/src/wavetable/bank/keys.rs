//! KEYS: played, not held — an organ and an electric piano of our own.

use super::Recipe;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Organ Bars", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Drawbars") }, 0.5);
        p.env(0, [0.003, 0.1, 1.0, 0.06]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 6.0);
        p.route(Source::Lfo1, a(osc::FINE), 0.04);
        p.route(Source::Wheel, a(osc::POS), 0.4);
    }),
    ("Digital Keys", |p| {
        let a = |field| osc_param(0, field);
        p.table(0, const { index_of("Pulse Narrow") }, 0.1).unison(0, 2).set(a(osc::DETUNE), 0.1);
        p.cutoff(7_000.0);
        p.env(0, [0.001, 2.0, 0.3, 0.6]).env(1, [0.001, 0.9, 0.1, 0.5]);
        p.route(Source::Env2, a(osc::POS), 0.45);
        p.route(Source::Velocity, a(osc::POS), 0.2);
    }),
];
