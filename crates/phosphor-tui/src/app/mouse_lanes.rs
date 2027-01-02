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
//! The bar numbers and the loop brace on them are `ruler_mouse`'s.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::mouse_drag::Grab;
use super::*;
use crate::state::TrackElement;
use crate::ui::hit::{Edge, Target};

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

    /// The tick in the middle of column `x` of the lanes. What a click on
    /// the bar numbers means: a label is drawn in the cell its line falls
    /// in, anywhere in it, so the cell's first tick is as likely to be
    /// nearer the grid line before the label as the label's own — its
    /// middle is never more than half a cell from the line drawn there.
    pub(crate) fn lane_tick_mid(&self, x: u16) -> Option<i64> {
        self.lane_column_span(x).map(|(start, end)| (start + end) / 2)
    }

    /// The ticks column `x` of the lanes covers, its end excluded.
    pub(crate) fn lane_column_span(&self, x: u16) -> Option<(i64, i64)> {
        let (ruler, view) = self.lane_view()?;
        let width = usize::from(ruler.width.max(1));
        let column = usize::from(x.saturating_sub(ruler.x).min(ruler.width.saturating_sub(1)));
        let end = if column + 1 >= width { view.end_tick() } else { view.tick_at(column + 1, width) };
        Some((view.tick_at(column, width), end))
    }

    /// The tick under column `x` of the lanes, which the bar numbers span.
    pub(crate) fn lane_tick(&self, x: u16) -> Option<i64> {
        let (ruler, view) = self.lane_view()?;
        let column = x.saturating_sub(ruler.x).min(ruler.width.saturating_sub(1));
        Some(view.tick_at(usize::from(column), usize::from(ruler.width)))
    }
}
