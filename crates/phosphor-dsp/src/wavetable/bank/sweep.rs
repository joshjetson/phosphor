//! FX: sounds that are not notes — rises, falls, hits and weather.

use super::division::{BAR, SIXTEENTH};
use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

pub(super) const PATCHES: &[Recipe] = &[
    ("Noise Sweep", |p| {
        p.switch(osc_param(0, osc::ON), false);
        p.switch(P_NOISE_ON, true).set(P_NOISE_LEVEL, 1.0);
        // A band of noise is a small part of all of it: a wide band, and
        // the patch's own volume up, so it stands as loud as the notes
        // beside it.
        p.filter(Kind::Bp12).cutoff(800.0).res(0.2, 0.0).level(6.0);
        p.env(0, [0.5, 1.0, 1.0, 1.5]);
        p.lfo(0, Shape::Sine, Some(BAR), Mode::Free);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.45);
        p.wheel(filter_param(0, filt::RES), 0.3);
    }),
    ("Riser", |p| {
        p.table(0, const { index_of("Sync Saw") }, 0.0).unison(0, 3).osc(0, osc::DETUNE, 0.3);
        p.switch(P_NOISE_ON, true).set(P_NOISE_LEVEL, 0.3);
        p.filter(Kind::Lp24).cutoff(300.0).res(0.3, 0.0);
        p.env(0, [2.0, 1.0, 1.0, 0.8]).env(1, [4.0, 1.0, 1.0, 0.8]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.7);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.8);
        p.wheel(osc_param(0, osc::DETUNE), 0.4);
    }),
    ("Downlifter", |p| {
        p.table(0, const { index_of("Sync Saw") }, 0.0).unison(0, 3).osc(0, osc::DETUNE, 0.3);
        p.switch(P_NOISE_ON, true).set(P_NOISE_LEVEL, 0.3);
        p.filter(Kind::Lp24).cutoff(300.0).res(0.3, 0.0);
        p.env(0, [0.005, 3.0, 0.0, 0.8]).env(1, [0.001, 3.0, 0.0, 0.8]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.7);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.8);
        p.wheel(filter_param(0, filt::RES), 0.3);
    }),
    ("Zap", |p| {
        p.table(0, const { index_of("FM 3:1") }, 0.0).osc(0, osc::LEVEL, 1.0);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 0.35, 0.0, 0.1]).env(1, [0.001, 0.12, 0.0, 0.1]);
        p.route(Source::Env2, osc_param(0, osc::POS), 1.0);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.level(1.0);
    }),
    ("Impact", |p| {
        p.table(0, const { index_of("Basic Shapes") }, 0.0).semis(0, -12);
        p.switch(P_SUB_ON, true).set(P_SUB_LEVEL, 0.8);
        p.switch(P_NOISE_ON, true).pick(P_NOISE_TYPE, 1, NOISE_TYPES).set(P_NOISE_LEVEL, 0.6);
        p.filter(Kind::Lp24).cutoff(400.0);
        p.env(0, [0.001, 1.2, 0.0, 0.6]).curves(0, 0.0, 0.7).env(1, [0.001, 0.15, 0.0, 0.1]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.6);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
        p.level(-2.0);
    }),
    ("Wind", |p| {
        p.switch(osc_param(0, osc::ON), false);
        p.switch(P_NOISE_ON, true).set(P_NOISE_LEVEL, 1.0);
        p.filter(Kind::Lp12).cutoff(2_500.0).res(0.25, 0.0).level(6.0);
        p.env(0, [1.0, 1.0, 1.0, 2.0]);
        p.lfo(0, Shape::SmoothRandom, None, Mode::Free).lfo_hz(0, 0.4);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.3);
        p.wheel(lfo_param(0, lfo::RATE), 0.4);
    }),
    ("Drone Swell", |p| {
        p.table(0, const { index_of("Ladder Saw") }, 0.3).unison(0, 5).osc(0, osc::DETUNE, 0.4).osc(0, osc::WIDTH, 1.0).osc(0, osc::LEVEL, 1.0);
        p.env(0, [2.5, 2.0, 1.0, 3.0]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 0.05);
        p.lfo(1, Shape::Triangle, None, Mode::Free).lfo_hz(1, 0.13);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.4);
        p.route(Source::Lfo2, osc_param(0, osc::DETUNE), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(6.0);
    }),
    ("Glitch", |p| {
        p.table(0, const { index_of("Hashed") }, 0.5);
        p.cutoff(10_000.0);
        p.env(0, [0.002, 1.0, 1.0, 0.1]);
        p.lfo(0, Shape::SampleHold, Some(SIXTEENTH), Mode::Retrig).off_the_beat(0);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 1.0);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.3);
        p.wheel(lfo_param(0, lfo::RATE), 0.4);
        p.level(3.0);
    }),
    ("Metal Hit", |p| {
        p.table(0, const { index_of("Stretch") }, 1.0);
        p.osc_b(const { index_of("Bell") }, 0.0, 7).osc(1, osc::LEVEL, 0.5).osc(0, osc::LEVEL, 0.6);
        p.cutoff(12_000.0);
        p.env(0, [0.001, 1.5, 0.0, 1.0]).curves(0, 0.0, 0.6);
        p.wheel(osc_param(0, osc::POS), -0.5);
        p.level(5.0);
    }),
    ("Space Noise", |p| {
        p.table(0, const { index_of("Breath") }, 0.6);
        p.filter(Kind::CombPlus).cutoff(400.0).res(0.6, 0.0);
        p.env(0, [0.8, 1.0, 1.0, 2.0]);
        p.lfo(0, Shape::Sine, None, Mode::Free).lfo_hz(0, 0.1);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.3);
        p.wheel(filter_param(0, filt::RES), 0.3);
        p.level(5.0);
    }),
];
