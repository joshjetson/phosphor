//! The pictures draw what the voice runs: the LFO the voice's own, and the
//! table's frames and harmonics its own points. (The envelopes and the
//! filter are held to the voice in `modulation` and `filter`.)

use super::SR;
use crate::wavetable::bank::patch;
use crate::wavetable::control::lfo_settings;
use crate::wavetable::lfo::{Lfo, Mode, Song};
use crate::wavetable::panel::{lfo, lfo_param};
use crate::wavetable::pictures::{blended_points, frame_points, harmonics, lfo_picture};
use crate::wavetable::table::factory::{self, BASIC_SAW_FRAME};
use crate::wavetable::tick::TICK;

/// LFO 1 retriggered, run a tick at a time from a key, is the picture's
/// curve at every tick, through its rise.
#[test]
fn the_lfo_picture_is_the_lfo() {
    let mut panel = patch(0);
    panel[lfo_param(0, lfo::MODE)] = crate::switch::knob_for(Mode::Retrig as usize, 3);
    panel[lfo_param(0, lfo::SYNC)] = 0.0;
    panel[lfo_param(0, lfo::RATE)] = 0.62;
    panel[lfo_param(0, lfo::PHASE)] = 0.3;
    panel[lfo_param(0, lfo::RISE)] = 0.4;
    let settings = lfo_settings(&panel, &|i| panel[i], 0);
    let picture = lfo_picture(&panel);
    let mut running = Lfo::default();
    running.start(&settings);
    let song = Song { playing: false, bpm: 120.0, beats: 0.0, seconds: 0.0 };
    let dt = TICK as f64 / SR;
    for tick in 1..2_000 {
        let level = running.advance(&settings, song, dt, 1);
        let want = picture.level(tick as f64 * dt);
        assert!((level - want).abs() < 1e-9, "tick {tick}: {level} against {want}");
    }
}

/// A frame's picture is its cycle's points; a blend between frames is the
/// voice's blend; a saw's harmonics fall as one over their number.
#[test]
fn the_table_pictures_are_the_tables() {
    let table = factory::table(0);
    let points = frame_points(&table, BASIC_SAW_FRAME, 64);
    for (x, &y) in points.iter().enumerate() {
        assert_eq!(y, table.cycle(BASIC_SAW_FRAME)[x * 32]);
    }
    let between = blended_points(&table, 0.5, 8);
    let (a, b) = (frame_points(&table, 1, 8), frame_points(&table, 2, 8));
    for i in 0..8 {
        assert!((between[i] - (a[i] + b[i]) / 2.0).abs() < 1e-6);
    }
    let bars = harmonics(&table, BASIC_SAW_FRAME, 16);
    for (n, &bar) in bars.iter().enumerate() {
        let want = 1.0 / (n + 1) as f32;
        assert!((bar - want).abs() < 1e-3, "harmonic {}: {bar}", n + 1);
    }
}
