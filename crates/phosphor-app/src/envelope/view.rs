//! The automation view's state: whether the tracks pane shows lanes, where
//! the cursor is on one, what is held and copied, and the once-a-frame
//! follow. UI-free; the tracks pane draws and drives it.

use super::follow::Follow;
use super::Point;

/// The automation view, kept with the screen's state.
#[derive(Debug, Default)]
pub struct View {
    /// `A` on the tracks pane: every track that takes lanes shows one
    /// under its row.
    pub open: bool,
    /// The track whose lane row has the cursor, by mixer id — the cursor
    /// is on it while that track is the cursor's. An identity, not a row,
    /// so a track put in above, or the cursor moved by a click, never
    /// lands it on another track's lane.
    pub lane_row: Option<usize>,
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
    /// The stretch a "delete points?" question asks about, waiting for the
    /// answer: the brace, or the whole lane.
    pub clearing: Option<(i64, i64)>,
    /// The control picker, while it is up (`c`).
    pub picker: Option<super::picker::Picker>,
    /// The track at the scroll whose own row is scrolled off above, its
    /// lane the pane's first row — by mixer id, as `lane_row` is.
    pub scroll_lane: Option<usize>,
    pub follow: Follow,
    /// Knob moves recorded into the lanes while armed and playing.
    pub record: super::record::Recorder,
}
