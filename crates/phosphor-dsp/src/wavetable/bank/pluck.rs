//! PLUCK: a strike and a fall, the filter or the table closing behind it.

use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Pluck", |p| {
        p.unison(0, 2).osc(0, osc::DETUNE, 0.2);
        p.filter(Kind::Lp24).cutoff(400.0).res(0.25, 0.0);
        p.env(0, [0.001, 0.45, 0.0, 0.35]).curves(0, 0.0, 0.6).env(1, [0.001, 0.25, 0.0, 0.2]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.55);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.15);
        p.wheel(filter_param(0, filt::RES), 0.3);
        p.level(4.0);
    }),
    ("Reso Pluck", |p| {
        p.table(0, const { index_of("Resonance") }, 0.0);
        p.cutoff(9_000.0);
        p.env(0, [0.001, 0.8, 0.0, 0.5]).env(1, [0.001, 0.6, 0.0, 0.4]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.7);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(4.0);
    }),
    ("String Pluck", |p| {
        p.table(0, const { index_of("Pluck Decay") }, 1.0);
        p.cutoff(10_000.0);
        p.env(0, [0.001, 1.2, 0.0, 0.6]).curves(0, 0.0, 0.5).env(1, [0.001, 1.0, 0.0, 0.6]);
        // Struck bright (the table's start) and dulling as it rings.
        p.route(Source::Env2, osc_param(0, osc::POS), -0.9);
        p.route(Source::Velocity, osc_param(0, osc::POS), -0.2);
        p.wheel(filter_param(0, filt::CUTOFF), -0.4);
    }),
    ("Bell Pluck", |p| {
        p.table(0, const { index_of("Bell") }, 0.8);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 1.5, 0.0, 0.8]).env(1, [0.001, 1.2, 0.0, 0.8]);
        p.route(Source::Env2, osc_param(0, osc::POS), -0.8);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(5.0);
    }),
    ("FM Pluck", |p| {
        p.table(0, const { index_of("FM 2:1") }, 0.0);
        p.cutoff(10_000.0);
        p.env(0, [0.001, 0.6, 0.0, 0.4]).env(1, [0.001, 0.35, 0.0, 0.3]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.6);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.3);
    }),
    ("Glass Pluck", |p| {
        p.table(0, const { index_of("Glass") }, 0.2).osc(0, osc::LEVEL, 1.0);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 1.4, 0.0, 0.7]).env(1, [0.001, 0.6, 0.0, 0.4]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.6);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(6.0);
    }),
    ("Sync Pluck", |p| {
        p.table(0, const { index_of("Sync Square") }, 0.0);
        p.filter(Kind::Lp12).cutoff(8_000.0);
        p.env(0, [0.001, 0.5, 0.0, 0.3]).env(1, [0.001, 0.3, 0.0, 0.2]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.7);
        p.wheel(osc_param(0, osc::POS), 0.3);
    }),
    ("Wood Pluck", |p| {
        p.table(0, const { index_of("Odd to Even") }, 0.1);
        p.filter(Kind::Lp12).cutoff(600.0);
        p.env(0, [0.001, 0.3, 0.0, 0.25]).curves(0, 0.0, 0.7).env(1, [0.001, 0.12, 0.0, 0.1]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.5);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.5);
        p.level(4.0);
    }),
    ("Harp", |p| {
        p.table(0, const { index_of("Soft Saw") }, 0.3).unison(0, 2).osc(0, osc::DETUNE, 0.12);
        p.filter(Kind::Lp12).cutoff(1_500.0);
        p.env(0, [0.001, 1.6, 0.0, 1.0]).curves(0, 0.0, 0.5).env(1, [0.001, 0.8, 0.0, 0.6]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.4);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.15);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
    }),
    ("Hash Pluck", |p| {
        p.table(0, const { index_of("Hashed") }, 0.0).osc(0, osc::LEVEL, 1.0);
        p.cutoff(10_000.0);
        p.env(0, [0.001, 1.2, 0.0, 0.5]).env(1, [0.001, 0.6, 0.0, 0.3]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.8);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(2.0);
    }),
    ("Tine Pluck", |p| {
        p.table(0, const { index_of("FM 3:1") }, 0.1);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 1.5, 0.0, 0.8]).env(1, [0.001, 0.4, 0.0, 0.3]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.3);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.15);
        p.wheel(osc_param(0, osc::POS), 0.25);
    }),
];
