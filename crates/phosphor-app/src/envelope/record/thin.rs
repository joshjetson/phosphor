//! A recorded stream of moves made into few points: Ramer–Douglas–Peucker
//! over the places a knob was seen at, measured up and down the travel.
//!
//! A knob turned by hand sends a place every few milliseconds; drawn as it
//! came, a lane would hold thousands of points that say no more than a few
//! dozen. The thinning keeps the first and the last, and between them only
//! the points the line through the kept ones would miss by more than
//! [`TOLERANCE`] — so a sweep comes out as a handful of points and a key's
//! jump, which the line would miss by the whole jump, stays a jump.
//!
//! Measured up and down, not square to the line: a tick and a place on the
//! travel are not the same unit, and what the ear hears is how far the
//! control is from where it should be at that moment. Run on the screen's
//! side when a write ends, never on the audio thread; a loop over a stack
//! rather than recursion, so a long take cannot run the stack out.

use super::super::Point;

/// How far, as a share of the control's travel, the thinned line may stray
/// from what was played: half of one percent — the split tolerance the
/// section moves keep ([`super::super::sections::SPLIT_TOLERANCE`]).
pub const TOLERANCE: f32 = super::super::sections::SPLIT_TOLERANCE;

/// The points of `raw` (in tick order) a straight line through them keeps
/// within `tolerance` of every one: the first, the last and the corners.
#[must_use]
pub fn thin(raw: &[Point], tolerance: f32) -> Vec<Point> {
    if raw.len() <= 2 {
        return raw.to_vec();
    }
    let mut keep = vec![false; raw.len()];
    keep[0] = true;
    keep[raw.len() - 1] = true;
    let mut spans = vec![(0, raw.len() - 1)];
    while let Some((a, b)) = spans.pop() {
        let Some((far, off)) = farthest(raw, a, b) else { continue };
        if off > tolerance {
            keep[far] = true;
            spans.push((a, far));
            spans.push((far, b));
        }
    }
    raw.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// The point strictly between `a` and `b` farthest from the line joining
/// them, and how far, measured up and down the travel.
fn farthest(raw: &[Point], a: usize, b: usize) -> Option<(usize, f32)> {
    let (pa, pb) = (raw[a], raw[b]);
    let span = (pb.tick - pa.tick) as f64;
    (a + 1..b)
        .map(|i| {
            let t = if span > 0.0 { ((raw[i].tick - pa.tick) as f64 / span) as f32 } else { 0.0 };
            let line = pa.position + (pb.position - pa.position) * t;
            (i, (raw[i].position - line).abs())
        })
        .max_by(|x, y| x.1.total_cmp(&y.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(list: &[(i64, f32)]) -> Vec<Point> {
        list.iter().map(|&(t, p)| Point::new(t, p)).collect()
    }

    #[test]
    fn a_straight_sweep_is_two_points() {
        let raw: Vec<Point> = (0..500).map(|i| Point::new(i * 10, i as f32 / 499.0)).collect();
        let thinned = thin(&raw, TOLERANCE);
        assert_eq!(thinned.len(), 2, "{thinned:?}");
        assert_eq!((thinned[0].tick, thinned[1].tick), (0, 4990));
    }

    #[test]
    fn a_curve_stays_within_the_tolerance_everywhere() {
        let raw: Vec<Point> = (0..2000).map(|i| Point::new(i, (i as f32 / 300.0).sin() * 0.5 + 0.5)).collect();
        let thinned = thin(&raw, TOLERANCE);
        assert!(thinned.len() < 200, "{} points kept", thinned.len());
        for p in &raw {
            let at = phosphor_core::envelope::position_at(&thinned, p.tick as f64).unwrap();
            assert!((at - p.position).abs() <= TOLERANCE + 1e-6, "at {}: {at} for {}", p.tick, p.position);
        }
    }

    #[test]
    fn a_key_jump_stays_a_jump() {
        let raw = pts(&[(0, 0.2), (99, 0.2), (100, 0.4), (200, 0.4)]);
        let thinned = thin(&raw, TOLERANCE);
        assert_eq!(thinned.iter().map(|p| p.tick).collect::<Vec<_>>(), [0, 99, 100, 200]);
    }

    #[test]
    fn short_streams_come_back_as_they_were() {
        assert!(thin(&[], TOLERANCE).is_empty());
        let one = pts(&[(5, 0.3)]);
        assert_eq!(thin(&one, TOLERANCE), one);
    }
}
