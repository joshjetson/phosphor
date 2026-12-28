//! The edits a lane takes, UI-free: a point set, moved, bent, held or
//! taken away; a stretch of points copied, pasted over or cleared; a ramp
//! drawn in one stroke. Every one keeps the points in tick order with at
//! most one point on a tick, and every place on the travel between 0 and 1.
//!
//! [`Lane::write`] is also the door a knob recorded into a lane will come
//! through (roadmap item 2): one point at a tick, replacing what was there.

use super::{Lane, Point};

/// How far a bend moves for one press of `,` or `.`.
pub const BEND_STEP: f32 = 0.1;

impl Lane {
    /// The point on `tick` exactly, if there is one.
    #[must_use]
    pub fn point_at(&self, tick: i64) -> Option<usize> {
        self.points.binary_search_by_key(&tick, |p| p.tick).ok()
    }

    /// The first point in `start..end`, if any: the one under a cursor
    /// whose cell covers that stretch.
    #[must_use]
    pub fn point_in(&self, start: i64, end: i64) -> Option<usize> {
        let at = self.points.partition_point(|p| p.tick < start);
        self.points.get(at).filter(|p| p.tick < end.max(start + 1)).map(|_| at)
    }

    /// The place on the travel the lane holds at `tick`; `None` with no
    /// points.
    #[must_use]
    pub fn position_at(&self, tick: i64) -> Option<f32> {
        super::position_at(&self.points, tick as f64)
    }

    /// A point at `tick` at `position`, replacing one on that tick (its
    /// bend and hold kept). Answers where it is. A switch's lane — mute —
    /// holds every segment: it has no travel between its two places.
    pub fn write(&mut self, tick: i64, position: f32) -> usize {
        let position = position.clamp(0.0, 1.0);
        let at = match self.points.binary_search_by_key(&tick, |p| p.tick) {
            Ok(at) => {
                self.points[at].position = position;
                at
            }
            Err(at) => {
                self.points.insert(at, Point::new(tick, position));
                at
            }
        };
        if self.param.steps() {
            self.points[at].hold = true;
        }
        at
    }

    /// Point `index` moved to `tick` and `position`, kept between its
    /// neighbours in time so the order holds. Answers where it landed.
    pub fn move_point(&mut self, index: usize, tick: i64, position: f32) -> Option<usize> {
        let lo = index.checked_sub(1).and_then(|i| self.points.get(i)).map_or(i64::MIN, |p| p.tick + 1);
        let hi = self.points.get(index + 1).map_or(i64::MAX, |p| p.tick - 1);
        let point = self.points.get_mut(index)?;
        point.tick = tick.clamp(lo.min(hi), hi.max(lo)).max(0);
        point.position = position.clamp(0.0, 1.0);
        Some(index)
    }

    /// Point `index` taken away.
    pub fn remove_point(&mut self, index: usize) -> Option<Point> {
        (index < self.points.len()).then(|| self.points.remove(index))
    }

    /// The segment leaving point `index` bent `steps` of [`BEND_STEP`];
    /// a held segment stops holding. Answers the bend it has now — `None`
    /// on a switch's lane, which only holds.
    pub fn bend(&mut self, index: usize, steps: i32) -> Option<f32> {
        if self.param.steps() {
            return None;
        }
        let point = self.points.get_mut(index)?;
        point.hold = false;
        let bend = ((point.bend / BEND_STEP).round() as i32 + steps).clamp(-10, 10);
        point.bend = bend as f32 * BEND_STEP;
        Some(point.bend)
    }

    /// The segment leaving point `index` holds its value to the next
    /// point, or stops holding. Answers whether it holds now — `None` on a
    /// switch's lane, which always holds.
    pub fn toggle_hold(&mut self, index: usize) -> Option<bool> {
        if self.param.steps() {
            return None;
        }
        let point = self.points.get_mut(index)?;
        point.hold = !point.hold;
        Some(point.hold)
    }

    /// The points in `start..end`, their ticks counted from `start`: what
    /// a copy keeps.
    #[must_use]
    pub fn copy_range(&self, start: i64, end: i64) -> Vec<Point> {
        self.points
            .iter()
            .filter(|p| (start..end).contains(&p.tick))
            .map(|p| Point { tick: p.tick - start, ..*p })
            .collect()
    }

    /// Every point in `start..end` taken away. Answers how many.
    pub fn clear_range(&mut self, start: i64, end: i64) -> usize {
        let before = self.points.len();
        self.points.retain(|p| !(start..end).contains(&p.tick));
        before - self.points.len()
    }

    /// `copied` (ticks counted from zero, as [`Lane::copy_range`] keeps
    /// them) laid at `at`, replacing every point in the `span` ticks it
    /// covers.
    pub fn paste(&mut self, at: i64, span: i64, copied: &[Point]) {
        self.clear_range(at, at + span.max(1));
        for p in copied {
            let index = self.write(at + p.tick, p.position);
            self.points[index].bend = p.bend;
            self.points[index].hold |= p.hold;
        }
    }

    /// A straight ramp from `from` to `to` (tick and place each), drawn in
    /// one stroke: the points between taken away, a point at each end.
    pub fn ramp(&mut self, from: (i64, f32), to: (i64, f32)) {
        let (a, b) = if from.0 <= to.0 { (from, to) } else { (to, from) };
        self.clear_range(a.0, b.0 + 1);
        let first = self.write(a.0, a.1);
        self.points[first].bend = 0.0;
        self.points[first].hold = self.param.steps();
        if b.0 != a.0 {
            self.write(b.0, b.1);
        }
    }

    /// The point before `tick`, and the one after it: where `H` and `L`
    /// jump to.
    #[must_use]
    pub fn neighbours(&self, tick: i64) -> (Option<usize>, Option<usize>) {
        let before = self.points.partition_point(|p| p.tick < tick);
        let after = self.points.partition_point(|p| p.tick <= tick);
        (before.checked_sub(1), (after < self.points.len()).then_some(after))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Param;
    use super::*;

    fn lane(points: &[(i64, f32)]) -> Lane {
        Lane {
            param: Param::Control(phosphor_core::modulation::Target::Pan),
            points: points.iter().map(|&(t, p)| Point::new(t, p)).collect(),
            made_on: None,
            param_id: None,
            unknown_maker: None,
            overridden: false,
            seen: None,
        }
    }

    fn ticks(lane: &Lane) -> Vec<i64> {
        lane.points.iter().map(|p| p.tick).collect()
    }

    #[test]
    fn a_write_keeps_the_order_and_one_point_a_tick() {
        let mut l = lane(&[(0, 0.0), (100, 1.0)]);
        assert_eq!(l.write(50, 0.5), 1);
        assert_eq!(l.write(50, 0.7), 1, "the same tick is the same point");
        assert_eq!(ticks(&l), [0, 50, 100]);
        assert_eq!(l.points[1].position, 0.7);
        l.write(200, 3.0);
        assert_eq!(l.points[3].position, 1.0, "held to the travel");
    }

    #[test]
    fn a_moved_point_stays_between_its_neighbours() {
        let mut l = lane(&[(0, 0.0), (100, 1.0), (200, 0.5)]);
        l.move_point(1, 500, 0.2);
        assert_eq!(ticks(&l), [0, 100 + 99, 200], "not past the next one");
        l.move_point(1, -50, 0.2);
        assert_eq!(ticks(&l), [0, 1, 200], "not past the last one");
        l.move_point(0, -10, 0.0);
        assert_eq!(l.points[0].tick, 0, "never before the song");
    }

    #[test]
    fn a_bend_steps_and_a_hold_switches() {
        let mut l = lane(&[(0, 0.0), (100, 1.0)]);
        assert!((l.bend(0, 3).unwrap() - 0.3).abs() < 1e-6);
        assert!((l.bend(0, 20).unwrap() - 1.0).abs() < 1e-6, "held at a full bend");
        assert_eq!(l.toggle_hold(0), Some(true));
        assert!(l.bend(0, -1).is_some());
        assert!(!l.points[0].hold, "bending a held segment lets it go");
    }

    #[test]
    fn copy_and_paste_carry_their_shape_and_replace_what_they_cover() {
        let mut l = lane(&[(0, 0.0), (100, 0.5), (150, 0.8), (300, 1.0)]);
        let copied = l.copy_range(100, 200);
        assert_eq!(copied.iter().map(|p| p.tick).collect::<Vec<_>>(), [0, 50]);
        l.paste(250, 100, &copied);
        assert_eq!(ticks(&l), [0, 100, 150, 250, 300], "the point at 300 was under the span");
        assert_eq!(l.points[4].position, 0.8);
    }

    #[test]
    fn a_ramp_clears_between_its_ends() {
        let mut l = lane(&[(0, 0.0), (100, 0.5), (150, 0.8), (300, 1.0)]);
        l.ramp((200, 0.9), (90, 0.1));
        assert_eq!(ticks(&l), [0, 90, 200, 300]);
        assert_eq!(l.points[1].position, 0.1);
        assert_eq!(l.clear_range(0, 1000), 4);
    }

    #[test]
    fn a_mute_lane_only_holds() {
        let mut l = Lane { param: Param::Mute, ..lane(&[]) };
        let at = l.write(0, 1.0);
        assert!(l.points[at].hold, "every segment of a switch holds");
        assert_eq!(l.bend(at, 1), None);
        assert_eq!(l.toggle_hold(at), None);
    }

    #[test]
    fn neighbours_and_the_point_under_a_cell() {
        let l = lane(&[(0, 0.0), (100, 0.5), (200, 1.0)]);
        assert_eq!(l.neighbours(100), (Some(0), Some(2)));
        assert_eq!(l.neighbours(150), (Some(1), Some(2)));
        assert_eq!(l.neighbours(500), (Some(2), None));
        assert_eq!(l.point_in(90, 110), Some(1));
        assert_eq!(l.point_in(101, 199), None);
        assert_eq!(l.point_at(200), Some(2));
    }
}
