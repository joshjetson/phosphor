//! Clips on the lanes, the bar numbers over them and the loop brace, under
//! the mouse.
//!
//! A clip dragged by its body moves, by its right edge stretches, by its
//! left edge trims its front — held as Enter holds it and moved by the
//! same keys, a beat a press: h and l, Shift with H and L, Ctrl with h and
//! l. So a frozen track asks to be unfrozen, a looped clip will not be
//! trimmed, a linked clip's copies come along or the move is refused, and
//! a clip stops at its neighbour, each in the keys' own words. Carried off
//! its lane to another track, or copied, it goes as an outline instead —
//! see `mouse_clip_carry`.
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
    /// selects it, and held for a drag. `double` when the press is the
    /// second of a double click, which opens the clip if it is let go
    /// without a drag.
    pub(super) fn press_clip(&mut self, target: Target, event: &MouseEvent, track: usize, clip: usize, double: bool) {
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
        grab.double = double;
        // A clip already held stays held when the drag is over.
        grab.opened = !held && !copy;
    }

    /// The pointer moved with a clip held: the keys pressed for each beat
    /// between where the clip is and where the pointer has taken it along
    /// its lane — or, for a copy or a clip taken to another track, its
    /// outline moved there to drop (see `mouse_clip_carry`).
    pub(super) fn drag_clip(&mut self, grab: &mut Grab) {
        let TrackElement::Clip(clip) = self.nav.track_element else { return };
        let ppq = Transport::PPQ;
        // Off the lanes — over the track headers — the clip keeps the beat
        // it has, and only the row under the pointer counts.
        let wanted = match self.lane_tick_within(grab.at.0) {
            Some(tick) => ((tick - grab.origin.0) as f64 / ppq as f64).round() as i64,
            None => grab.moved.0,
        };
        if self.carry_clip(grab, clip, wanted) {
            return;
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
