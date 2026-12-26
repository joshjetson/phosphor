//! BASS: low, mono, moving.

use super::division::{EIGHTH, SIXTEENTH};
use super::Recipe;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;
use crate::wavetable::warp::Warp;

pub(super) const PATCHES: &[Recipe] = &[
    ("Reese", |p| {
        p.unison(0, 2).osc(0, osc::DETUNE, 0.4).osc(0, osc::WIDTH, 0.5);
        p.switch(P_SUB_ON, true).set(P_SUB_LEVEL, 0.6);
        p.filter(Kind::Lp24).cutoff(650.0).res(0.2, 0.0);
        p.env(0, [0.005, 1.0, 1.0, 0.08]);
        p.lfo(0, Shape::Triangle, None, Mode::Free).lfo_hz(0, 0.15);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.1);
        p.mono(0.04);
        p.wheel(osc_param(0, osc::DETUNE), 0.3);
    }),
    ("Sub Bass", |p| {
        p.table(0, const { index_of("Basic Shapes") }, 0.0);
        p.switch(P_SUB_ON, true).set(P_SUB_LEVEL, 0.6);
        p.cutoff(2_000.0);
        p.env(0, [0.002, 1.0, 1.0, 0.06]);
        p.mono(0.03);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.level(2.0);
    }),
    ("Growl", |p| {
        p.table(0, const { index_of("Sine Fold") }, 0.3).unison(0, 3).osc(0, osc::DETUNE, 0.2);
        p.filter(Kind::Lp24).cutoff(1_200.0).res(0.3, 0.4);
        p.env(0, [0.003, 1.0, 1.0, 0.1]).env(1, [0.002, 0.35, 0.2, 0.2]);
        p.lfo(0, Shape::Triangle, Some(EIGHTH), Mode::Retrig);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.4);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.3);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.mono(0.02);
        p.level(-3.0);
    }),
    ("Wobble", |p| {
        p.table(0, const { index_of("Saw Square") }, 0.2).unison(0, 2).osc(0, osc::DETUNE, 0.25);
        p.switch(P_SUB_ON, true).pick(P_SUB_SHAPE, 3, SUB_SHAPES).set(P_SUB_LEVEL, 0.5);
        p.filter(Kind::Lp24).cutoff(200.0).res(0.45, 0.0);
        p.env(0, [0.003, 1.0, 1.0, 0.1]);
        p.lfo(0, Shape::Sine, Some(EIGHTH), Mode::Retrig);
        p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.55);
        p.wheel(filter_param(0, filt::RES), 0.2);
        p.mono(0.02);
    }),
    ("Neuro", |p| {
        p.table(0, const { index_of("Ladder Saw") }, 0.35).unison(0, 2).osc(0, osc::DETUNE, 0.2).warp(0, Warp::Asym, 0.3);
        p.filter(Kind::Lp24).cutoff(1_500.0).res(0.3, 0.3);
        p.env(0, [0.003, 1.0, 1.0, 0.15]).env(1, [0.002, 0.3, 0.3, 0.2]);
        p.lfo(0, Shape::Triangle, Some(SIXTEENTH), Mode::Retrig);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.35);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.25);
        p.wheel(osc_param(0, osc::WARP_AMOUNT), 0.4);
        p.mono(0.02);
        p.level(4.0);
    }),
    ("FM Bass", |p| {
        p.table(0, const { index_of("FM 2:1") }, 0.15);
        p.cutoff(3_000.0);
        p.env(0, [0.002, 1.0, 1.0, 0.08]).env(1, [0.001, 0.25, 0.1, 0.15]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.35);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.2);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.mono(0.02);
        p.level(4.0);
    }),
    ("Pluck Bass", |p| {
        p.table(0, const { index_of("Soft Saw") }, 0.8);
        p.filter(Kind::Lp24).cutoff(550.0).res(0.3, 0.0);
        p.env(0, [0.003, 0.9, 0.2, 0.12]).curves(0, 0.0, 0.6).env(1, [0.001, 0.25, 0.0, 0.1]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.5);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.2);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
        p.mono(0.0);
        p.level(6.0);
    }),
    ("Sync Bass", |p| {
        p.table(0, const { index_of("Sync Saw") }, 0.1);
        p.switch(P_SUB_ON, true).set(P_SUB_LEVEL, 0.5);
        p.filter(Kind::Lp24).cutoff(2_500.0);
        p.env(0, [0.002, 1.0, 1.0, 0.08]).env(1, [0.001, 0.3, 0.2, 0.2]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.5);
        p.wheel(osc_param(0, osc::POS), 0.4);
        p.mono(0.03);
        p.level(5.0);
    }),
    ("Acid", |p| {
        p.osc(0, osc::LEVEL, 1.0).filter(Kind::Ladder).cutoff(1_000.0).res(0.4, 0.0);
        p.env(0, [0.002, 1.0, 1.0, 0.06]).env(1, [0.001, 0.25, 0.0, 0.1]);
        p.route(Source::Env2, filter_param(0, filt::CUTOFF), 0.5);
        p.route(Source::Velocity, filter_param(0, filt::CUTOFF), 0.2);
        p.wheel(filter_param(0, filt::RES), 0.2);
        p.mono(0.06);
        p.level(6.0);
    }),
    ("Square Sub", |p| {
        p.table(0, const { index_of("Basic Shapes") }, 1.0);
        p.switch(P_SUB_ON, true).pick(P_SUB_SHAPE, 2, SUB_SHAPES).set(P_SUB_LEVEL, 0.5);
        p.filter(Kind::Lp24).cutoff(800.0);
        p.env(0, [0.002, 1.0, 1.0, 0.08]);
        p.wheel(filter_param(0, filt::CUTOFF), 0.3);
        p.mono(0.02);
    }),
    ("Talk Bass", |p| {
        p.table(0, const { index_of("Talk") }, 0.2).osc(0, osc::LEVEL, 1.0);
        p.filter(Kind::Lp24).cutoff(5_000.0);
        p.env(0, [0.003, 1.0, 1.0, 0.1]);
        p.lfo(0, Shape::Triangle, Some(EIGHTH), Mode::Retrig);
        p.route(Source::Lfo1, osc_param(0, osc::POS), 0.6);
        p.wheel(lfo_param(0, lfo::RATE), 0.3);
        p.mono(0.03);
        p.level(6.0);
    }),
    ("Diode Bass", |p| {
        p.table(0, const { index_of("Diode") }, 0.4);
        p.filter(Kind::Lp12).cutoff(1_800.0).res(0.2, 0.0);
        p.env(0, [0.002, 1.0, 1.0, 0.08]).env(1, [0.001, 0.3, 0.2, 0.15]);
        p.route(Source::Env2, osc_param(0, osc::POS), 0.4);
        p.route(Source::Velocity, osc_param(0, osc::POS), 0.25);
        p.wheel(osc_param(0, osc::POS), 0.3);
        p.mono(0.02);
        p.level(2.0);
    }),
];
