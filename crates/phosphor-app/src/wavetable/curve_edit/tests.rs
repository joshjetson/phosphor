//! Drawing an LFO's shape on the panel: where `e` opens, what each key
//! makes of the curve, the shape knob turned custom, and the undo steps.

use phosphor_dsp::wavetable::lfo::Shape;
use phosphor_dsp::wavetable::panel::{lfo, lfo_param, osc, osc_param};

use super::*;
use crate::wavetable::testing::nav_on;

fn steps(nav: &NavState) -> usize {
    nav.undo_stack.done().len()
}

fn shape(nav: &NavState, l: usize) -> Shape {
    Shape::of(nav.wavetable_panel().unwrap(), l)
}

/// `e` opens on the LFO whose page the cursor is on, and nowhere else.
#[test]
fn e_opens_on_an_lfo_page() {
    let mut nav = nav_on(osc_param(0, osc::POS));
    assert!(nav.open_curve().say.unwrap().contains("LFO page"));
    assert_eq!(nav.curve_edit(), None);
    nav.clip_view.synth_param_cursor = lfo_param(2, lfo::RATE);
    nav.open_curve();
    assert_eq!(nav.curve_edit().map(|e| e.lfo), Some(2));
}

/// A factory shape is drawn from its own points; the first edit makes them
/// the LFO's own and turns the knob to custom, in one undo step, and the
/// edit lands on the grid.
#[test]
fn the_first_edit_makes_the_shape_custom() {
    let mut nav = nav_on(lfo_param(0, lfo::SHAPE));
    nav.open_curve();
    assert_eq!(nav.lfo_curve(0), Some(Shape::Sine.as_curve()));
    nav.walk_curve_point(4);
    nav.hold_curve_point();
    let step = nav.move_curve_point(1, 2);
    assert_eq!(step.changed, vec![lfo_param(0, lfo::SHAPE)], "the shape knob was not sent");
    assert_eq!(shape(&nav, 0), Shape::Custom);
    // A grid step on, to its neighbour's place and no further.
    let p = nav.lfo_curve(0).unwrap().points()[4];
    let sine = Shape::Sine.as_curve();
    let before = sine.points();
    assert_eq!(p.x, before[5].x, "the point did not move a grid step");
    assert!((p.y - (before[4].y + 2.0 / 16.0).min(1.0)).abs() < 1e-6);
    assert_eq!(steps(&nav), 1);
    // A run of moves is one step.
    nav.move_curve_point(0, -1);
    nav.move_curve_point(0, -1);
    assert_eq!(steps(&nav), 1, "a run of moves took more than one step");
    // The other LFOs keep the defaults.
    assert_eq!(nav.tracks[0].lfo_curves.as_ref().unwrap()[1], Curve::default());
}

/// A held point moves between its neighbours, on the grid with snap, finer
/// without; the grid cycles.
#[test]
fn a_point_moves_on_the_grid_between_its_neighbours() {
    // A triangle: the middle point at 0.5, its neighbours at 0 and 1.
    let mut nav = nav_on(lfo_param(0, lfo::SHAPE));
    nav.write_knobs(&[(lfo_param(0, lfo::SHAPE), Shape::Triangle.knob())]);
    nav.open_curve();
    nav.walk_curve_point(1);
    nav.hold_curve_point();
    let at = |nav: &NavState| nav.lfo_curve(0).unwrap().points()[1].x;
    nav.move_curve_point(-40, 0);
    assert_eq!(at(&nav), 0.0, "the point passed its neighbour");
    nav.move_curve_point(1, 0);
    assert_eq!(at(&nav), 1.0 / 16.0, "a snapped move left the grid");
    nav.toggle_curve_snap();
    nav.move_curve_point(1, 0);
    assert!((at(&nav) - 1.0 / 16.0 - 1.0 / 128.0).abs() < 1e-6, "a fine move went {}", at(&nav) - 1.0 / 16.0);
    nav.cycle_curve_grid();
    assert_eq!(nav.curve_edit().map(|e| (e.snap, GRIDS[e.grid])), Some((true, 32)));
}

/// What the mouse does: a point near a place is found and picked up, a
/// point is added where empty space is clicked, a segment bends where it
/// is dragged.
#[test]
fn the_mouse_finds_adds_and_bends_by_place() {
    let mut nav = nav_on(lfo_param(0, lfo::SHAPE));
    nav.write_knobs(&[(lfo_param(0, lfo::SHAPE), Shape::Triangle.knob())]);
    nav.open_curve();
    assert_eq!(nav.curve_point_near(0.52, 0.9, 0.05), Some(1));
    assert_eq!(nav.curve_point_near(0.25, 0.0, 0.05), None, "found a point in empty space");
    nav.add_curve_point_at(0.75, 0.5);
    let curve = nav.lfo_curve(0).unwrap();
    assert_eq!(curve.points()[2], Point::new(0.75, 0.5, 0.0));
    assert_eq!(nav.curve_edit().map(|e| (e.point, e.held)), Some((2, true)), "the new point is not held");
    nav.put_curve_point(0.8, -0.25);
    assert_eq!(nav.lfo_curve(0).unwrap().points()[2], Point::new(0.8125, -0.25, 0.0));
    nav.bend_curve_at(0.3, 3);
    assert!((nav.lfo_curve(0).unwrap().points()[0].bend - 0.15).abs() < 1e-6);
}

/// `a` adds a point on the curve midway, the cursor onto it; `d` takes one
/// away and never the last; `,` and `.` bend; Esc lets go, then leaves.
#[test]
fn points_are_added_deleted_and_bent() {
    let mut nav = nav_on(lfo_param(1, lfo::SHAPE));
    nav.open_curve();
    let before = nav.lfo_curve(1).unwrap();
    nav.add_curve_point();
    let after = nav.lfo_curve(1).unwrap();
    assert_eq!(after.points().len(), before.points().len() + 1);
    let added = after.points()[1];
    assert_eq!(nav.curve_edit().unwrap().point, 1);
    assert!((f64::from(added.y) - before.level(f64::from(added.x))).abs() < 1e-6, "the new point is off the curve");
    nav.bend_curve_point(true);
    assert!(nav.lfo_curve(1).unwrap().points()[1].bend > 0.0);
    for _ in 0..40 {
        nav.delete_curve_point();
    }
    assert_eq!(nav.lfo_curve(1).unwrap().points().len(), 1, "the last point went");
    nav.hold_curve_point();
    nav.back_out_of_curve();
    assert!(nav.curve_edit().is_some(), "esc left rather than letting go");
    nav.back_out_of_curve();
    assert_eq!(nav.curve_edit(), None);
}
