//! KEYS: played, not held — organs, electric pianos and bells of our own.

use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Organ Bars", |p| {
        p.table(0, const { index_of("Drawbars") }, 0.5).osc(0, osc::LEVEL, 1.0);
        p.env(0, [0.003, 0.1, 1.0, 0.06]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 6.0);
        p.route(Source::Lfo1, osc_param(0, osc::FINE), 0.04);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(5.0);
    }),
    ("Digital Keys", |p| {
        p.table(0, const { index_of("Pulse Narrow") }, 0.1).unison(0, 2).osc(0, osc::DETUNE, 0.1);
        p.cutoff(7_000.0);
        p.env(0, [0.001, 2.0, 0.3, 0.6]).env(1, [0.001, 0.9, 0.1, 0.5]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.45);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(3.0);
    }),
    ("FM Piano", |p| {
        p.table(0, const { index_of("FM 1:1") }, 0.15);
        p.cutoff(9_000.0);
        p.env(0, [0.001, 1.8, 0.2, 0.4]).env(1, [0.001, 0.8, 0.0, 0.4]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.4);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.3);
        p.wheel(osc_param(0, osc::POS), 0.3);
    }),
    ("Tine Keys", |p| {
        p.table(0, const { index_of("FM 3:1") }, 0.05);
        p.cutoff(10_000.0);
        p.env(0, [0.001, 2.5, 0.25, 0.5]).env(1, [0.001, 0.5, 0.0, 0.4]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.3);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.2);
        // Tremolo on the wheel: a 4.5 Hz sine on the level.
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 4.5);
        p.route(Source::Lfo1, osc_param(0, osc::LEVEL), 0.25).via(Source::Wheel, 1.0);
    }),
    ("Reed Organ", |p| {
        p.table(0, const { index_of("Reed") }, 0.5);
        p.env(0, [0.01, 0.1, 1.0, 0.08]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 5.5);
        p.route(Source::Lfo1, osc_param(0, osc::FINE), 0.05).via(Source::Wheel, 1.0);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.2);
        p.level(-4.0);
    }),
    ("Flute Organ", |p| {
        p.table(0, const { index_of("Basic Shapes") }, 1.0 / 3.0);
        p.osc_b(const { index_of("Basic Shapes") }, 0.0, 12).osc(1, osc::LEVEL, 0.4).osc(0, osc::LEVEL, 0.7);
        p.env(0, [0.02, 0.1, 1.0, 0.1]);
        p.switch(P_NOISE_ON, true).set(P_NOISE_LEVEL, 0.06);
        p.wheel(osc_param(1, osc::LEVEL), 0.4);
    }),
    ("Clav", |p| {
        p.table(0, const { index_of("Pulse Narrow") }, 0.7);
        p.filter(Kind::Lp24).cutoff(900.0).res(0.3, 0.0);
        p.env(0, [0.001, 0.6, 0.0, 0.08]).env(1, [0.001, 0.2, 0.0, 0.1]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.5);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.25);
        p.wheel(osc_param(0, osc::POS), -0.4);
        p.level(5.0);
    }),
    ("Vowel Keys", |p| {
        p.table(0, const { index_of("Vowels High") }, 0.25);
        p.cutoff(9_000.0);
        p.env(0, [0.002, 1.5, 0.3, 0.5]).env(1, [0.001, 0.7, 0.0, 0.4]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.3);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(2.0);
    }),
    ("Glass Keys", |p| {
        p.table(0, const { index_of("Glass") }, 0.3).osc(0, osc::LEVEL, 1.0);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 1.0, 0.3, 0.6]);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.3);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(6.0);
    }),
    ("Saw Keys", |p| {
        p.table(0, const { index_of("Saw Octaves") }, 0.2).osc(0, osc::LEVEL, 1.0);
        p.filter(Kind::Lp24).cutoff(2_000.0);
        p.env(0, [0.002, 1.2, 0.4, 0.4]).env(1, [0.001, 0.6, 0.1, 0.4]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.4);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(5.0);
    }),
    ("Bell Keys", |p| {
        p.table(0, const { index_of("Bell") }, 0.6);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 2.5, 0.0, 1.2]).env(1, [0.001, 1.5, 0.0, 1.0]);
        p.route(Source::Env2, osc_param(0, osc::POS), -0.6);
        p.route(Source::Velocity, osc_param(0, osc::POS), -0.2);
        p.wheel(osc_param(0, osc::POS), 0.3);
    }),
];
