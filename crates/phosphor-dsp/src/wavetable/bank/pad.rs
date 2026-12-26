//! PAD: slow, wide, never still.

use super::division::{BAR, TWO_BARS};
use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Glass Pad", |p| {
        p.table(0, const { index_of("Sine to Saw") }, 0.25).unison(0, 4);
        p.osc(0, osc::DETUNE, 0.3).osc(0, osc::SPREAD, 0.3).osc(0, osc::WIDTH, 1.0);
        p.cutoff(6_000.0);
        p.env(0, [0.8, 2.0, 0.8, 2.5]).env(1, [1.5, 3.0, 0.4, 2.0]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.12);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.25);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.3);
    }),
    ("Hollow Pad", |p| {
        p.table(0, const { index_of("Hollow Sweep") }, 0.2).unison(0, 3).osc(0, osc::DETUNE, 0.3);
        p.switch(P_NOISE_ON, true).pick(P_NOISE_TYPE, 1, NOISE_TYPES).set(P_NOISE_LEVEL, 0.3);
        p.filter(Kind::Lp24).cutoff(3_500.0).res(0.15, 0.0);
        p.env(0, [1.2, 2.0, 0.9, 3.0]);
        p.lfo(0, Shape::Sine, Some(TWO_BARS), Mode::Free);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.6);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
    }),
    ("Dark Pad", |p| {
        p.table(0, const { index_of("Saw Square") }, 0.5).unison(0, 5).osc(0, osc::DETUNE, 0.4).osc(0, osc::BLEND, 0.6);
        p.filter(Kind::Ladder).cutoff(700.0).res(0.35, 0.0);
        p.env(0, [1.5, 3.0, 1.0, 3.5]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.08);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.15);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.2);
        p.wheel(filter_param(0, filt::CUTOFF), 0.35);
        p.level(3.0);
    }),
    ("Choir", |p| {
        p.table(0, const { index_of("Vowels") }, 0.5).unison(0, 4).osc(0, osc::DETUNE, 0.25).osc(0, osc::WIDTH, 1.0);
        p.cutoff(7_000.0);
        p.env(0, [0.6, 2.0, 0.9, 2.5]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.1);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.3);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(4.0);
    }),
    ("Ladder Pad", |p| {
        p.table(0, const { index_of("Ladder Saw") }, 0.3).unison(0, 5).osc(0, osc::DETUNE, 0.35).osc(0, osc::WIDTH, 1.0);
        p.env(0, [1.0, 2.0, 0.9, 2.8]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 0.07);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.3);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.15);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(2.0);
    }),
    ("Glass Air", |p| {
        p.table(0, const { index_of("Glass") }, 0.4).unison(0, 3).osc(0, osc::DETUNE, 0.2);
        p.osc_b(const { index_of("Breath") }, 0.5, 12).osc(1, osc::LEVEL, 0.35).osc(0, osc::LEVEL, 0.7);
        p.cutoff(9_000.0);
        p.env(0, [0.9, 2.0, 0.85, 2.8]);
        p.lfo(0, Shape::SmoothRandom, None, Mode::Free).lfo_hz(0, 0.2);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.3);
        p.wheel(osc_param(1, osc::LEVEL), 0.3);
        p.level(5.0);
    }),
    ("String Pad", |p| {
        p.table(0, const { index_of("Strings") }, 0.5).unison(0, 6).osc(0, osc::DETUNE, 0.35).osc(0, osc::WIDTH, 1.0);
        p.cutoff(6_500.0);
        p.env(0, [0.4, 1.0, 0.9, 1.5]);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.2);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 5.0).lfo_rise(0, 0.8);
        p.route(Source::Lfo1, osc_param(0, osc::FINE), 0.03);
        p.wheel(osc_param(0, osc::POS), 0.3);
    }),
    ("Warm Pad", |p| {
        p.table(0, const { index_of("Soft Saw") }, 0.4).unison(0, 4).osc(0, osc::DETUNE, 0.3);
        p.filter(Kind::Lp24).cutoff(2_000.0);
        p.env(0, [0.7, 2.0, 0.9, 2.5]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.1);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.1);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
    }),
    ("Comb Pad", |p| {
        p.table(0, const { index_of("Comb Sweep") }, 0.2).unison(0, 3).osc(0, osc::DETUNE, 0.25);
        p.cutoff(8_000.0);
        p.env(0, [0.8, 2.0, 0.9, 2.5]);
        p.lfo(0, Shape::Sine, Some(BAR), Mode::Free);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.5);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(-3.0);
    }),
    ("Blur Pad", |p| {
        p.table(0, const { index_of("Blur") }, 0.5).unison(0, 4).osc(0, osc::DETUNE, 0.3).osc(0, osc::WIDTH, 1.0);
        p.cutoff(7_000.0);
        p.env(0, [1.0, 2.0, 0.9, 2.8]);
        p.lfo(0, Shape::SmoothRandom, None, Mode::Free).lfo_hz(0, 0.3);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.4);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(6.0);
    }),
    ("Stretch Pad", |p| {
        p.table(0, const { index_of("Stretch") }, 0.3).unison(0, 3).osc(0, osc::DETUNE, 0.2);
        p.osc_b(const { index_of("Stretch") }, 0.6, 12).osc(1, osc::LEVEL, 0.4).osc(0, osc::LEVEL, 0.65);
        p.cutoff(8_000.0);
        p.env(0, [0.9, 2.0, 0.85, 2.6]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.09);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.3);
        p.wheel(osc_param(1, osc::POS), -0.4);
    }),
    ("Talk Pad", |p| {
        p.table(0, const { index_of("Talk") }, 0.3).unison(0, 3).osc(0, osc::DETUNE, 0.25);
        p.cutoff(6_000.0);
        p.env(0, [0.8, 2.0, 0.9, 2.5]);
        p.lfo(0, Shape::Sine, Some(TWO_BARS), Mode::Free);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.6);
        p.wheel(filter_param(0, filt::CUTOFF), -0.3);
    }),
];
