//! Automation envelopes: a control's travel drawn over the song.
//!
//! An envelope is a list of breakpoints, each a moment of the song (a tick,
//! so a tempo change carries the curve with the bars) and a place on the
//! control's own travel — the knob position 0 to 1, as an LFO swings it —
//! so a fader ramp is drawn and heard in decibels and a cutoff sweep in
//! octaves. Between two points the control travels along the segment the
//! left one starts: straight, bent (a bend of −1 to 1), or held until the
//! next point (a step). Before the first point and after the last the value
//! holds.
//!
//! Everything here is pure arithmetic over a sorted list, shared by the
//! engine (each block, through a [`Cursor`] that walks forward), the screen
//! (drawing a lane) and the tests, so the curve drawn is the one heard.
//! What the engine is sent for a track — [`Envelopes`] — lives here too:
//! the lanes that play, each already resolved to its control and taper.

use std::sync::Arc;

use crate::modulation::{Target, Taper};

/// The most lanes one track plays. A fixed number, so the engine's room for
/// their cursors is made with the track and never grows.
pub const MAX_LANES: usize = 64;

/// One breakpoint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Where in the song, in ticks.
    pub tick: i64,
    /// Where on the control's travel, 0 to 1.
    pub position: f32,
    /// How the segment from here to the next point bends: 0 is straight,
    /// up to 1 rises (or falls) early, down to −1 late.
    pub bend: f32,
    /// The segment from here holds this value until the next point: a step.
    pub hold: bool,
}

impl Point {
    /// A straight point at `tick`, `position` along the travel.
    #[must_use]
    pub fn new(tick: i64, position: f32) -> Self {
        Self { tick, position: position.clamp(0.0, 1.0), bend: 0.0, hold: false }
    }
}

/// How far along a segment `t` (0 to 1) of the way through puts the
/// control, for a segment bent by `bend`: a power curve whose exponent is
/// four to the size of the bend, late for a bend down and turned end for
/// end for a bend up — so the two mirror each other through the segment's
/// middle and the ends stay where the points are.
#[must_use]
pub fn shaped(t: f32, bend: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let bend = bend.clamp(-1.0, 1.0);
    if bend == 0.0 {
        return t;
    }
    let exponent = 4f32.powf(bend.abs());
    if bend < 0.0 {
        t.powf(exponent)
    } else {
        1.0 - (1.0 - t).powf(exponent)
    }
}

/// The position on the segment from `a` to `b` at `tick`, which lies
/// between them.
fn on_segment(a: &Point, b: &Point, tick: f64) -> f32 {
    if a.hold {
        return a.position;
    }
    let span = (b.tick - a.tick) as f64;
    if span <= 0.0 {
        return b.position;
    }
    let t = ((tick - a.tick as f64) / span) as f32;
    a.position + (b.position - a.position) * shaped(t, a.bend)
}

/// The position with `after` points at or before `tick` — the count a
/// search or a cursor finds.
fn at_count(points: &[Point], after: usize, tick: f64) -> Option<f32> {
    match after {
        0 => points.first().map(|p| p.position),
        n if n >= points.len() => points.last().map(|p| p.position),
        n => Some(on_segment(&points[n - 1], &points[n], tick)),
    }
}

/// How many of `points` are at or before `tick`: a binary search.
fn count_at_or_before(points: &[Point], tick: f64) -> usize {
    points.partition_point(|p| p.tick as f64 <= tick)
}

/// The position `points` hold at `tick`; `None` for an empty list. A binary
/// search, for the screen and anything that asks once.
#[must_use]
pub fn position_at(points: &[Point], tick: f64) -> Option<f32> {
    at_count(points, count_at_or_before(points, tick), tick)
}

/// A place in a point list that the engine walks forward block by block, so
/// reading a lane is a comparison or two rather than a search. A jump back
/// (the loop going round, the playhead moved) or a long jump forward is one
/// binary search: bounded, and nothing allocated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    /// How many points are at or before the tick last read.
    after: usize,
}

/// How many points a cursor walks over before it searches instead.
const WALK: usize = 4;

impl Cursor {
    /// The position at `tick`, the cursor moved there.
    pub fn position(&mut self, points: &[Point], tick: f64) -> Option<f32> {
        let n = points.len();
        let mut after = self.after.min(n);
        if after > 0 && points[after - 1].tick as f64 > tick {
            after = count_at_or_before(points, tick);
        } else {
            let mut walked = 0;
            while after < n && points[after].tick as f64 <= tick {
                after += 1;
                walked += 1;
                if walked > WALK {
                    after = count_at_or_before(points, tick);
                    break;
                }
            }
        }
        self.after = after;
        at_count(points, after, tick)
    }
}

/// What a lane moves: one of the controls an LFO can be on, or the track's
/// mute — a switch, its lane all steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Param {
    Control(Target),
    Mute,
}

impl Param {
    /// Whether the lane holds between points whatever its points say: a
    /// switch has no travel between on and off.
    #[must_use]
    pub fn steps(self) -> bool {
        matches!(self, Self::Mute)
    }

    /// Whether this is the track's own strip — fader, pan, a send, mute —
    /// which plays on a frozen track.
    #[must_use]
    pub fn is_strip(self) -> bool {
        match self {
            Self::Control(target) => target.is_strip(),
            Self::Mute => true,
        }
    }
}

/// Whether a mute lane's `position` says muted: the upper half.
#[must_use]
pub fn is_muted(position: f32) -> bool {
    position >= 0.5
}

/// One lane as the engine plays it: its control, resolved to where it is
/// now; its points; the control's taper, which turns a position into the
/// control's value; and the control's setting — what the player set, put
/// back when the lane goes.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineLane {
    pub param: Param,
    pub points: Arc<[Point]>,
    pub taper: Taper,
    pub base: f32,
}

impl EngineLane {
    /// The control's value at knob position `position`: through the taper,
    /// or, for mute, the position itself (1 muted, 0 not).
    #[must_use]
    pub fn value(&self, position: f32) -> f32 {
        match self.param {
            Param::Control(_) => self.taper.value(position),
            Param::Mute => f32::from(u8::from(is_muted(position))),
        }
    }
}

/// Every lane a track plays, sent whole whenever one changes. At most
/// [`MAX_LANES`]; the engine plays the first that many of a longer list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Envelopes {
    pub lanes: Vec<EngineLane>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(list: &[(i64, f32)]) -> Vec<Point> {
        list.iter().map(|&(t, p)| Point::new(t, p)).collect()
    }

    #[test]
    fn a_line_between_two_points_and_holds_outside_them() {
        let p = pts(&[(100, 0.2), (200, 0.6)]);
        assert_eq!(position_at(&p, 0.0), Some(0.2), "before the first point it holds");
        assert_eq!(position_at(&p, 100.0), Some(0.2));
        assert!((position_at(&p, 150.0).unwrap() - 0.4).abs() < 1e-6, "halfway is halfway");
        assert_eq!(position_at(&p, 200.0), Some(0.6));
        assert_eq!(position_at(&p, 9999.0), Some(0.6), "after the last point it holds");
        assert_eq!(position_at(&[], 5.0), None);
    }

    #[test]
    fn a_held_segment_is_a_step_and_two_points_at_one_tick_jump() {
        let mut p = pts(&[(0, 0.0), (100, 1.0)]);
        p[0].hold = true;
        assert_eq!(position_at(&p, 99.0), Some(0.0));
        assert_eq!(position_at(&p, 100.0), Some(1.0));
        let jump = pts(&[(0, 0.0), (50, 0.0), (50, 1.0), (100, 1.0)]);
        assert_eq!(position_at(&jump, 49.0), Some(0.0));
        assert_eq!(position_at(&jump, 50.0), Some(1.0), "the later of two points at one tick wins");
    }

    #[test]
    fn a_bend_keeps_its_ends_and_mirrors() {
        for bend in [-1.0, -0.5, 0.0, 0.3, 1.0] {
            assert_eq!(shaped(0.0, bend), 0.0);
            assert!((shaped(1.0, bend) - 1.0).abs() < 1e-6);
        }
        assert!(shaped(0.5, 0.5) > 0.5, "a bend up rises early");
        assert!(shaped(0.5, -0.5) < 0.5, "a bend down rises late");
        let up = shaped(0.25, 0.7);
        let down = 1.0 - shaped(0.75, -0.7);
        assert!((up - down).abs() < 1e-5, "the two bends mirror: {up} {down}");
    }

    #[test]
    fn the_cursor_reads_what_the_search_reads_forward_back_and_far() {
        let p: Vec<Point> = (0..200).map(|i| Point::new(i * 10, ((i * 37) % 100) as f32 / 100.0)).collect();
        let mut cursor = Cursor::default();
        let ticks: Vec<f64> = (0..3000)
            .map(f64::from)
            .chain([1500.0, 3.0, 1999.0, -50.0, 5000.0, 0.0])
            .chain((0..400).map(|i| f64::from(i) * 4.9))
            .collect();
        for tick in ticks {
            assert_eq!(cursor.position(&p, tick), position_at(&p, tick), "at {tick}");
        }
    }

    #[test]
    fn a_cursor_survives_a_shorter_list() {
        let long = pts(&[(0, 0.0), (10, 0.5), (20, 1.0), (30, 0.0)]);
        let mut cursor = Cursor::default();
        assert_eq!(cursor.position(&long, 35.0), Some(0.0));
        let short = pts(&[(0, 0.25)]);
        assert_eq!(cursor.position(&short, 35.0), Some(0.25));
        assert_eq!(cursor.position(&[], 35.0), None);
    }

    #[test]
    fn a_mute_lane_is_on_or_off() {
        let lane = EngineLane {
            param: Param::Mute,
            points: Arc::from(pts(&[(0, 1.0)])),
            taper: Taper::Linear { min: 0.0, max: 1.0 },
            base: 0.0,
        };
        assert_eq!(lane.value(0.7), 1.0);
        assert_eq!(lane.value(0.2), 0.0);
        assert!(Param::Mute.steps() && Param::Mute.is_strip());
        assert!(!Param::Control(Target::Instrument(3)).is_strip());
    }
}
