//! Automation going with the music when a stretch of the song moves: a
//! section swapped or stamped on the ruler, the loop editor's `y`, `x` and
//! `p`. A lane's curve in the stretch travels with its notes, and the curve
//! outside the stretch is left as it was.
//!
//! **The edges.** A stretch rarely starts on a point: its edge falls inside
//! a segment. The segment is split there into two that draw the very same
//! curve — the new point at the edge takes the value the curve has there
//! and the hold of the segment it splits. A bent segment's power curve is
//! its own shape again from its slow end (the part from the left point for
//! a bend down, the part to the right point for a bend up), so that half
//! keeps the bend exactly; the other half is drawn again in as few bent
//! pieces as keep it within [`SPLIT_TOLERANCE`] of the curve everywhere.
//!
//! **What is touched.** A lane takes part only where the stretch touches
//! its curve: a point inside it, or a sloping segment across it. Any other
//! lane is left bit for bit as it was — lifted only as the value it holds
//! there (a flat share), which goes down elsewhere only where it differs
//! from what the curve already holds.

use super::{Lane, Param, Point};
use crate::state::NavState;
use phosphor_core::envelope::position_at;

/// How far, as a share of a control's travel, a split segment's halves may
/// stray from the curve they replace: half of one percent.
pub const SPLIT_TOLERANCE: f32 = 0.005;

/// What the pieces are fitted to: a margin inside [`SPLIT_TOLERANCE`] for
/// what falls between the places they are checked at.
const FIT_TARGET: f32 = 0.004;

/// The most pieces a split half is drawn again in. The steepest bend fits
/// within the target in eight; the cap keeps a split on a long segment
/// from searching on past what any curve needs.
const MOST_PIECES: i64 = 64;

/// One lane's share of a lifted stretch: the track by identity (its mixer
/// id), the control, and the points with their ticks from the stretch's
/// start — led by one at the start holding the value the curve had there,
/// and closed by one at the last tick. `flat` when the curve only holds a
/// value across the stretch.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionLane {
    pub track_id: usize,
    pub param: Param,
    pub points: Vec<Point>,
    pub flat: bool,
}

/// Whether `[start, end)` touches the curve: a point inside, or a segment
/// across it that slopes.
fn touched(points: &[Point], start: i64, end: i64) -> bool {
    let n = points.partition_point(|p| p.tick < start);
    if points.get(n).is_some_and(|p| p.tick < end) {
        return true;
    }
    n > 0 && n < points.len() && !points[n - 1].hold && points[n - 1].position != points[n].position
}

/// The value the segment from `a` to `b` has at `tick`, as the engine
/// reads it.
fn on(a: &Point, b: &Point, tick: f64) -> f32 {
    position_at(&[*a, *b], tick).unwrap_or(a.position)
}

/// A point on `tick` that leaves the curve as it was: nothing where one is
/// there already; before the first point or after the last, one holding
/// the value the curve holds; inside a segment, the segment split. Also
/// where a recorded write meets the curve it replaces ([`super::record`]).
pub(super) fn cut_at(points: &mut Vec<Point>, tick: i64) {
    let n = points.partition_point(|p| p.tick < tick);
    if points.get(n).is_some_and(|p| p.tick == tick) {
        return;
    }
    if n == 0 || n == points.len() {
        // The curve is level out there: a level point keeps it so.
        if let Some(value) = position_at(points, tick as f64) {
            points.insert(n, Point::new(tick, value));
        }
        return;
    }
    let (a, b) = (points[n - 1], points[n]);
    let value = on(&a, &b, tick as f64);
    // Straight, held or level: the two halves are the same kind of
    // segment, exactly — the new point takes the hold of the one split.
    if a.hold || a.bend == 0.0 || a.position == b.position {
        points.insert(n, Point { hold: a.hold, ..Point::new(tick, value) });
        return;
    }
    if a.bend < 0.0 {
        // Late: the part from `a` is the same curve again; the part after
        // the split is drawn again.
        let pieces = fit(&a, &b, tick, b.tick);
        points.splice(n..n, pieces);
    } else {
        // Early: the part to `b` is the same curve again; the part before
        // the split is drawn again, from `a` on.
        let mut pieces = fit(&a, &b, a.tick, tick);
        let mut split = Point::new(tick, value);
        split.bend = a.bend;
        pieces.push(split);
        points.splice(n - 1..n, pieces);
    }
}

/// The part of the segment `a`–`b` from `from` to `to` drawn again as bent
/// pieces, each starting at a point on the curve: the fewest (one, two,
/// four … up to [`MOST_PIECES`], or one a tick) that keep within
/// [`FIT_TARGET`] of it. Answers the pieces' starting points, `from` first,
/// `to` left out.
fn fit(a: &Point, b: &Point, from: i64, to: i64) -> Vec<Point> {
    let span = (to - from).max(1);
    let most = span.min(MOST_PIECES);
    let mut count = 1i64;
    loop {
        let ticks: Vec<i64> = (0..=count).map(|i| from + span * i / count).collect();
        let mut pieces = Vec::with_capacity(ticks.len());
        let mut worst = 0.0f32;
        for pair in ticks.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            if q <= p {
                continue;
            }
            let (bend, error) = best_bend(a, b, p, q);
            worst = worst.max(error);
            let mut point = Point::new(p, on(a, b, p as f64));
            point.bend = bend;
            pieces.push(point);
        }
        if worst <= FIT_TARGET || count >= most {
            return pieces;
        }
        count = (count * 2).min(most);
    }
}

/// The bend that draws the segment `a`–`b` between ticks `p` and `q`
/// closest to the curve, and how far it strays at worst — a coarse search
/// over the bends, then a fine one around the best.
fn best_bend(a: &Point, b: &Point, p: i64, q: i64) -> (f32, f32) {
    const SAMPLES: usize = 24;
    let (vp, vq) = (on(a, b, p as f64), on(a, b, q as f64));
    let wanted: [f32; SAMPLES] = std::array::from_fn(|i| on(a, b, p as f64 + (q - p) as f64 * (i + 1) as f64 / (SAMPLES + 1) as f64));
    let error = |bend: f32| {
        (0..SAMPLES)
            .map(|i| {
                let t = (i + 1) as f32 / (SAMPLES + 1) as f32;
                (vp + (vq - vp) * phosphor_core::envelope::shaped(t, bend) - wanted[i]).abs()
            })
            .fold(0.0f32, f32::max)
    };
    // Twenty-one bends a tenth apart, then a golden-section search in the
    // tenth either side of the best: a bounded number of trials, so a
    // split costs the same whatever the segment.
    let (coarse, _) = (-10..=10)
        .map(|i| i as f32 / 10.0)
        .map(|bend| (bend, error(bend)))
        .fold((0.0, f32::MAX), |best, this| if this.1 < best.1 { this } else { best });
    let ratio = (5f32.sqrt() - 1.0) / 2.0;
    let (mut lo, mut hi) = ((coarse - 0.1).max(-1.0), (coarse + 0.1).min(1.0));
    for _ in 0..GOLDEN_TRIALS {
        let (x1, x2) = (hi - ratio * (hi - lo), lo + ratio * (hi - lo));
        if error(x1) < error(x2) {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    let bend = (lo + hi) / 2.0;
    (bend, error(bend))
}

/// How many times the golden-section search narrows its bracket: a tenth
/// of a bend down to a few millionths.
const GOLDEN_TRIALS: usize = 24;

impl Lane {
    /// Whether `[start, end)` touches the lane's curve.
    #[must_use]
    pub fn touched(&self, start: i64, end: i64) -> bool {
        touched(&self.points, start, end)
    }

    /// The curve over `start..end`, ticks from `start`: the points inside,
    /// led by one at the start and closed by one at the last tick, each
    /// edge splitting its segment so the stretch is the shape it was here.
    /// `None` with no points.
    #[must_use]
    pub fn lift(&self, start: i64, end: i64) -> Option<Vec<Point>> {
        if self.points.is_empty() {
            return None;
        }
        let last = (end - 1).max(start);
        let mut points = self.points.clone();
        cut_at(&mut points, start);
        cut_at(&mut points, last);
        Some(points.into_iter().filter(|p| (start..=last).contains(&p.tick)).map(|p| Point { tick: p.tick - start, ..p }).collect())
    }

    /// The curve in `start..end` taken away, the curve either side as it
    /// was: each edge split, a straight line across the gap. A lane the
    /// stretch does not touch is left as it is.
    pub fn cut(&mut self, start: i64, end: i64) {
        if !self.touched(start, end) {
            return;
        }
        cut_at(&mut self.points, start);
        cut_at(&mut self.points, end);
        self.points.retain(|p| p.tick <= start || p.tick >= end);
        if let Some(at) = self.point_at(start) {
            let held = self.param.steps();
            let point = &mut self.points[at];
            point.bend = 0.0;
            point.hold = held;
        }
    }

    /// `points` (ticks from zero, as [`Lane::lift`] gives them) laid at
    /// `at` over the `len` ticks they came from, replacing the curve
    /// there; the curve before `at` and from `at + len` on is as it was —
    /// each edge split, and a step on the tick before `at` where the laid
    /// curve starts somewhere else.
    pub fn lay(&mut self, at: i64, len: i64, points: &[Point]) {
        let Some(head) = points.first().map(|p| p.position) else { return };
        let tail = points.last().map_or(head, |p| p.position);
        let end = at + len;
        let before = position_at(&self.points, at as f64);
        let after_last = self.points.last().is_none_or(|p| p.tick < end);
        let held_after = position_at(&self.points, end as f64);
        // Both edges split while the curve is still whole; only then the
        // step before `at` — held before the end was split, it would have
        // flattened the curve on past the stretch.
        cut_at(&mut self.points, at);
        // Past the last point the curve holds its value: a point at the end
        // keeps it only where the laid curve ends somewhere else.
        if !(after_last && held_after == Some(tail)) {
            cut_at(&mut self.points, end);
        }
        if at > 0 && before.is_some_and(|v| v != head) {
            cut_at(&mut self.points, at - 1);
            if let Some(i) = self.point_at(at - 1) {
                self.points[i].hold = true;
            }
        }
        self.points.retain(|p| !(at..end).contains(&p.tick));
        let start = self.points.partition_point(|p| p.tick < at);
        let laid = points.iter().filter(|p| (0..len).contains(&p.tick)).map(|p| Point { tick: p.tick + at, ..*p });
        self.points.splice(start..start, laid);
    }
}

impl NavState {
    /// Every lane's share of `start..end`, on every track that takes lanes:
    /// the lanes it touches, and the value every other lane with points
    /// holds there.
    #[must_use]
    pub fn yank_lanes(&self, start: i64, end: i64) -> Vec<SectionLane> {
        let mut out = Vec::new();
        for track in self.tracks.iter().filter(|t| super::takes_lanes(t)) {
            let Some(track_id) = track.mixer_id else { continue };
            for lane in track.automation.iter() {
                let flat = !lane.touched(start, end);
                let points = if flat {
                    lane.points.first().map(|_| vec![Point { hold: lane.param.steps(), ..Point::new(0, lane.position_at(start).unwrap_or(0.0)) }])
                } else {
                    lane.lift(start, end)
                };
                if let Some(points) = points {
                    out.push(SectionLane { track_id, param: lane.param, points, flat });
                }
            }
        }
        out
    }

    /// Every lane's curve in `start..end` taken away, the curve either
    /// side kept; lanes the stretch does not touch are left as they are.
    pub fn remove_lanes(&mut self, start: i64, end: i64) {
        for track in &mut self.tracks {
            for i in 0..track.automation.len() {
                if track.automation.get(i).is_some_and(|l| l.touched(start, end)) {
                    if let Some(lane) = track.automation.get_mut(i) {
                        lane.cut(start, end);
                    }
                }
            }
        }
    }

    /// `lanes` laid at `at` over the `len` ticks they came from, each on
    /// its own track's lane for the same control — made, with no points,
    /// where the track has none now. A track deleted since takes nothing;
    /// a flat share goes down only where the curve there differs from it.
    pub fn paste_lanes(&mut self, lanes: &[SectionLane], at: i64, len: i64) {
        for part in lanes {
            let Some(track) = self.tracks.iter_mut().find(|t| t.mixer_id == Some(part.track_id)) else { continue };
            let index = match track.automation.find(part.param) {
                Some(index) => index,
                None => {
                    let lane = Lane::on(track, part.param);
                    let Some(index) = track.automation.add(lane) else { continue };
                    index
                }
            };
            let holds = |lane: &Lane| {
                let value = part.points.first().map(|p| p.position);
                !lane.touched(at, at + len) && lane.position_at(at) == value
            };
            if part.flat && track.automation.get(index).is_some_and(holds) {
                continue;
            }
            if let Some(lane) = track.automation.get_mut(index) {
                lane.lay(at, len, &part.points);
            }
        }
    }
}

#[cfg(test)]
mod tests;
