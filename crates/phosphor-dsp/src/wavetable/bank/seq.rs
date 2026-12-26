//! SEQ: rhythm inside the note — an LFO locked to the tempo and restarted
//! with every key, stepping a filter or a table in time with the song.

use super::division::{BAR, DOTTED_EIGHTH, EIGHTH, EIGHTH_TRIPLET, QUARTER, SIXTEENTH};
use super::{Patch, Recipe};
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

/// LFO 1 locked to `division` as `shape`, restarted with each key, on
/// control `dest` by `amount`; the wheel opens the move up further. A
/// stepped shape steps just off the beat (see `Patch::off_the_beat`).
fn pattern(p: &mut Patch, shape: Shape, division: usize, dest: usize, amount: f32) {
    p.lfo(0, shape, Some(division), Mode::Retrig);
    if matches!(shape, Shape::Square | Shape::SampleHold) {
        p.off_the_beat(0);
    }
    p.route(Source::Lfo1, dest, amount);
    p.wheel(dest, amount * 0.5);
    p.env(0, [0.002, 1.0, 1.0, 0.15]);
}

pub(super) const PATCHES: &[Recipe] = &[
    ("Gate 16", |p| {
        p.unison(0, 2).osc(0, osc::DETUNE, 0.2);
        p.filter(Kind::Lp24).cutoff(900.0);
        pattern(p, Shape::Square, SIXTEENTH, filter_param(0, filt::CUTOFF), 0.6);
        p.level(-1.5);
    }),
    ("S&H Filter", |p| {
        p.filter(Kind::Lp24).cutoff(1_200.0).res(0.5, 0.0);
        pattern(p, Shape::SampleHold, SIXTEENTH, filter_param(0, filt::CUTOFF), 0.45);
        p.level(-3.0);
    }),
    ("Table Steps", |p| {
        p.table(0, const { index_of("Noise Steps") }, 0.0);
        p.cutoff(8_000.0);
        pattern(p, Shape::SawUp, BAR, osc_param(0, osc::POS), 0.9);
    }),
    ("Wobble 8t", |p| {
        p.table(0, const { index_of("Saw Square") }, 0.4);
        p.switch(P_SUB_ON, true).set(P_SUB_LEVEL, 0.5);
        p.filter(Kind::Lp24).cutoff(300.0).res(0.4, 0.0);
        pattern(p, Shape::Sine, EIGHTH_TRIPLET, filter_param(0, filt::CUTOFF), 0.5);
        p.level(-4.0);
    }),
    ("Dotted Sweep", |p| {
        p.table(0, const { index_of("Ladder Saw") }, 0.2);
        pattern(p, Shape::Triangle, DOTTED_EIGHTH, osc_param(0, osc::POS), 0.6);
    }),
    ("Bit Seq", |p| {
        p.table(0, const { index_of("Bit Steps") }, 0.3);
        p.cutoff(9_000.0);
        pattern(p, Shape::SampleHold, SIXTEENTH, osc_param(0, osc::POS), 0.6);
    }),
    ("Pulse Seq", |p| {
        p.table(0, const { index_of("Pulse Narrow") }, 0.1);
        p.cutoff(7_000.0);
        pattern(p, Shape::SawDown, EIGHTH, osc_param(0, osc::POS), 0.7);
    }),
    ("Vowel Seq", |p| {
        p.table(0, const { index_of("Vowels") }, 0.5);
        p.cutoff(8_000.0);
        pattern(p, Shape::SampleHold, EIGHTH, osc_param(0, osc::POS), 0.8);
        p.level(4.0);
    }),
    ("FM Seq", |p| {
        p.table(0, const { index_of("FM 2:1") }, 0.2);
        p.cutoff(10_000.0);
        pattern(p, Shape::Square, SIXTEENTH, osc_param(0, osc::POS), 0.4);
    }),
    ("Rate Seq", |p| {
        p.table(0, const { index_of("Rate Steps") }, 0.0);
        p.filter(Kind::Lp12).cutoff(6_000.0);
        pattern(p, Shape::SawUp, QUARTER, osc_param(0, osc::POS), 0.8);
    }),
    ("Comb Seq", |p| {
        p.table(0, const { index_of("Comb Sweep") }, 0.3);
        p.cutoff(9_000.0);
        pattern(p, Shape::Triangle, SIXTEENTH, osc_param(0, osc::POS), 0.6);
    }),
];
