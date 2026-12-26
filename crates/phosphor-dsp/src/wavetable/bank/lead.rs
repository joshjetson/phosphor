//! LEAD: up front, with the wheel on something worth reaching for.

use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Supersaw", |p| {
        p.unison(0, 7).osc(0, osc::DETUNE, 0.5).osc(0, osc::SPREAD, 0.3).osc(0, osc::BLEND, 0.8).osc(0, osc::WIDTH, 1.0);
        p.cutoff(8_000.0);
        p.env(0, [0.005, 1.0, 1.0, 0.3]);
        p.wheel(osc_param(0, osc::DETUNE), 0.3);
    }),
    ("Square Lead", |p| {
        p.table(0, const { index_of("Saw Square") }, 1.0);
        p.filter(Kind::Lp24).cutoff(3_000.0).res(0.2, 0.0);
        p.env(0, [0.003, 1.0, 1.0, 0.12]).env(1, [0.001, 0.4, 0.2, 0.3]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.25);
        // Vibrato on the wheel: a 5.5 Hz sine on the fine tune, faded in.
        p.lfo(0, Shape::Sine, None, Mode::Retrig).lfo_hz(0, 5.5).lfo_rise(0, 0.4);
        p.route(Source::Lfo1, osc_param(0, osc::FINE), 0.06).via(Source::Wheel, 1.0);
        p.mono(0.08);
    }),
    ("Mono Glide", |p| {
        p.table(0, const { index_of("Pulse Narrow") }, 0.4).unison(0, 3).osc(0, osc::DETUNE, 0.25);
        p.cutoff(5_000.0);
        p.env(0, [0.004, 1.0, 1.0, 0.15]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 0.3);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.4);
        // Gliding on every key, overlapping or not.
        p.mono(0.15).pick(P_GLIDE_MODE, 0, 2);
    }),
    ("Sync Lead", |p| {
        p.table(0, const { index_of("Sync Saw") }, 0.2);
        p.filter(Kind::Lp12).cutoff(9_000.0);
        p.env(0, [0.003, 1.0, 1.0, 0.2]).env(1, [0.01, 0.6, 0.3, 0.3]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.45);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.mono(0.05);
        p.level(6.0);
    }),
    ("FM Lead", |p| {
        p.table(0, const { index_of("FM 3:1") }, 0.25);
        p.cutoff(10_000.0);
        p.env(0, [0.004, 1.0, 1.0, 0.2]);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.3);
        p.lfo(0, Shape::Sine, None, Mode::Retrig).lfo_hz(0, 5.8).lfo_rise(0, 0.5);
        p.route(Source::Lfo1, osc_param(0, osc::FINE), 0.06).via(Source::Wheel, 1.0);
        p.mono(0.04);
        p.level(5.0);
    }),
    ("PD Lead", |p| {
        p.table(0, const { index_of("PD Saw") }, 0.35);
        p.filter(Kind::Lp24).cutoff(6_000.0).res(0.2, 0.0);
        p.env(0, [0.003, 1.0, 1.0, 0.2]).env(1, [0.002, 0.5, 0.3, 0.3]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.4);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.mono(0.05);
        p.level(2.0);
    }),
    ("Vowel Lead", |p| {
        p.table(0, const { index_of("Vowels") }, 0.0).osc(0, osc::LEVEL, 1.0);
        p.cutoff(8_000.0);
        p.env(0, [0.01, 1.0, 1.0, 0.25]);
        p.lfo(0, Shape::Sine, None, Mode::Retrig).lfo_hz(0, 0.8);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.5);
        p.wheel(lfo_param(0, lfo::RATE), 0.4);
        p.mono(0.06);
        p.level(6.0);
    }),
    ("Hollow Lead", |p| {
        p.table(0, const { index_of("Hollow Sweep") }, 0.5);
        p.osc_b(const { index_of("Basic Shapes") }, 1.0, -12).osc(1, osc::LEVEL, 0.6).osc(0, osc::LEVEL, 0.85);
        p.filter(Kind::Lp24).cutoff(7_000.0);
        p.env(0, [0.004, 1.0, 1.0, 0.2]);
        p.wheel(osc_param(0, osc::POS), 0.35);
        p.mono(0.05);
        p.level(5.0);
    }),
    ("Brass Lead", |p| {
        p.table(0, const { index_of("Brass") }, 0.3).osc(0, osc::LEVEL, 1.0);
        p.cutoff(9_000.0);
        p.env(0, [0.03, 1.0, 1.0, 0.25]).env(1, [0.08, 0.4, 0.5, 0.3]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.55);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.25);
        p.wheel(filter_param(0, filt::CUTOFF), -0.3);
        p.mono(0.04);
        p.level(6.0);
    }),
    ("Screamer", |p| {
        p.table(0, const { index_of("Tanh Drive") }, 0.55).unison(0, 3).osc(0, osc::DETUNE, 0.3);
        p.filter(Kind::Lp24).cutoff(4_000.0).res(0.35, 0.0);
        p.env(0, [0.004, 1.0, 1.0, 0.2]);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.mono(0.05);
        p.level(-5.5);
    }),
    ("Chip Lead", |p| {
        p.table(0, const { index_of("Bit Steps") }, 0.85);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 1.0, 1.0, 0.08]);
        p.lfo(0, Shape::Sine, None, Mode::Retrig).lfo_hz(0, 6.5).lfo_rise(0, 0.25);
        p.route(Source::Lfo1, osc_param(0, osc::FINE), 0.08).via(Source::Wheel, 1.0);
        p.mono(0.02);
        p.level(3.0);
    }),
    ("Octave Lead", |p| {
        p.table(0, const { index_of("Saw Octaves") }, 0.55).unison(0, 2).osc(0, osc::DETUNE, 0.2).osc(0, osc::LEVEL, 1.0);
        p.cutoff(9_000.0);
        p.env(0, [0.004, 1.0, 1.0, 0.2]);
        p.wheel(osc_param(0, osc::POS), 0.45);
        p.mono(0.1);
        p.level(6.0);
    }),
];
