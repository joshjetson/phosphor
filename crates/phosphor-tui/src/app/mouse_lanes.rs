//! Clips on the lanes, the bar numbers over them and the loop brace, under
//! the mouse.
//!
//! A clip dragged by its body moves, by its right edge stretches, by its
//! left edge trims its front — held as Enter holds it and moved by the
//! same keys, a beat a press: h and l, Shift with H and L, Ctrl with h and
//! l. So a frozen track asks to be unfrozen, a looped clip will not be
//! trimmed, a linked clip's copies come along or the move is refused, and
//! a clip stops at its neighbour, each in the keys' own words.
//!
//! A click on one of the first ten sections' names is its jump, `'` and its
//! digit. The loop brace's ends drag along its grid, as h, l, H and L move
//! them, and its span slides it, as j and k do.

use std::sync::Arc;

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::mouse_drag::Grab;
use super::*;
use crate::state::TrackElement;
use crate::ui::hit::{BracePart, Edge, Target};

/// A bound on the grid steps one settle of a brace drag walks. The walk
/// stops on its own once the edge is at the pointer; the furthest a drag
/// can ask for — the widest zoom at the finest grid, 128 bars of 32nds —
/// is within it, so the edge always arrives in the one pass.
const BRACE_WALK: usize = 4096;

impl App {
    /// A press on a clip or one of its edges: the clip selected as a click
    /// selects it, and held for a drag.
    pub(super) fn press_clip(&mut self, target: Target, event: &MouseEvent, track: usize, clip: usize) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        self.click_track(track, TrackElement::Clip(clip), false);
        let selected = self.nav.track_selected && self.nav.track_cursor == track && self.nav.track_element == TrackElement::Clip(clip);
        let Some(tick) = self.lane_tick(event.column).filter(|_| selected) else { return };
        let held = self.nav.element_locked;
        // Alt or Ctrl on its body: a copy, dropped where the button comes
        // up. Ctrl as well as Alt because the Mac's terminals keep Option
        // for selecting text, and Ctrl is spare on the lanes.
        let copy = matches!(target, Target::Track(..))
            && event.modifiers.intersects(KeyModifiers::ALT | KeyModifiers::CONTROL);
        let grab = self.take_hold(target, event, (tick, 0));
        grab.copy = copy;
        // A clip already held stays held when the drag is over.
        grab.opened = !held && !copy;
    }

    /// The pointer moved with a clip held: the keys pressed for each beat
    /// between where the clip is and where the pointer has taken it — or,
    /// for a copy, its outline moved there to drop.
    pub(super) fn drag_clip(&mut self, grab: &mut Grab) {
        let Some(tick) = self.lane_tick(grab.at.0) else { return };
        let TrackElement::Clip(clip) = self.nav.track_element else { return };
        let ppq = Transport::PPQ;
        let wanted = ((tick - grab.origin.0) as f64 / ppq as f64).round() as i64;
        if grab.copy {
            return self.follow_copy(grab, clip, wanted);
        }
        let (key, modifiers) = match grab.target {
            Target::ClipEdge(_, _, Edge::Left) => ('h', KeyModifiers::CONTROL),
            Target::ClipEdge(_, _, Edge::Right) => ('H', KeyModifiers::SHIFT),
            _ => ('h', KeyModifiers::NONE),
        };
        let presses = wanted - grab.moved.0;
        if presses == 0 {
            return;
        }
        // Held as Enter holds it — which on a frozen track asks first.
        if !self.nav.element_locked {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
            if !self.nav.element_locked {
                return;
            }
        }
        let edge = |app: &Self| {
            let track = app.nav.current_track();
            let c = track.and_then(|t| t.clips.get(clip));
            c.map_or(0, |c| if key == 'H' { c.length_ticks } else { c.start_tick })
        };
        let before = edge(self);
        let code = match (key, presses > 0) {
            ('H', true) => 'L',
            ('H', false) => 'H',
            (_, true) => 'l',
            (_, false) => 'h',
        };
        for _ in 0..presses.abs() {
            self.press_code(KeyCode::Char(code), modifiers);
            self.fold_grab(grab);
        }
        // What the clip did, in beats, read back from it: a clip that met
        // its neighbour has gone no further, and the pointer coming back
        // brings it back from where it stopped.
        grab.moved.0 += ((edge(self) - before) as f64 / ppq as f64).round() as i64;
    }

    /// A press on the brace or a section's name. The bar numbers around
    /// them take no click: no key puts the playhead on a bar.
    pub(super) fn press_ruler(&mut self, target: Target, event: &MouseEvent) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        match target {
            // `'` and the section's digit — `0` for the tenth.
            Target::Section(index) => self.jump_to_section((index as u32 + 1) % 10),
            Target::Brace(_) => {
                let Some(tick) = self.lane_tick(event.column) else { return };
                let start = self.nav.loop_editor.start;
                self.take_hold(target, event, (tick, start));
            }
            _ => {}
        }
    }

    /// The pointer moved with the brace held: the edge walked along the
    /// brace's grid towards it, or the whole brace slid.
    pub(super) fn drag_brace(&mut self, grab: &mut Grab) {
        let Target::Brace(part) = grab.target else { return };
        let Some(tick) = self.lane_tick(grab.at.0) else { return };
        let to = match part {
            BracePart::Body => grab.origin.1 + tick - grab.origin.0,
            _ => tick,
        };
        for _ in 0..BRACE_WALK {
            let le = &self.nav.loop_editor;
            let at = if part == BracePart::End { le.end } else { le.start };
            let (map, step) = (Arc::clone(&self.nav.tempo), le.step);
            // Towards the grid line nearest the pointer.
            let (after, before) = (step.after(&map, at), step.before(&map, at));
            let forward = 2 * (to - at) >= after - at && after > at;
            let back = 2 * (at - to) >= at - before && before < at;
            if !forward && !back {
                break;
            }
            let was = (le.start, le.end);
            match part {
                BracePart::Start if forward => self.edit_loop_range(|l, m| l.move_start_right(m)),
                BracePart::Start => self.edit_loop_range(|l, m| l.move_start_left(m)),
                BracePart::End if forward => self.edit_loop_range(|l, m| l.move_end_right(m)),
                BracePart::End => self.edit_loop_range(|l, m| l.move_end_left(m)),
                BracePart::Body => self.slide_loop_brace(forward, false, 1),
            }
            self.fold_grab(grab);
            if (self.nav.loop_editor.start, self.nav.loop_editor.end) == was {
                break;
            }
        }
    }

    /// A copy being dragged: how many beats from the clip the pointer has
    /// taken it, never before the song's start, and its outline there.
    fn follow_copy(&mut self, grab: &mut Grab, clip: usize, beats: i64) {
        let track = self.nav.track_cursor;
        let Some(start) = self.nav.tracks.get(track).and_then(|t| t.clips.get(clip)).map(|c| c.start_tick) else {
            return;
        };
        grab.moved.0 = beats.max(-(start / Transport::PPQ));
        if !grab.travelled {
            self.flash("copying clip \u{00b7} drop to place \u{00b7} esc cancels");
        }
        grab.ghost = self.copy_ghost(grab);
    }

    /// Where a copy being dragged would land, on the clip's own rows: from
    /// the clip's start and the beats the drag has taken it, through the
    /// lanes' window as it is now — so it keeps its place when the lanes
    /// turn the page under a running playhead. `None` while the clip is
    /// off the screen, which only hides the outline: the drop still lands.
    fn copy_ghost(&self, grab: &Grab) -> Option<Rect> {
        let (track, TrackElement::Clip(clip)) = (self.nav.track_cursor, self.nav.track_element) else { return None };
        let c = self.nav.tracks.get(track)?.clips.get(clip)?;
        let rows = self.mouse.hits.find(Target::Track(track, TrackElement::Clip(clip)))?;
        let (ruler, view) = self.lane_view()?;
        let width = usize::from(ruler.width);
        let at = c.start_tick + grab.moved.0 * Transport::PPQ;
        let a = view.column(at, width).clamp(0, width as i64 - 1);
        let b = view.column(at + c.length_ticks, width).clamp(a + 1, width as i64);
        Some(Rect { x: ruler.x + a as u16, width: (b - a) as u16, ..rows })
    }

    /// Before each frame: a copy's outline placed afresh, the lanes having
    /// perhaps moved since the pointer last did.
    pub(crate) fn refresh_copy_ghost(&mut self) {
        let Some(mut grab) = self.mouse.grab.take() else { return };
        if grab.copy && grab.travelled {
            grab.ghost = self.copy_ghost(&grab);
        }
        self.mouse.grab = Some(grab);
    }

    /// The button come up on a copy that was dragged: it is laid down where
    /// its outline is, by the paste's own road — refused as `p` is, on a
    /// frozen track with the question `p` asks, and one undo step. The y/p
    /// clipboard is left as it was. A Ctrl+click that never moved lays
    /// nothing.
    pub(super) fn drop_clip_copy(&mut self, grab: &Grab) {
        if !grab.travelled {
            return;
        }
        let (track, TrackElement::Clip(clip)) = (self.nav.track_cursor, self.nav.track_element) else { return };
        let Some(source) = self.nav.tracks.get(track).and_then(|t| t.clips.get(clip)).cloned() else { return };
        if self.ask_unfreeze_to_edit(track) {
            return;
        }
        let start = source.start_tick + grab.moved.0 * Transport::PPQ;
        // A plain copy, as `y` and `p` make of a linked clip.
        let copy = crate::state::Clip { link: None, ..source };
        if self.lay_clip_at(copy, None, start) {
            self.flash(format!("clip copied to beat {}", start / Transport::PPQ + 1));
        }
    }

    /// The lanes' columns as the bar numbers span them, and the window of
    /// the song they show.
    pub(super) fn lane_view(&self) -> Option<(Rect, phosphor_app::state::LaneWindow)> {
        let ruler = self.mouse.hits.find(Target::Ruler)?;
        let transport = &self.engine.transport;
        let view = self.nav.timeline.following(transport.position_ticks(), transport.is_playing(), &self.nav.tempo);
        Some((ruler, view))
    }

    /// The tick under column `x` when it is one of the lanes' columns, and
    /// not the headers beside them.
    pub(crate) fn lane_tick_within(&self, x: u16) -> Option<i64> {
        let (ruler, _) = self.lane_view()?;
        (ruler.x..ruler.right()).contains(&x).then(|| self.lane_tick(x)).flatten()
    }

    /// The tick under column `x` of the lanes, which the bar numbers span.
    pub(super) fn lane_tick(&self, x: u16) -> Option<i64> {
        let (ruler, view) = self.lane_view()?;
        let column = x.saturating_sub(ruler.x).min(ruler.width.saturating_sub(1));
        Some(view.tick_at(usize::from(column), usize::from(ruler.width)))
    }
}

impl super::mouse::Mouse {
    /// Outline where a copy being dragged would land, over the frame just
    /// drawn: the cells shown reversed, as a selection is.
    pub(crate) fn paint_ghost(&self, buf: &mut ratatui::buffer::Buffer) {
        let Some(ghost) = self.grab.as_ref().and_then(|g| g.ghost) else { return };
        for y in ghost.top()..ghost.bottom() {
            for x in ghost.left()..ghost.right() {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.modifier.insert(ratatui::style::Modifier::REVERSED);
                }
            }
        }
    }
}
