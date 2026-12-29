//! An audio clip's fade handles under the mouse: the top row's cell at a
//! fade's knee — the top corner when there is none, the seam on a
//! crossfade — pressed and dragged sets the fade's length, live, to the
//! grid line under the pointer (or, snap off, the tick), through the same
//! edit the fades mode's keys make (`App::write_fade`). One undo step a
//! drag; Esc calls it off, as any drag.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::state::TrackElement;
use crate::ui::hit::{Edge, Target};
use phosphor_app::state::audio_fade::{self, FadeEnd};
use phosphor_core::fade::Fade;

impl App {
    /// A press on a fade handle: the clip selected as a click selects it —
    /// a selection it is part of kept, so the drag fades them all — and
    /// hold of the fade for the drag.
    pub(super) fn press_fade(&mut self, target: Target, event: &MouseEvent, track: usize, clip: usize) {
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
        self.take_hold(target, event, (tick, was));
    }

    /// The pointer moved with a fade handle held: the fade's knee to the
    /// grid line under it — a crossfade grows both ways from its seam.
    pub(super) fn drag_fade(&mut self, grab: &mut Grab) {
        let Target::FadeHandle(track, clip, edge) = grab.target else { return };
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
