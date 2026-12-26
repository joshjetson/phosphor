//! CHORD: two oscillators at an interval, so one key plays a chord — stabs
//! and short hits for house, rave and dub.

use super::{Patch, Recipe, SAW_POSITION};
use crate::wavetable::filter::Kind;
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

/// Both oscillators on `table` at `position`, B `semis` above A, each at a
/// level the pair stays inside the headroom with: the chord every patch
/// here starts from.
fn interval(p: &mut Patch, table: usize, position: f32, semis: i32) {
    p.table(0, table, position).osc(0, osc::LEVEL, 0.6);
    p.osc_b(table, position, semis).osc(1, osc::LEVEL, 0.55);
}

/// A stab's shape: a quick fall, a filter snapping shut behind it, harder
/// with velocity — and the volume that brings a strike that short up to the
/// bank's level.
fn stab(p: &mut Patch, cutoff: f64, decay: f64) {
    p.filter(Kind::Lp24).cutoff(cutoff).res(0.2, 0.0);
    p.env(0, [0.001, decay, 0.0, 0.15]).curves(0, 0.0, 0.5).env(1, [0.001, decay * 0.6, 0.0, 0.15]);
    p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.45);
    p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.2);
    p.level(5.0);
}

const SAW: usize = index_of("Basic Shapes");

pub(super) const PATCHES: &[Recipe] = &[
    ("Fifths", |p| {
        interval(p, SAW, SAW_POSITION, 7);
        stab(p, 700.0, 0.5);
        p.wheel(filter_param(0, filt::RES), 0.3);
    }),
    ("Octave Stab", |p| {
        interval(p, const { index_of("Saw Square") }, 0.3, 12);
        stab(p, 900.0, 0.4);
        p.wheel(osc_param(0, osc::POS), 0.4);
    }),
    ("Minor Stab", |p| {
        interval(p, SAW, SAW_POSITION, 3);
        p.unison(0, 2).osc(0, osc::DETUNE, 0.15);
        stab(p, 800.0, 0.45);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
    }),
    ("Major Stab", |p| {
        interval(p, SAW, SAW_POSITION, 4);
        p.unison(0, 2).osc(0, osc::DETUNE, 0.15);
        stab(p, 800.0, 0.45);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
    }),
    ("Sus Stab", |p| {
        interval(p, const { index_of("Soft Saw") }, 0.6, 5);
        stab(p, 1_000.0, 0.6);
        p.wheel(osc_param(0, osc::POS), -0.4);
    }),
    ("Organ Chord", |p| {
        interval(p, const { index_of("Drawbars") }, 0.6, 7);
        p.env(0, [0.003, 0.1, 1.0, 0.08]);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(6.0);
    }),
    ("FM Stab", |p| {
        interval(p, const { index_of("FM 2:1") }, 0.1, 7);
        p.env(0, [0.001, 0.5, 0.0, 0.2]).env(1, [0.001, 0.3, 0.0, 0.2]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.5);
        p.route(Source::Env2, osc_param(1, osc::POS), 0.5);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(5.0);
    }),
    ("House Stab", |p| {
        interval(p, const { index_of("Saw Square") }, 0.5, 12);
        stab(p, 500.0, 0.35);
        p.res(0.45, 0.0);
        p.wheel(filter_param(0, filt::RES), 0.25);
    }),
    ("Rave Stab", |p| {
        interval(p, const { index_of("Saw Octaves") }, 0.5, 7);
        p.unison(0, 3).osc(0, osc::DETUNE, 0.35);
        stab(p, 4_000.0, 0.6);
        p.level(6.0);
        p.wheel(osc_param(0, osc::DETUNE), 0.3);
    }),
    ("Vowel Stab", |p| {
        interval(p, const { index_of("Vowels") }, 0.0, 7);
        p.osc(0, osc::LEVEL, 0.8).osc(1, osc::LEVEL, 0.75);
        p.env(0, [0.002, 0.9, 0.0, 0.2]).env(1, [0.001, 0.5, 0.0, 0.2]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.6);
        p.route(Source::Env2, osc_param(1, osc::POS), 0.6);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(6.0);
    }),
];
