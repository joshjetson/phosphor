//! An audio clip's fade handles under the mouse: the top row's cell at a
//! fade's knee — the top corner when there is none, the seam on a
//! crossfade — pressed and dragged sets the fade's length, live, to the
//! grid line under the pointer (or, snap off, the tick), through the same
//! edit the fades mode's keys make (`App::write_fade`); dragged up or down
//! instead it steps the fade's shape, as j/k in the mode. The gain tag
//! between them (`ui::clip_gain`) drags the clip's gain as its view's j/k.
//! One undo step a drag; Esc calls it off, as any drag.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::{Axis, Grab};
use super::*;
use crate::state::TrackElement;
use crate::ui::hit::{Edge, Target};
use phosphor_app::state::audio_fade::{self, FadeEnd};
use phosphor_core::fade::Fade;

impl App {
    /// A press on a fade handle: the clip selected as a click selects it —
    /// a selection it is part of kept, so the drag fades them all — and
    /// hold of the fade for the drag.
    pub(super) fn press_fade(&mut self, target: Target, event: &MouseEvent, track: usize, clip: usize, double: bool) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        // Selecting a clip longer than the lanes show would turn them to
        // show it, moving the handle out from under the pointer mid-drag.
        self.mouse.hold_view = true;
        // A clip held for editing stays held: its other handle is still to
        // be reached.
        let held = self.nav.element_locked
            && self.nav.track_selected
            && self.nav.track_cursor == track
            && self.nav.track_element == TrackElement::Clip(clip);
        if !held {
            let selection = self.nav.selected_clips();
            let in_selection = selection.len() > 1 && selection.contains(&(track, clip));
            self.click_track(track, TrackElement::Clip(clip), false);
            if in_selection {
                self.nav.mark_clips(&selection);
            }
        }
        let Some(tick) = self.lane_tick(event.column) else { return };
        // Where the press landed and how long the fade was then: a
        // crossfade's handle sits on its seam, not at its length, so its
        // drag is counted from the press rather than read off the pointer.
        let end = if matches!(target, Target::FadeHandle(_, _, Edge::Left)) { FadeEnd::In } else { FadeEnd::Out };
        let was = self.nav.tracks.get(track).map_or(0, |t| audio_fade::fade_of(&t.clips, audio_fade::slot(&t.clips, clip, end)).ticks);
        self.take_hold(target, event, (tick, was)).double = double;
    }

    /// A press on a clip's gain tag: the clip selected as a click selects
    /// it, and hold of its gain for the drag.
    pub(super) fn press_gain(&mut self, target: Target, event: &MouseEvent, track: usize, clip: usize, double: bool) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        self.mouse.hold_view = true;
        if !(self.nav.track_cursor == track && self.nav.track_element == TrackElement::Clip(clip)) {
            self.click_track(track, TrackElement::Clip(clip), false);
        }
        self.take_hold(target, event, (0, 0)).double = double;
    }

    /// The gain tag dragged: a row up is the clip view's `k`, a row down
    /// its `j`.
    pub(super) fn drag_gain(&mut self, grab: &mut Grab) {
        let Target::ClipGain(_, clip) = grab.target else { return };
        let up = i64::from(grab.pressed.1) - i64::from(grab.at.1);
        let steps = up - grab.moved.1;
        if steps != 0 {
            grab.moved.1 = up;
            self.step_clip_gain(clip, steps as i32);
            self.fold_grab(grab);
        }
    }

    /// A fade handle's double click, let go where it was pressed: the
    /// clip held and the fades mode on that end, as Enter then `f` — the
    /// keys then at hand for the rest.
    pub(super) fn open_fades_at(&mut self, clip: usize, edge: Edge) {
        let held = self.nav.element_locked && self.nav.track_element == TrackElement::Clip(clip);
        if !held {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
        }
        if self.nav.fade_mode.is_none() && self.nav.element_locked {
            self.enter_fades(clip);
        }
        if let Some(mode) = self.nav.fade_mode.as_mut() {
            mode.end = if edge == Edge::Left { FadeEnd::In } else { FadeEnd::Out };
        }
    }

    /// The pointer moved with a fade handle held: the fade's knee to the
    /// grid line under it — a crossfade grows both ways from its seam.
    pub(super) fn drag_fade(&mut self, grab: &mut Grab) {
        let Target::FadeHandle(track, clip, edge) = grab.target else { return };
        // Sideways is the length, up and down the shape, as Logic's and
        // Reaper's fades drag — told by the first move off the press, so a
        // length drag drifting a row never bends the curve.
        let (dx, dy) = (i64::from(grab.at.0) - i64::from(grab.pressed.0), i64::from(grab.pressed.1) - i64::from(grab.at.1));
        if grab.axis.is_none() && (dx, dy) != (0, 0) {
            grab.axis = Some(if dy.abs() > dx.abs() { Axis::Up } else { Axis::Across });
        }
        if grab.axis == Some(Axis::Up) {
            let steps = dy - grab.moved.1;
            if steps != 0 {
                grab.moved.1 = dy;
                let end = if edge == Edge::Left { FadeEnd::In } else { FadeEnd::Out };
                self.step_fade_shape(clip, end, steps as i32);
                self.fold_grab(grab);
            }
            return;
        }
        let Some(raw) = self.lane_tick(grab.at.0) else { return };
        let at = self.grid_place(raw);
        let Some(clips) = self.nav.tracks.get(track).map(|t| t.clips.as_slice()) else { return };
        let Some(c) = clips.get(clip) else { return };
        let end = if edge == Edge::Left { FadeEnd::In } else { FadeEnd::Out };
        let slot = audio_fade::slot(clips, clip, end);
        let ticks = match end {
            // Rightwards widens it both ways from the seam, leftwards
            // narrows it, from the length it had when pressed.
            _ if slot.cross => grab.origin.1 + 2 * (at - self.grid_place(grab.origin.0)),
            FadeEnd::In => at - c.start_tick,
            FadeEnd::Out => c.end_tick() - at,
        };
        // Within the cell it was: nothing to write, or to say.
        if ticks.max(0) == audio_fade::fade_of(clips, slot).ticks {
            return;
        }
        self.write_fade(clip, end, "fade length", move |f| Fade { ticks: ticks.max(0), ..f });
        self.say_fade(clip, end);
        self.fold_grab(grab);
    }
}
