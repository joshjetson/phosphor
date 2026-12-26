//! The pictures draw what the voice runs: the LFO the voice's own, and the
//! table's frames and harmonics its own points. (The envelopes and the
//! filter are held to the voice in `modulation` and `filter`.)

use phosphor_plugin::curve::Curve;

use super::SR;
use crate::wavetable::bank::patch;
use crate::wavetable::control::lfo_settings;
use crate::wavetable::lfo::{Lfo, Mode, Song};
use crate::wavetable::panel::{lfo, lfo_param, LFOS};
use crate::wavetable::pictures::{blended_points, frame_points, harmonics, lfo_picture};
use crate::wavetable::table::factory::{self, BASIC_SAW_FRAME};
use crate::wavetable::tick::TICK;

/// Each LFO retriggered, run a tick at a time from a key, is its picture's
/// curve at every tick, through its rise — every LFO set apart from the
/// rest, so a picture drawing the wrong one shows.
#[test]
fn the_lfo_picture_is_the_lfo() {
    let pictures = [lfo_picture::<0>, lfo_picture::<1>, lfo_picture::<2>, lfo_picture::<3>];
    let mut panel = patch(0);
    for l in 0..LFOS {
        panel[lfo_param(l, lfo::MODE)] = crate::switch::knob_for(Mode::Retrig as usize, 3);
        panel[lfo_param(l, lfo::SYNC)] = 0.0;
        panel[lfo_param(l, lfo::RATE)] = 0.5 + 0.04 * l as f32;
        panel[lfo_param(l, lfo::PHASE)] = 0.3;
        panel[lfo_param(l, lfo::RISE)] = 0.4;
    }
    for (l, picture) in pictures.iter().enumerate() {
        let settings = lfo_settings(&panel, &|i| panel[i], l);
        let picture = picture(&panel);
        let mut running = Lfo::default();
        running.start(&settings);
        let song = Song { playing: false, bpm: 120.0, beats: 0.0, seconds: 0.0 };
        let dt = TICK as f64 / SR;
        for tick in 1..2_000 {
            let level = running.advance(&settings, &Curve::default(), song, dt, 1);
            let want = picture.level(tick as f64 * dt);
            assert!((level - want).abs() < 1e-9, "LFO {} tick {tick}: {level} against {want}", l + 1);
        }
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
