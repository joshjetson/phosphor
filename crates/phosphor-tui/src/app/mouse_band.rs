//! A box drawn on the lanes: a press on an empty stretch of a lane and a
//! drag, across bars and across tracks, selects every clip it meets when
//! the button comes up — the rubber band of every arranger. A press let
//! go where it landed is the click it always was: the track selected, and
//! a double click there makes a clip.

use crossterm::event::MouseEvent;
use ratatui::layout::Rect;

use super::mouse_drag::Grab;
use super::*;
use crate::state::TrackElement;
use crate::ui::hit::Target;

impl App {
    /// A press on an empty stretch of track `track`'s lane: the click it
    /// always was, and the corner of a box.
    pub(super) fn press_band(&mut self, target: Target, event: &MouseEvent, track: usize) {
        self.click_track(track, TrackElement::Label, false);
        let Some(tick) = self.lane_tick(event.column) else { return };
        self.take_hold(target, event, (tick, track as i64));
    }

    /// The pointer moved with the box held: drawn from where it was
    /// pressed to the pointer, within the lanes.
    pub(super) fn drag_band(&mut self, grab: &mut Grab) {
        let Some((ruler, _)) = self.lane_view() else { return };
        let x = grab.at.0.clamp(ruler.x, ruler.right().saturating_sub(1));
        let (left, right) = (grab.pressed.0.min(x), grab.pressed.0.max(x));
        let (top, bottom) = (grab.pressed.1.min(grab.at.1), grab.pressed.1.max(grab.at.1));
        grab.band = Some(Rect::new(left, top, right - left + 1, bottom - top + 1));
    }

    /// The button come up on a box: the clips it meets selected.
    pub(super) fn drop_band(&mut self, grab: &Grab) {
        if grab.band.is_none() || !grab.travelled {
            return;
        }
        let from = (usize::try_from(grab.origin.1).unwrap_or(0), grab.origin.0);
        let to = self.track_under(grab.at).unwrap_or(from.0);
        let Some((ruler, _)) = self.lane_view() else { return };
        let x = grab.at.0.clamp(ruler.x, ruler.right().saturating_sub(1));
        let Some(tick) = self.lane_tick(x) else { return };
        // The box takes in the whole of the column the pointer is in.
        let (lo, hi) = (from.1.min(tick), from.1.max(tick));
        let column = self.lane_tick(x + 1).map_or(0, |next| next - tick).max(1);
        self.select_in_box((from.0, to), (lo, hi + column));
    }
}
