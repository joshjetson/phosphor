//! TEXTURE: held sounds that move on their own — tables drifting under
//! slow LFOs, wide, for beds and backgrounds.

use super::{Patch, Recipe};
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;
use crate::wavetable::table::factory::index_of;

/// Oscillator A on `table` at `position`, a wide stack of `voices`,
/// drifting through the table under a slow `shape` LFO at `hz`, with a slow
/// swell in and out; the wheel moves the table further.
fn drift(p: &mut Patch, table: usize, position: f32, voices: usize, shape: Shape, hz: f64) {
    p.table(0, table, position).unison(0, voices).osc(0, osc::DETUNE, 0.3).osc(0, osc::WIDTH, 1.0);
    p.env(0, [1.2, 2.0, 0.9, 2.8]);
    p.lfo(0, shape, None, Mode::Free).lfo_hz(0, hz);
    p.route(Source::Lfo1, osc_param(0, osc::POS), 0.4);
    p.wheel(osc_param(0, osc::POS), 0.4);
}

pub(super) const PATCHES: &[Recipe] = &[
    ("Breath Bed", |p| {
        drift(p, const { index_of("Breath") }, 0.4, 3, Shape::SmoothRandom, 0.15);
        p.cutoff(8_000.0).level(4.0);
    }),
    ("Grit Drone", |p| {
        drift(p, const { index_of("Grit") }, 0.5, 4, Shape::Triangle, 0.06);
        p.cutoff(5_000.0);
    }),
    ("Step Wash", |p| {
        drift(p, const { index_of("Noise Steps") }, 0.2, 5, Shape::Sine, 0.04);
        p.cutoff(4_000.0).level(3.0);
    }),
    ("Cluster Bed", |p| {
        drift(p, const { index_of("Cluster") }, 0.3, 3, Shape::SmoothRandom, 0.2);
        p.cutoff(9_000.0);
    }),
    ("Glass Drift", |p| {
        drift(p, const { index_of("Glass") }, 0.5, 3, Shape::Sine, 0.08);
        p.osc_b(const { index_of("Stretch") }, 0.5, 12).osc(1, osc::LEVEL, 0.45).osc(0, osc::LEVEL, 0.85);
        p.cutoff(10_000.0).level(1.0);
    }),
    ("Hashed Haze", |p| {
        drift(p, const { index_of("Hashed") }, 0.5, 4, Shape::Triangle, 0.05);
        p.osc(0, osc::LEVEL, 1.0).cutoff(8_000.0).level(5.0);
    }),
    ("Far Bells", |p| {
        drift(p, const { index_of("Bell") }, 0.2, 2, Shape::Sine, 0.1);
        p.env(0, [0.5, 3.0, 0.8, 3.0]);
        p.osc(0, osc::LEVEL, 1.0).cutoff(9_000.0).level(6.0);
    }),
    ("Diode Hum", |p| {
        drift(p, const { index_of("Diode") }, 0.3, 3, Shape::Sine, 0.07);
        p.semis(0, -12).cutoff(3_000.0).level(-4.0);
    }),
    ("Vowel Drift", |p| {
        drift(p, const { index_of("Vowels") }, 0.5, 3, Shape::SmoothRandom, 0.12);
        p.osc_b(const { index_of("Vowels High") }, 0.5, 12).osc(1, osc::LEVEL, 0.5).osc(0, osc::LEVEL, 0.95);
        p.cutoff(8_000.0).level(2.0);
    }),
    ("Tilt Wash", |p| {
        drift(p, const { index_of("Tilt") }, 0.5, 4, Shape::Triangle, 0.05);
        p.osc(0, osc::LEVEL, 1.0).cutoff(9_000.0).level(6.0);
    }),
];
