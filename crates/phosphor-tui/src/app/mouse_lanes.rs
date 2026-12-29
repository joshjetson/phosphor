//! Clips on the lanes, the bar numbers over them and the loop brace, under
//! the mouse.
//!
//! A clip dragged by its body goes as an outline to wherever the pointer
//! takes it, past any other clip, and lands once on the drop — see
//! `mouse_clip_carry`. By its right edge it stretches, by its left edge it
//! trims its front, live, to the grid line under the pointer — or the edge
//! the magnet pulls it onto, `clip_snap` — through the
//! same road Shift+H/L and Ctrl+H/L take (`App::move_clip_edge`): so a
//! frozen track asks to be unfrozen, a looped clip will not be trimmed, a
//! linked clip's copies come along or the edit is refused, and what the
//! edge grows over is cut away, each in the keys' own words. Each step of
//! the drag is worked out from the clip as it was pressed, so a neighbour
//! the edge passes over is given back whole as it leaves.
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
        // What was pressed is on screen: the lanes hold still under it
        // rather than turning to show the whole of a long clip, which moved
        // an edge out from under the pointer mid-drag.
        self.mouse.hold_view = true;
        // Alt or Ctrl: a copy, dropped where the button comes up — or, let
        // go where it was pressed, the clip added to the selection. Ctrl as
        // well as Alt because the Mac's terminals keep Option for selecting
        // text. On a Mac a Ctrl+click is the right-click (see `mouse`), so
        // there Shift or Option adds and takes away — whichever the
        // terminal passes through, since many keep one of them for
        // selecting text — as Shift+click does in Logic.
        let ctrl = event.modifiers.intersects(KeyModifiers::ALT | KeyModifiers::CONTROL);
        let toggle = if cfg!(target_os = "macos") { event.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) } else { ctrl };
        let before = self.nav.cursor_clip();
        let selection = self.nav.selected_clips();
        let in_selection = selection.len() > 1 && selection.contains(&(track, clip));
        self.click_track(track, TrackElement::Clip(clip), false);
        let selected = self.nav.track_selected && self.nav.track_cursor == track && self.nav.track_element == TrackElement::Clip(clip);
        let Some(tick) = self.lane_tick(event.column).filter(|_| selected) else { return };
        // A press on a selected clip carries the whole selection; a plain
        // press anywhere else makes the pressed clip the selection.
        let mut set = vec![(track, clip)];
        if in_selection {
            self.nav.mark_clips(&selection);
            set.extend(selection.into_iter().filter(|&at| at != (track, clip)));
        } else if !toggle {
            // Cleared unless the click adds to them: a Mac's Ctrl+press is
            // the menu's, which is about the pressed clip alone.
            self.nav.clip_marks.clear();
        }
        let held = self.nav.element_locked;
        let edge = match target {
            Target::ClipEdge(_, _, edge) => Some(edge),
            _ => None,
        };
        // An edge drags from where it is; the body by the beat it was
        // pressed on.
        let at = edge.map_or(0, |e| {
            let c = &self.nav.tracks[track].clips[clip];
            if e == Edge::Left { c.start_tick } else { c.end_tick() }
        });
        let names = set.into_iter().filter_map(|(t, c)| self.nav.clip_name(t, c)).collect();
        let grab = self.take_hold(target, event, (tick, at));
        grab.copy = ctrl && edge.is_none();
        grab.toggle = toggle && edge.is_none();
        grab.double = double;
        grab.set = names;
        grab.before = before;
        // A clip already held stays held when the drag is over.
        grab.opened = !held && !grab.copy;
    }

    /// The pointer moved with a clip held: its edge to the grid line
    /// nearest the pointer, or the edge the magnet pulls it onto, the music
    /// keeping its place — or, by its body,
    /// its outline carried there to drop (see `mouse_clip_carry`).
    pub(super) fn drag_clip(&mut self, grab: &mut Grab) {
        let Target::ClipEdge(_, _, edge) = grab.target else { return self.carry_clip(grab) };
        let Some(tick) = self.lane_tick_within(grab.at.0) else { return };
        // Worked out from the clip as it was pressed, so a neighbour the
        // edge passes over is given back as it leaves; if something else
        // landed meanwhile, from where the clip is now.
        let _ = self.take_back(grab);
        let pressed = grab.set.first().and_then(|&name| self.nav.named_clip(name));
        let Some(at) = pressed.or_else(|| self.nav.cursor_clip()) else { return };
        // On the grid, or pulled onto an edge near it (`clip_snap`).
        let (to, pull) = self.snap_place(grab.origin.1 + tick - grab.origin.0, &[0], at.0, &[at]);
        if self.move_clip_edge(at, edge, to) && pull.is_some() {
            if let Some((said, when)) = self.status_message.take() {
                self.status_message = Some((format!("{said}{}", super::clip_snap::pull_words(pull)), when));
            }
        }
        self.fold_grab(grab);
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
