//! The drawable LFOs: a factory shape turned to points plays as the shape
//! did, a custom LFO plays its curve, and the instrument takes curves only
//! one an LFO, handing back the ones they replace.

use std::sync::Arc;

use phosphor_plugin::curve::{Curve, Point};
use phosphor_plugin::Plugin;

use super::{frames, on, render, synth};
use crate::switch::knob_for;
use crate::wavetable::default_curves;
use crate::wavetable::lfo::{Lfo, Mode, Settings, Shape, Song};
use crate::wavetable::panel::{lfo, lfo_param, LFOS};

/// Each shape that has points of its own becomes points that play it: the
/// straight ones exactly, the sine within two percent.
#[test]
fn a_shape_turned_to_points_plays_as_it_did() {
    let flat = Curve::default();
    for (shape, within) in [(Shape::Sine, 0.02), (Shape::Triangle, 1e-6), (Shape::SawUp, 1e-6), (Shape::SawDown, 1e-6), (Shape::Square, 1e-6)] {
        let curve = shape.as_curve();
        let worst = (0..1000)
            .map(|i| i as f64 / 1000.0 + 0.0003)
            .map(|t| (curve.level(t) - shape.level(t, 0, 0, &flat)).abs())
            .fold(0.0, f64::max);
        assert!(worst < within, "{shape:?} strays {worst}");
    }
    // The random pair start from steps, every level inside the range.
    let steps = Shape::SampleHold.as_curve();
    assert!(steps.points().len() > 2 && steps.points().iter().all(|p| p.y.abs() <= 1.0));
}

/// A custom LFO plays its curve tick by tick, and the other shapes take no
/// notice of it.
#[test]
fn a_custom_lfo_plays_its_curve() {
    let curve = Curve::new(&[Point::new(0.0, -0.5, 0.4), Point::new(0.3, 1.0, -0.2), Point::new(0.6, 0.2, 0.0)]);
    let s = Settings { shape: Shape::Custom, mode: Mode::Retrig, hz: 1.0, synced: None, phase: 0.0, rise: 0.0, smooth: 0.0 };
    let song = Song { playing: false, bpm: 120.0, beats: 0.0, seconds: 0.0 };
    let mut running = Lfo::default();
    running.start(&s);
    for tick in 1..200 {
        let level = running.advance(&s, &curve, song, 0.01, 7);
        assert!((level - curve.level(tick as f64 * 0.01)).abs() < 1e-9, "tick {tick}");
    }
    let sine = Settings { shape: Shape::Sine, ..s };
    let mut a = Lfo::default();
    let mut b = Lfo::default();
    a.start(&sine);
    b.start(&sine);
    assert_eq!(a.advance(&sine, &curve, song, 0.1, 7), b.advance(&sine, &Curve::default(), song, 0.1, 7));
}

/// The instrument takes a curve an LFO and hands back what it held; a set
/// of another size is handed straight back. A custom LFO routed to the
/// sound plays what was handed over.
#[test]
fn curves_are_taken_one_an_lfo() {
    let mut s = synth(&[]);
    let ramp = Curve::new(&[Point::new(0.0, -1.0, 0.0), Point::new(1.0, 1.0, 0.0)]);
    let given: Arc<[Curve]> = Arc::from([ramp; LFOS]);
    let back = s.set_lfo_curves(Arc::clone(&given)).expect("the defaults were not handed back");
    assert_eq!(*back, *default_curves());
    let short: Arc<[Curve]> = Arc::from([ramp; 1]);
    assert!(Arc::ptr_eq(&s.set_lfo_curves(Arc::clone(&short)).unwrap(), &short), "a short set was taken");

    // Played: LFO 1 custom on the position, two curves, two sounds.
    let panel = |curves: Arc<[Curve]>| {
        let mut s = synth(&[(lfo_param(0, lfo::SHAPE), knob_for(7, Shape::ALL.len())), (lfo_param(0, lfo::MODE), knob_for(0, 3))]);
        let routed = super::sources::routing_onto_position();
        for (index, value) in routed {
            s.set_parameter(index, value);
        }
        let _ = s.set_lfo_curves(curves);
        render(&mut s, &[(0, on(48, 100, 0))], frames(0.5)).0
    };
    let flat: Arc<[Curve]> = Arc::from([Curve::new(&[Point::new(0.0, 0.0, 0.0)]); LFOS]);
    assert_ne!(panel(given), panel(flat), "the curve handed over moved nothing");
}
