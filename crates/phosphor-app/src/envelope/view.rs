//! The automation view's state: whether the tracks pane shows lanes, where
//! the cursor is on one, what is held and copied, and the once-a-frame
//! follow. UI-free; the tracks pane draws and drives it.

use super::follow::Follow;
use super::Point;

/// The automation view, kept with the screen's state.
#[derive(Debug, Default)]
pub struct View {
    /// `A` on the tracks pane: every automated track, and the cursor's,
    /// shows a lane under its row.
    pub open: bool,
    /// The cursor is on the lane row under the cursor's track, rather than
    /// on the track's own row.
    pub on_lane: bool,
    /// The lane has the keys: `-- AUTOMATION --`.
    pub editing: bool,
    /// The lane cursor, in song ticks.
    pub cursor: i64,
    /// The point Enter holds, by its index on the lane: `h/l` move it,
    /// `j/k` set it.
    pub held: Option<usize>,
    /// What `y` copied: the points, their ticks from the start of the span,
    /// and how long the span is.
    pub copied: Option<(Vec<Point>, i64)>,
    /// The pane's first row is the lane of the track at the scroll, its
    /// track's row scrolled off above.
    pub scroll_on_lane: bool,
    pub follow: Follow,
}
