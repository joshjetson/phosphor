//! A drawn cycle: up to thirty-two breakpoints across one turn of an LFO,
//! each bent toward the next. What a drawable LFO plays, and what its
//! editor draws, one reading for both.
//!
//! A point is a place in the cycle (0..1), a level (−1..1) and a bend for
//! the segment that leaves it: nothing is a straight line, more eases in
//! (slow, then fast), less eases out (fast, then slow). Points are kept in
//! order of place; two at the same place are a jump. The last segment runs
//! from the last point round to the first point's level one cycle on, so
//! the cycle joins itself.
//!
//! Fixed size and `Copy`: a curve is handed to the audio thread whole and
//! read there without allocating.

/// The most points a curve holds.
pub const MAX_POINTS: usize = 32;

/// How far a bend of 1 eases a segment: the exponent of its power curve is
/// `2^(BEND_OCTAVES · bend)`.
const BEND_OCTAVES: f32 = 4.0;

/// One breakpoint.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Where in the cycle, 0..1.
    pub x: f32,
    /// The level there, −1..1.
    pub y: f32,
    /// How the segment to the next point bends, −1..1; 0 is straight.
    pub bend: f32,
}

impl Point {
    #[must_use]
    pub const fn new(x: f32, y: f32, bend: f32) -> Self {
        Self { x, y, bend }
    }
}

/// A cycle of breakpoints; see the module notes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    points: [Point; MAX_POINTS],
    count: usize,
}

impl Default for Curve {
    /// A triangle: up from the middle, down through it, back.
    fn default() -> Self {
        Self::new(&[Point::new(0.0, 0.0, 0.0), Point::new(0.25, 1.0, 0.0), Point::new(0.75, -1.0, 0.0)])
    }
}

impl Curve {
    /// A curve through `points` — kept in order of place, each clamped to
    /// the cycle and the level range, the first thirty-two only; with none,
    /// a flat line at nothing.
    #[must_use]
    pub fn new(points: &[Point]) -> Self {
        let mut curve = Self { points: [Point::default(); MAX_POINTS], count: 0 };
        for p in points.iter().take(MAX_POINTS) {
            curve.points[curve.count] =
                Point { x: p.x.clamp(0.0, 1.0), y: p.y.clamp(-1.0, 1.0), bend: p.bend.clamp(-1.0, 1.0) };
            curve.count += 1;
        }
        if curve.count == 0 {
            curve.count = 1;
        }
        curve.points[..curve.count].sort_by(|a, b| a.x.total_cmp(&b.x));
        curve
    }

    /// The points, in order of place.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points[..self.count]
    }

    /// The segment `phase` (0..1) falls in: the last point at or before
    /// it, or the last point of all before the first (the wrap). A binary
    /// search over at most thirty-two points, once a control tick.
    #[must_use]
    pub fn segment_at(&self, phase: f64) -> usize {
        let at = phase as f32;
        let after = self.points().partition_point(|p| p.x <= at);
        after.checked_sub(1).unwrap_or(self.count - 1)
    }

    /// The level at `phase` (wrapped into 0..1), −1..1.
    #[must_use]
    pub fn level(&self, phase: f64) -> f64 {
        let phase = phase.rem_euclid(1.0);
        let i = self.segment_at(phase);
        let from = self.points[i];
        // The segment ends at the next point, or round at the first.
        let (to_x, to_y) = match self.points().get(i + 1) {
            Some(next) => (f64::from(next.x), next.y),
            None => (f64::from(self.points[0].x) + 1.0, self.points[0].y),
        };
        // Before the first point, the wrap segment's place is a cycle back.
        let x = if phase < f64::from(from.x) { phase + 1.0 } else { phase };
        let width = to_x - f64::from(from.x);
        if width <= 0.0 {
            return f64::from(to_y);
        }
        let t = ((x - f64::from(from.x)) / width).clamp(0.0, 1.0);
        f64::from(from.y) + f64::from(to_y - from.y) * bent(t, from.bend)
    }
}

/// `t` (0..1) along a segment bent by `bend`: a power curve whose exponent
/// is `2^(4·bend)`, straight at 0, ending where a straight line ends.
#[must_use]
pub fn bent(t: f64, bend: f32) -> f64 {
    if bend == 0.0 {
        return t;
    }
    t.powf(f64::from((BEND_OCTAVES * bend).exp2()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The curve passes through every point exactly, bends or not, and the
    /// last segment joins the cycle back to the first point.
    #[test]
    fn the_curve_passes_through_its_points() {
        let points = [Point::new(0.1, 0.5, 0.3), Point::new(0.4, -0.8, -0.6), Point::new(0.7, 1.0, 0.0)];
        let curve = Curve::new(&points);
        for p in &points {
            assert!((curve.level(f64::from(p.x)) - f64::from(p.y)).abs() < 1e-6, "{p:?}");
        }
        // Halfway round the wrap, straight: between 1.0 at 0.7 and 0.5 at 1.1.
        assert!((curve.level(0.9) - 0.75).abs() < 1e-6, "{}", curve.level(0.9));
        assert!((curve.level(0.0) - 0.625).abs() < 1e-6, "{}", curve.level(0.0));
        assert_eq!(curve.level(1.4), curve.level(0.4), "the cycle does not repeat");
    }

    /// A bend eases a segment one way or the other and never leaves the
    /// line's two ends; two points at one place are a jump.
    #[test]
    fn a_bend_eases_and_a_shared_place_jumps() {
        let straight = Curve::new(&[Point::new(0.0, -1.0, 0.0), Point::new(1.0, 1.0, 0.0)]);
        let eased_in = Curve::new(&[Point::new(0.0, -1.0, 0.5), Point::new(1.0, 1.0, 0.0)]);
        let eased_out = Curve::new(&[Point::new(0.0, -1.0, -0.5), Point::new(1.0, 1.0, 0.0)]);
        assert!(eased_in.level(0.5) < straight.level(0.5) && straight.level(0.5) < eased_out.level(0.5));
        assert!((straight.level(0.25) + 0.5).abs() < 1e-6);
        // A square: high, a jump at half way, low to the end, a jump back.
        let square = Curve::new(&[
            Point::new(0.0, 1.0, 0.0),
            Point::new(0.5, 1.0, 0.0),
            Point::new(0.5, -1.0, 0.0),
            Point::new(1.0, -1.0, 0.0),
        ]);
        assert_eq!(square.level(0.49), 1.0);
        assert_eq!(square.level(0.5), -1.0);
        assert_eq!(square.level(0.99), -1.0);
        assert_eq!(square.level(1.0), 1.0, "the cycle did not jump back");
    }

    /// Points arrive in any order and any range and are kept in order,
    /// inside it, thirty-two at most; none at all is a flat line.
    #[test]
    fn points_are_kept_in_order_and_range() {
        let curve = Curve::new(&[Point::new(0.8, 3.0, 0.0), Point::new(-1.0, 0.0, 9.0), Point::new(0.3, -0.2, 0.0)]);
        let xs: Vec<f32> = curve.points().iter().map(|p| p.x).collect();
        assert_eq!(xs, vec![0.0, 0.3, 0.8]);
        assert_eq!(curve.points()[2].y, 1.0);
        assert_eq!(curve.points()[0].bend, 1.0);
        let many: Vec<Point> = (0..40).map(|i| Point::new(i as f32 / 40.0, 0.0, 0.0)).collect();
        assert_eq!(Curve::new(&many).points().len(), MAX_POINTS);
        assert_eq!(Curve::new(&[]).level(0.3), 0.0);
    }
}
