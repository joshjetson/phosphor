//! Automation going with the music when a stretch of the song moves: a
//! section swapped or stamped on the ruler, the loop editor's `y`, `x` and
//! `p`. A lane's points in the stretch travel with its notes, and the
//! curve outside the stretch is left as it was — each edge keeps its value
//! by a point laid there — so a chorus moved takes its filter sweep along
//! and the verse after it is not touched.

use super::{Lane, Param, Point};
use crate::state::NavState;

/// One lane's share of a lifted stretch: the track by identity (its mixer
/// id), the control by the words it is saved under, and the points with
/// their ticks from the stretch's start — led by one at the start holding
/// the value the curve had there, and closed by one at the last tick.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionLane {
    pub track_id: usize,
    pub param: Param,
    pub points: Vec<Point>,
}

impl Lane {
    /// The curve over `start..end`, ticks from `start`: the points inside,
    /// led and closed by the values at the two edges, so the stretch laid
    /// elsewhere is the shape it was here. `None` with no points.
    #[must_use]
    pub fn lift(&self, start: i64, end: i64) -> Option<Vec<Point>> {
        let head = self.position_at(start)?;
        let mut out = self.copy_range(start, end);
        if out.first().is_none_or(|p| p.tick > 0) {
            let mut point = Point::new(0, head);
            point.hold = self.param.steps();
            out.insert(0, point);
        }
        let last = (end - start - 1).max(0);
        if out.last().is_some_and(|p| p.tick < last) {
            let mut point = Point::new(last, self.position_at(end - 1).unwrap_or(head));
            point.hold = self.param.steps();
            out.push(point);
        }
        Some(out)
    }

    /// The points in `start..end` taken away, the curve either side kept:
    /// what was there at each edge stays there.
    pub fn cut(&mut self, start: i64, end: i64) {
        let (Some(head), Some(tail)) = (self.position_at(start), self.position_at(end)) else { return };
        self.clear_range(start, end);
        self.write(start, head);
        self.write(end, tail);
    }

    /// `points` (ticks from zero) laid at `at` over the `len` ticks they
    /// came from, replacing what was there; the curve after the stretch
    /// carries on from the value it had.
    /// The curve before the stretch keeps its shape too: a point on the
    /// tick before it holds the value it had, so the stretch's own first
    /// value does not pull the line before it.
    pub fn lay(&mut self, at: i64, len: i64, points: &[Point]) {
        let tail = self.position_at(at + len);
        let head = (at > 0).then(|| self.position_at(at - 1)).flatten();
        self.paste(at, len, points);
        if let Some(tail) = tail.filter(|_| self.point_at(at + len).is_none()) {
            self.write(at + len, tail);
        }
        if let Some(head) = head.filter(|_| self.point_at(at - 1).is_none()) {
            self.write(at - 1, head);
        }
    }
}

impl NavState {
    /// Every lane's share of `start..end`, on every track that takes lanes.
    #[must_use]
    pub fn yank_lanes(&self, start: i64, end: i64) -> Vec<SectionLane> {
        let mut out = Vec::new();
        for track in self.tracks.iter().filter(|t| super::takes_lanes(t)) {
            let Some(track_id) = track.mixer_id else { continue };
            for lane in track.automation.iter() {
                if let Some(points) = lane.lift(start, end) {
                    out.push(SectionLane { track_id, param: lane.param, points });
                }
            }
        }
        out
    }

    /// Every lane's points in `start..end` taken away, the curve either
    /// side kept.
    pub fn remove_lanes(&mut self, start: i64, end: i64) {
        for track in &mut self.tracks {
            for i in 0..track.automation.len() {
                if track.automation.get(i).is_some_and(|l| !l.points.is_empty()) {
                    if let Some(lane) = track.automation.get_mut(i) {
                        lane.cut(start, end);
                    }
                }
            }
        }
    }

    /// `lanes` laid at `at` over the `len` ticks they came from, each on
    /// its own track's lane for the same control — made, with no points,
    /// where the track has none now. A track deleted since takes nothing.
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
            if let Some(lane) = track.automation.get_mut(index) {
                lane.lay(at, len, &part.points);
            }
        }
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn a_lifted_stretch_keeps_its_shape_and_the_outside_is_untouched() {
        let mut l = lane(&[(0, 0.0), (1000, 1.0), (2000, 0.0)]);
        let lifted = l.lift(500, 1500).unwrap();
        assert_eq!(lifted.first().map(|p| (p.tick, p.position)), Some((0, 0.5)));
        assert_eq!(lifted.iter().map(|p| p.tick).collect::<Vec<_>>(), [0, 500, 999]);
        // Laid over 3000..4000: the curve before 3000 and from 4000 on is
        // as it was.
        let before = (l.position_at(2999), l.position_at(4000), l.position_at(5000));
        l.lay(3000, 1000, &lifted);
        assert_eq!((l.position_at(2999), l.position_at(4000), l.position_at(5000)), before);
        assert!((l.position_at(3500).unwrap() - 1.0).abs() < 1e-6, "the peak travelled");
    }

    #[test]
    fn a_cut_keeps_each_edges_value() {
        let mut l = lane(&[(0, 0.0), (1000, 1.0), (2000, 0.0)]);
        l.cut(500, 1500);
        assert_eq!(l.position_at(500), Some(0.5));
        assert_eq!(l.position_at(1500), Some(0.5));
        assert_eq!(l.position_at(2000), Some(0.0));
        assert!(l.point_at(1000).is_none());
    }
}
