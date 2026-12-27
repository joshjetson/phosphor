//! The highway's perspective: where a moment in the window ahead sits on
//! the screen, and how wide the lanes are there.
//!
//! The road runs away from the player: the hit line is near, the end of the
//! window far. Depth `t` is the share of the window ahead, 0 at the hit line
//! and 1 at the far end; a thing at depth `t` is drawn `1 / (1 + K·t)` of
//! its near size, and at the height a pinhole would put it — so the near
//! beats get more rows than the far ones, as on a road, and the lanes
//! narrow toward the top. Both maps are exact inverses, so a note's lower
//! edge reaches the hit line on the tick the playhead reaches its start.

/// How strongly the road recedes: the far end is drawn at `1 / (1 + K)`
/// of the near width — a little under half.
const K: f64 = 1.2;

/// The share of the highway's height, from the hit line up, at which depth
/// `t` (0..=1) is drawn.
pub(super) fn rise(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * (1.0 + K) / (1.0 + K * t)
}

/// The depth drawn at the share `u` of the highway's height: [`rise`]
/// turned round.
pub(super) fn depth_at(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    u / (1.0 + K - K * u)
}

/// How wide the road is at depth `t`, as a share of its near width.
pub(super) fn scale(t: f64) -> f64 {
    1.0 / (1.0 + K * t.clamp(0.0, 1.0))
}

/// The road across one row: its centre and its near width, in columns.
#[derive(Debug, Clone, Copy)]
pub(super) struct Road {
    pub centre: f64,
    pub near_width: f64,
    pub lanes: usize,
}

impl Road {
    /// The left and right edges of lane `lane` at depth `t`, in columns.
    pub(super) fn lane(self, lane: usize, t: f64) -> (f64, f64) {
        let width = self.near_width * scale(t);
        let left = self.centre - width / 2.0;
        let each = width / self.lanes.max(1) as f64;
        (left + each * lane as f64, left + each * (lane + 1) as f64)
    }

    /// The road's own edges at depth `t`.
    pub(super) fn edges(self, t: f64) -> (f64, f64) {
        let width = self.near_width * scale(t);
        (self.centre - width / 2.0, self.centre + width / 2.0)
    }
}

/// How high above the hit line, in rows of a highway `rows` tall, a moment
/// `ahead` ticks from the playhead is drawn in a window `window` ticks
/// long: 0 on the hit line, `rows` at the far end, clamped to the road.
pub(super) fn height_of(ahead: i64, window: i64, rows: f64) -> f64 {
    rows * rise(ahead as f64 / window.max(1) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two maps undo each other, climb, and pin both ends.
    #[test]
    fn rise_and_depth_are_inverses() {
        assert_eq!(rise(0.0), 0.0);
        assert!((rise(1.0) - 1.0).abs() < 1e-12);
        let mut last = -1.0;
        for i in 0..=100 {
            let t = f64::from(i) / 100.0;
            assert!((depth_at(rise(t)) - t).abs() < 1e-9, "depth {t}");
            assert!(rise(t) > last, "rise does not climb at {t}");
            last = rise(t);
        }
        // Near beats take more rows than far ones.
        assert!(rise(0.25) > 0.25);
    }

    /// A note's lower edge is on the hit line exactly when the playhead
    /// reaches its start, and above it a tick before.
    #[test]
    fn a_note_lands_on_the_hit_line_with_the_playhead() {
        let window = 3840;
        assert_eq!(height_of(0, window, 20.0), 0.0);
        assert!(height_of(1, window, 20.0) > 0.0);
        assert!((height_of(window, window, 20.0) - 20.0).abs() < 1e-9);
        assert_eq!(height_of(-200, window, 20.0), 0.0, "a started note is clamped to the line");
    }

    /// The lanes tile the road at every depth and narrow toward the top.
    #[test]
    fn lanes_tile_the_road_and_narrow() {
        let road = Road { centre: 13.0, near_width: 26.0, lanes: 5 };
        for t in [0.0, 0.5, 1.0] {
            let (l, r) = road.edges(t);
            assert!((road.lane(0, t).0 - l).abs() < 1e-9 && (road.lane(4, t).1 - r).abs() < 1e-9);
            for i in 0..4 {
                assert!((road.lane(i, t).1 - road.lane(i + 1, t).0).abs() < 1e-9);
            }
        }
        let near = road.edges(0.0);
        let far = road.edges(1.0);
        assert!(far.1 - far.0 < (near.1 - near.0) * 0.5);
    }
}
