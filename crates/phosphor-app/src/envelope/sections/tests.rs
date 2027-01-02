use super::*;
use phosphor_core::modulation::Target;

fn lane(points: &[(i64, f32)]) -> Lane {
    Lane {
        param: Param::Control(Target::Pan),
        points: points.iter().map(|&(t, p)| Point::new(t, p)).collect(),
        made_on: None,
        param_id: None,
        unknown_maker: None,
        overridden: false,
        seen: None,
    }
}

/// The furthest `a` strays from `b` over `ticks`, read as the engine
/// reads, a quarter tick apart.
fn worst(a: &Lane, b: &Lane, ticks: impl Iterator<Item = i64>) -> f32 {
    ticks
        .flat_map(|t| (0..4).map(move |q| t as f64 + q as f64 / 4.0))
        .map(|t| (position_at(&a.points, t).unwrap() - position_at(&b.points, t).unwrap()).abs())
        .fold(0.0, f32::max)
}

#[test]
fn a_held_step_split_at_an_edge_still_holds() {
    let mut original = lane(&[(0, 0.2), (1000, 0.8), (2000, 0.3)]);
    original.points[0].hold = true;
    let lifted = original.lift(500, 1500).unwrap();
    assert!(lifted[0].hold, "the edge point takes the hold of the segment it splits");
    assert_eq!(lifted[0].position, 0.2);
    let mut moved = original.clone();
    moved.lay(3000, 1000, &lifted);
    assert_eq!(worst(&moved, &original, (0..2999).chain(4000..6000)), 0.0, "the curve outside moved");
    // Laid back where it came from, it is the curve it was.
    let mut back = original.clone();
    back.lay(500, 1000, &lifted);
    assert!(worst(&back, &original, 0..3000) < 1e-6);
}

#[test]
fn a_bent_segment_split_keeps_its_shape() {
    for bend in [-1.0, -0.7, -0.3, 0.3, 0.7, 1.0] {
        let mut original = lane(&[(0, 0.0), (1920, 1.0), (3840, 0.2)]);
        original.points[0].bend = bend;
        original.points[1].bend = -bend;
        for at in [1, 300, 960, 1500, 1919, 2500] {
            let mut split = original.clone();
            cut_at(&mut split.points, at);
            let off = worst(&split, &original, 0..4000);
            assert!(off <= SPLIT_TOLERANCE, "bend {bend} split at {at}: {off} off the curve");
            assert!(split.points.len() <= original.points.len() + 8, "bend {bend} at {at}: {} points", split.points.len());
        }
        // Lifted from inside the bend and laid elsewhere: outside the
        // stretch the curve is as it was, inside it is the shape it had.
        let lifted = original.lift(400, 2400).unwrap();
        let mut moved = original.clone();
        moved.lay(5000, 2000, &lifted);
        let outside = worst(&moved, &original, (0..4999).chain(7000..8000));
        assert!(outside <= SPLIT_TOLERANCE, "bend {bend}: the curve outside moved by {outside}");
        let shape = (0..1999)
            .map(|t| (moved.position_at(5000 + t).unwrap() - original.position_at(400 + t).unwrap()).abs())
            .fold(0.0f32, f32::max);
        assert!(shape <= SPLIT_TOLERANCE, "bend {bend}: the moved stretch strays {shape}");
    }
}

#[test]
fn a_lane_the_stretch_does_not_touch_stays_bit_for_bit() {
    // Level across 1000..2000: no point inside, no slope across.
    let original = lane(&[(0, 0.0), (500, 0.6), (2500, 0.6), (3000, 1.0)]);
    assert!(!original.touched(1000, 2000));
    let mut cut = original.clone();
    cut.cut(1000, 2000);
    assert_eq!(cut.points, original.points, "a cut through nothing added points");
    // A flat share of the same value laid there changes nothing either.
    let flat = vec![Point::new(0, 0.6)];
    let mut track = crate::state::TrackState::new("synth", 0, false, phosphor_core::project::TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(crate::state::InstrumentType::Synth);
    track.mixer_id = Some(7);
    track.automation.add(original.clone());
    let mut nav = crate::state::NavState::new(vec![track]);
    let part = SectionLane { track_id: 7, param: original.param, points: flat, flat: true };
    nav.paste_lanes(&[part], 1000, 1000);
    assert_eq!(nav.tracks[0].automation.get(0).unwrap().points, original.points);
    // A sloping segment across the stretch does touch it.
    assert!(lane(&[(0, 0.0), (3000, 1.0)]).touched(1000, 2000));
}

/// A stretch laid whose first value is not the curve's there: the step on
/// the tick before it must not flatten the curve after the stretch. A ramp
/// from 0 to 1 over 0..4000, a level 0.9 laid on 1000..2000: at 3000 the
/// ramp still reads 0.75. Straight, the curve outside is exact to the last
/// bit of rounding; bent, within the split tolerance.
#[test]
fn a_laid_head_that_differs_leaves_the_curve_after_the_stretch() {
    for bend in [0.0, 0.8, -0.8] {
        let mut original = lane(&[(0, 0.0), (4000, 1.0)]);
        original.points[0].bend = bend;
        let laid = [Point::new(0, 0.9), Point::new(999, 0.9)];
        let mut moved = original.clone();
        moved.lay(1000, 1000, &laid);
        let off = worst(&moved, &original, (0..999).chain(2000..5000));
        let allowed = if bend == 0.0 { 1e-6 } else { SPLIT_TOLERANCE };
        assert!(off <= allowed, "bend {bend}: the curve outside the stretch moved by {off}");
        assert!((moved.position_at(1500).unwrap() - 0.9).abs() < 1e-6, "bend {bend}: the stretch was not laid");
    }
}

/// Twenty edits a few ticks apart in one bent stretch — each splitting the
/// pieces the one before it fitted — keep the curve within the tolerance
/// of the one first drawn: the error does not pile up.
#[test]
fn twenty_splits_near_one_spot_stay_within_tolerance() {
    for bend in [-1.0, -0.6, 0.6, 1.0] {
        let mut original = lane(&[(0, 0.0), (3840, 1.0)]);
        original.points[0].bend = bend;
        let mut edited = original.clone();
        for n in 0..20 {
            cut_at(&mut edited.points, 900 + n * 37);
        }
        let off = worst(&edited, &original, 0..3840);
        assert!(off <= SPLIT_TOLERANCE, "bend {bend}: twenty splits strayed {off}");
    }
}

/// A split's cost is bounded whatever the segment: over every bend and a
/// segment a hundred thousand ticks long, it draws at most
/// [`MOST_PIECES`] pieces, each found by a fixed number of trials — so it
/// is counted in pieces, not timed.
#[test]
fn a_split_costs_a_bounded_time() {
    for bend in [-1.0, -0.5, 0.5, 1.0] {
        for at in [1, 25_000, 50_000, 99_999] {
            let mut l = lane(&[(0, 0.0), (100_000, 1.0)]);
            l.points[0].bend = bend;
            cut_at(&mut l.points, at);
            // Past the segment's two ends: the pieces drawn again, the
            // split among them.
            let added = l.points.len() - 2;
            assert!(added as i64 <= MOST_PIECES, "bend {bend} at {at}: a split drew {added} points");
        }
    }
}

#[test]
fn a_cut_keeps_the_curve_either_side() {
    let mut l = lane(&[(0, 0.0), (1000, 1.0), (2000, 0.0)]);
    let original = l.clone();
    l.cut(500, 1500);
    assert!(worst(&l, &original, (0..500).chain(1500..2500)) < 1e-6);
    assert!(l.point_at(1000).is_none());
}
