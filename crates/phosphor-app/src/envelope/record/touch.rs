//! One control being written: where the write began, what it has played,
//! and the lane as it was under it.
//!
//! **While it writes**, the lane holds what is being played: each move is
//! a point, the newest holding its value (a step to whatever comes next),
//! and the old points a little ahead of the playhead ([`AHEAD`]) are taken
//! off, so the engine — which reads the lane the follow sends it — holds
//! the hand's value rather than gliding toward the old curve before the
//! next frame writes again.
//!
//! **When it ends**, the stretch it wrote is laid again: the moves thinned
//! ([`super::thin`]), a point where it ended holding the last value, and
//! the way back to the lane as it was — a ramp over [`RETURN`] for a touch
//! let go, a jump for a stop or the loop's wrap — and every old point after
//! that put back as it was. So only what the hand moved changes.

use std::time::{Duration, Instant};

use phosphor_core::tempo_map::TempoMap;

use super::super::sections::cut_at;
use super::super::{Lane, Point};
use super::thin::{thin, TOLERANCE};

/// How far ahead of the playhead, in seconds, the old points are taken off
/// while a control is written: several frames' worth, so a slow frame
/// never lets the engine reach the old curve.
const AHEAD: f64 = 0.5;

/// How long, in seconds, a touch let go takes to ramp back to the lane:
/// Logic's ramp time.
pub const RETURN: f64 = 0.2;

/// Presses further apart than this are steps: the value held, then a
/// jump. Closer, a run of presses is a sweep, and the thinning ramps it.
pub const STEP_GAP: Duration = Duration::from_millis(150);

/// The most moves a write keeps before it thins what it has: a knob
/// turned for minutes stays a short list.
const MOST_MOVES: usize = 1024;

/// The tick `seconds` after `tick` on `map`.
fn after(map: &TempoMap, tick: i64, seconds: f64) -> i64 {
    map.tick_at_seconds(map.seconds_at(tick) + seconds).max(tick + 1)
}

/// One control being written.
#[derive(Debug, Clone)]
pub(super) struct Touch {
    /// The track, by mixer id, and the control.
    pub track: usize,
    pub param: super::super::Param,
    /// The lane's points before the write began, and the setting's place
    /// on the travel: what the lane goes back to after it.
    under: Vec<Point>,
    flat: f32,
    /// The moves, the first an anchor holding what was heard before.
    moves: Vec<Point>,
    /// The furthest tick the write has held through.
    pub reached: i64,
    /// How far ahead the old points are off.
    cleared_to: i64,
    /// When the control last moved.
    pub moved: Instant,
    /// It moved while a mouse button was down: the button coming up lets
    /// it go.
    pub grabbed: bool,
}

impl Touch {
    /// A write of `lane` beginning at `tick`, where `heard` (a place on the
    /// travel) was playing and the control moved to `to`. `flat` is the
    /// setting's place, what an empty lane goes back to.
    pub(super) fn begin(
        lane: &mut Lane,
        track: usize,
        (heard, flat): (f32, f32),
        (tick, to): (i64, f32),
        now: Instant,
        map: &TempoMap,
    ) -> Self {
        let mut moves = Vec::new();
        // The value heard up to the move, so the lane before it keeps it —
        // a move in bar 40 never drags its value back to bar 1.
        if tick > 0 {
            moves.push(Point::new(tick - 1, heard));
        }
        moves.push(Point::new(tick, to));
        let touch = Self {
            track,
            param: lane.param,
            under: lane.points.clone(),
            flat,
            moves,
            reached: tick,
            cleared_to: after(map, tick, AHEAD),
            moved: now,
            grabbed: false,
        };
        // The curve before the write kept exactly, bent or not: split where
        // the write begins.
        cut_at(&mut lane.points, touch.start());
        lane.clear_range(touch.start(), touch.cleared_to + 1);
        for p in &touch.moves {
            lane.write(p.tick, p.position);
        }
        touch.hold_newest(lane);
        touch
    }

    /// Where the write began.
    fn start(&self) -> i64 {
        self.moves.first().map_or(0, |p| p.tick)
    }

    /// The newest move.
    pub(super) fn last(&self) -> Point {
        self.moves.last().copied().unwrap_or_else(|| Point::new(0, self.flat))
    }

    /// The newest point on the lane holds its value until the next frame
    /// writes again; the one before slopes to it.
    fn hold_newest(&self, lane: &mut Lane) {
        if lane.param.steps() {
            return;
        }
        let n = self.moves.len();
        for (i, p) in self.moves.iter().enumerate().skip(n.saturating_sub(2)) {
            if let Some(at) = lane.point_at(p.tick) {
                lane.points[at].hold = i + 1 == n;
            }
        }
    }

    /// The control moved to `to` at `tick`, at or after the newest move.
    pub(super) fn move_to(&mut self, lane: &mut Lane, (tick, to): (i64, f32), now: Instant, map: &TempoMap) {
        let last = self.last();
        let tick = tick.max(last.tick);
        if tick == last.tick {
            if let Some(newest) = self.moves.last_mut() {
                newest.position = to;
            }
            lane.write(tick, to);
        } else {
            // A press after a pause is a step: the value held until it.
            if now.duration_since(self.moved) > STEP_GAP && tick - 1 > last.tick {
                self.moves.push(Point::new(tick - 1, last.position));
                lane.write(tick - 1, last.position);
            }
            self.moves.push(Point::new(tick, to));
            let ahead = after(map, tick, AHEAD);
            lane.clear_range(last.tick + 1, ahead.max(self.cleared_to) + 1);
            self.cleared_to = self.cleared_to.max(ahead);
            lane.write(tick, to);
        }
        // A switch's throws have nothing to thin.
        if self.moves.len() > MOST_MOVES && !lane.param.steps() {
            self.compact(lane);
        }
        self.hold_newest(lane);
        self.moved = now;
        self.reached = self.reached.max(tick);
    }

    /// A long write thinned as it goes: everything but the newest move,
    /// laid again.
    fn compact(&mut self, lane: &mut Lane) {
        let start = self.start();
        let Some(newest) = self.moves.pop() else { return };
        let mut kept = thin(&self.moves, TOLERANCE);
        kept.push(newest);
        lane.clear_range(start, newest.tick + 1);
        self.moves = kept;
        for p in &self.moves {
            lane.write(p.tick, p.position);
        }
    }

    /// Whether the playhead at `tick` carries this write on: not back
    /// before it (the loop went round, the playhead moved back) and not far
    /// past what it took off (a section jump, the playhead moved on) —
    /// either ends it where it got to, so no bar the song skipped is
    /// written over. A slow frame, under a second, carries on.
    pub(super) fn continues(&self, tick: i64, map: &TempoMap) -> bool {
        tick >= self.reached && tick <= after(map, self.cleared_to, AHEAD)
    }

    /// The playhead at `tick` with the control held: the old points ahead
    /// of it taken off. Answers whether it is ahead of the last look —
    /// whether the lane has to change — so a frame that moves nothing
    /// leaves the lanes' stamp alone.
    pub(super) fn needs_hold(&self, tick: i64, map: &TempoMap) -> bool {
        tick > self.reached && after(map, tick, AHEAD) > self.cleared_to
    }

    /// [`Self::needs_hold`]'s change, made on `lane`.
    pub(super) fn hold_through(&mut self, lane: &mut Lane, tick: i64, map: &TempoMap) {
        let ahead = after(map, tick, AHEAD);
        if ahead > self.cleared_to {
            lane.clear_range(self.cleared_to + 1, ahead + 1);
            self.cleared_to = ahead;
        }
        self.reached = self.reached.max(tick);
    }

    /// Only moving the furthest tick held through, nothing to take off.
    pub(super) fn reach(&mut self, tick: i64) {
        self.reached = self.reached.max(tick);
    }

    /// The write over, at `end`: its stretch laid again — the moves
    /// thinned, the last value held to `end`, then back to the lane as it
    /// was, by a ramp over [`RETURN`] (`ramp`, a touch let go) or at once.
    pub(super) fn finish(self, lane: &mut Lane, end: i64, ramp: bool, map: &TempoMap) {
        let last = self.last();
        let end = end.max(last.tick);
        let mut body = self.moves.clone();
        if end > last.tick {
            body.push(Point::new(end, last.position));
        }
        let steps = lane.param.steps();
        if !steps {
            body = thin(&body, TOLERANCE);
        }
        let back = if ramp && !steps { after(map, end, RETURN) } else { end + 1 };
        // Everything from the start to the old curve's next point after
        // what was taken off: the old segment there is laid again whole,
        // whatever was split of it while the write went on.
        let top = self.cleared_to.max(back);
        let edge = self.under.iter().find(|p| p.tick > top).map_or(i64::MAX, |p| p.tick);
        lane.clear_range(self.start(), edge);
        for p in &body {
            let at = lane.write(p.tick, p.position);
            lane.points[at].bend = 0.0;
            lane.points[at].hold = steps;
        }
        // Back on the old curve exactly, bent or not: it split where the
        // way back reaches it, and every point of it from there on.
        let mut rest = self.under;
        cut_at(&mut rest, back);
        // No curve under it: back to the setting — unless that is where
        // the write already ends, which needs no point.
        if rest.is_empty() && self.flat.to_bits() != last.position.to_bits() {
            lane.write(back, self.flat);
        }
        for p in rest.iter().filter(|p| p.tick >= back && p.tick < edge) {
            let at = lane.write(p.tick, p.position);
            lane.points[at].bend = p.bend;
            lane.points[at].hold |= p.hold;
        }
    }
}
