//! App methods: the automation lanes' keys on the tracks pane.
//!
//! `A` shows a lane row under every track that takes one, and hides them.
//! The lane row is a row like a track's: `j/k` walk onto it and off it,
//! Enter gives it the keys (`-- AUTOMATION --`) and Esc hands them back,
//! as Enter selects a track and Esc lets it go. With the keys, the lane is
//! the house grammar on a curve: `h/l` walk the grid, `H/L` jump point to
//! point, `j/k` draw the value at the cursor (`J/K` in bigger steps), `a`
//! adds a point on the line, Enter holds one to move, `,` `.` bend the
//! segment after it and `|` makes it a step, `d` deletes a point at once
//! (and asks before the brace's or, with `D`, the lane's), `y/p` copy and
//! paste, Backspace plays an overridden lane again, `[ ]` walk the track's
//! lanes and `c` picks the control. Every edit is one undo step; a ride of
//! held keys is one.

use crossterm::event::{KeyCode, KeyEvent};
use phosphor_app::envelope::{self, Param};

use super::*;
use crate::state::undo::{UndoGesture, UndoScope};

/// One press of `j`/`k`, and of `J`/`K`, along a control's travel.
const STEP: f32 = 0.02;
const STRIDE: f32 = 0.1;

impl App {
    /// The tracks pane's key, when it is automation's: `A`, the walk onto
    /// and off the lane rows, and everything a lane row or a lane with the
    /// keys takes. Answers whether it was.
    pub(crate) fn automation_key(&mut self, key: KeyEvent) -> bool {
        if self.nav.element_locked || self.nav.fx_menu.open {
            return false;
        }
        if key.code == KeyCode::Char('A') && !self.nav.track_selected {
            self.toggle_automation_view();
            return true;
        }
        if !self.nav.automation.open || self.nav.track_selected {
            return false;
        }
        if self.nav.lane_has_keys() {
            return self.lane_edit_key(key);
        }
        let on_lane = self.nav.cursor_on_lane();
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.lane_row_down(),
            KeyCode::Char('k') | KeyCode::Up => self.lane_row_up(),
            _ if !on_lane => return false,
            KeyCode::Enter => self.take_lane_keys(),
            KeyCode::Esc => {
                self.nav.set_cursor_on_lane(false);
                self.nav.keep_cursor_in_view();
            }
            KeyCode::Char('[') => self.cycle_lane(-1),
            KeyCode::Char(']') => self.cycle_lane(1),
            KeyCode::Char('c') => self.open_lane_picker(),
            KeyCode::Backspace => self.reenable_lane(),
            // The grid, snap, the zoom, the menu and quitting are the pane's.
            KeyCode::Char('#' | '`' | 'z' | 'Z' | '?' | 'q') => return false,
            // A lane row is not its track: the track's own letters — `d`
            // deletes a track there — wait for its row.
            _ => self.flash("Enter draws on the lane \u{00b7} k back to the track"),
        }
        true
    }

    /// `A`: the lanes shown under the tracks, or hidden.
    pub(crate) fn toggle_automation_view(&mut self) {
        let open = !self.nav.automation.open;
        self.nav.automation.open = open;
        if !open {
            self.nav.set_cursor_on_lane(false);
            self.nav.automation.scroll_lane = None;
        }
        self.nav.keep_cursor_in_view();
        self.flash(if open {
            "automation shown \u{00b7} j onto a lane, Enter draws \u{00b7} A hides"
        } else {
            "automation hidden \u{00b7} A shows it"
        });
    }

    /// `j` with the lanes shown: from a track's row onto its lane, from a
    /// lane onto the next track.
    fn lane_row_down(&mut self) {
        if !self.nav.cursor_on_lane() && self.nav.shows_lane(self.nav.track_cursor) {
            self.nav.clip_marks.clear();
            self.nav.set_cursor_on_lane(true);
        } else if self.nav.cursor_on_lane() {
            let at = self.nav.track_cursor;
            self.nav.set_cursor_on_lane(false);
            self.nav.move_down();
            if self.nav.track_cursor == at {
                // The last track: stay on its lane.
                self.nav.set_cursor_on_lane(true);
            }
        } else {
            self.nav.clip_marks.clear();
            self.nav.move_down();
        }
        self.nav.keep_cursor_in_view();
    }

    /// `k` with the lanes shown: from a lane onto its track's row, from a
    /// track's row onto the lane of the track above.
    fn lane_row_up(&mut self) {
        if self.nav.cursor_on_lane() {
            self.nav.set_cursor_on_lane(false);
        } else {
            let at = self.nav.track_cursor;
            self.nav.clip_marks.clear();
            self.nav.move_up();
            if self.nav.track_cursor != at && self.nav.shows_lane(self.nav.track_cursor) {
                self.nav.set_cursor_on_lane(true);
            }
        }
        self.nav.keep_cursor_in_view();
    }

    /// Enter on a lane row: the lane takes the keys, its cursor on the
    /// grid line by the playhead — or where it was, while that is in view.
    pub(crate) fn take_lane_keys(&mut self) {
        self.nav.automation.editing = true;
        self.nav.automation.held = None;
        let window = self.nav.timeline.window(&self.nav.tempo);
        let cursor = self.nav.automation.cursor;
        if !(window.first_tick()..window.end_tick()).contains(&cursor) {
            let playhead = self.engine.transport.position_ticks();
            self.nav.automation.cursor = self.grid_place(playhead).max(0);
        }
        self.say_lane_here();
    }

    /// A key while the lane has the keys. Answers whether it was the
    /// lane's: the grid's, snap's and the menu's keys go on to the pane.
    fn lane_edit_key(&mut self, key: KeyEvent) -> bool {
        let key = capital(key, Arrows::Across);
        match key.code {
            KeyCode::Char('h') | KeyCode::Left => self.walk_lane(-1),
            KeyCode::Char('l') | KeyCode::Right => self.walk_lane(1),
            KeyCode::Char('H') => self.jump_lane_point(false),
            KeyCode::Char('L') => self.jump_lane_point(true),
            KeyCode::Char('k') | KeyCode::Up => self.nudge_lane(STEP),
            KeyCode::Char('j') | KeyCode::Down => self.nudge_lane(-STEP),
            KeyCode::Char('K') => self.nudge_lane(STRIDE),
            KeyCode::Char('J') => self.nudge_lane(-STRIDE),
            KeyCode::Char('a') => self.add_lane_point(),
            KeyCode::Enter => self.hold_lane_point(),
            KeyCode::Esc if self.nav.automation.held.is_some() => {
                self.nav.automation.held = None;
                self.flash("let go \u{00b7} Enter holds a point");
            }
            KeyCode::Esc => {
                self.nav.automation.editing = false;
                self.flash("lane let go \u{00b7} Enter draws again");
            }
            KeyCode::Char(',') => self.bend_lane(-1),
            KeyCode::Char('.') => self.bend_lane(1),
            KeyCode::Char('|') => self.hold_lane_segment(),
            // `0`: the bend back to zero (`=` is the tempo's everywhere).
            KeyCode::Char('0') => self.straighten_lane(),
            KeyCode::Char('d') => self.delete_lane_point(),
            KeyCode::Char('D') => self.ask_clear_lane(None),
            KeyCode::Char('y') => self.copy_lane_points(),
            KeyCode::Char('p') => self.paste_lane_points(),
            KeyCode::Backspace => self.reenable_lane(),
            KeyCode::Char('[') => self.cycle_lane(-1),
            KeyCode::Char(']') => self.cycle_lane(1),
            KeyCode::Char('c') => self.open_lane_picker(),
            // The grid, snap, the zoom, the menu and quitting are the pane's.
            KeyCode::Char('#' | '`' | 'z' | 'Z' | '?' | 'q') => return false,
            // The track's own letters wait for its row: `m` on a lane must
            // never mute the track behind it.
            _ => self.flash("Esc hands the keys back to the tracks"),
        }
        true
    }

    // ── Where the cursor is ──

    /// The stretch the lane's cursor covers: its grid step.
    fn lane_cursor_span(&self) -> (i64, i64) {
        let at = self.nav.automation.cursor;
        (at, self.key_place(at, 1).max(at + 1))
    }

    /// The point under the lane's cursor, on the shown lane.
    fn lane_point_here(&self) -> Option<usize> {
        let (start, end) = self.lane_cursor_span();
        self.nav.current_track()?.automation.shown_lane()?.point_in(start, end)
    }

    /// The control the cursor's lane draws, where it is now.
    fn lane_param_here(&self) -> Option<Param> {
        let track = self.nav.current_track()?;
        match track.automation.shown_lane() {
            Some(_) => envelope::resolved(track, track.automation.shown),
            None => Some(envelope::FIRST_PARAM),
        }
    }

    /// The lane's cursor at `tick`, kept in view.
    fn put_lane_cursor(&mut self, tick: i64) {
        self.nav.automation.cursor = tick.max(0);
        let at = self.nav.automation.cursor;
        self.nav.timeline.reveal(at, at + 1, &self.nav.tempo);
    }

    /// `h`/`l`: the cursor a grid step on — and the held point with it.
    fn walk_lane(&mut self, dir: i64) {
        let Some(held) = self.nav.automation.held else {
            let to = self.key_place(self.nav.automation.cursor, dir);
            self.put_lane_cursor(to);
            return self.say_lane_here();
        };
        let Some(from) = self.held_point(held) else { return };
        let to = self.key_place(from.tick, dir).max(0);
        // A walk of the held point folds by the point, whose tick it moves:
        // its place on the lane, below zero where no tick is.
        let gesture = Some(UndoGesture::Lane { track_idx: self.nav.track_cursor, tick: -1 - held as i64 });
        let moved = self.edit_lane("move automation point", gesture, |lane| lane.move_point(held, to, from.position));
        if let Some(Some(at)) = moved {
            let tick = self.held_point(at).map_or(to, |p| p.tick);
            self.put_lane_cursor(tick);
            self.say_lane_here();
        }
    }

    /// `H`/`L`: the cursor onto the point before it, or after.
    fn jump_lane_point(&mut self, forward: bool) {
        let Some(lane) = self.nav.current_track().and_then(|t| t.automation.shown_lane()) else {
            return self.flash("no points yet \u{00b7} j/k or a draws one");
        };
        let (before, after) = lane.neighbours(self.nav.automation.cursor);
        let to = if forward { after } else { before }.and_then(|i| lane.points.get(i)).map(|p| p.tick);
        match to {
            Some(tick) => {
                self.put_lane_cursor(tick);
                self.say_lane_here();
            }
            None => self.flash(if forward { "no point after the cursor" } else { "no point before the cursor" }),
        }
    }

    /// The shown lane's point `index` on the cursor's track.
    fn held_point(&self, index: usize) -> Option<envelope::Point> {
        self.nav.current_track()?.automation.shown_lane()?.points.get(index).copied()
    }

    // ── Edits ──

    /// Edit the cursor track's shown lane — made, on the fader, if the
    /// track has none — as one undo step `label`, folded into a ride of
    /// held keys when `gesture` is given. A frozen track's instrument or
    /// effect lane asks to unfreeze first; an overridden lane plays again,
    /// since it is being drawn. Answers what the edit answered.
    pub(super) fn edit_lane<R>(
        &mut self,
        label: &'static str,
        gesture: Option<UndoGesture>,
        edit: impl FnOnce(&mut envelope::Lane) -> R,
    ) -> Option<R> {
        let t = self.nav.track_cursor;
        let param = self.lane_param_here()?;
        if !param.is_strip() && self.ask_unfreeze_to_edit(t) {
            return None;
        }
        let before = self.nav.undo_checkpoint(UndoScope::TrackAutomation { track_idx: t });
        let track = self.nav.tracks.get_mut(t)?;
        let Some(index) = envelope::shown_lane_made(track) else {
            self.flash(envelope::Refusal::Full.words());
            return None;
        };
        let answer = edit(track.automation.get_mut(index)?);
        // Drawn on, the lane plays again, looking at its control afresh.
        track.automation.reenable(index);
        match gesture {
            Some(gesture) => self.nav.commit_undo_coalesced(before, label, gesture),
            None => self.nav.commit_undo(before, label),
        }
        Some(answer)
    }

    /// The place on the travel the lane holds at `tick` — the control's
    /// setting where it has no points.
    fn lane_line_at(&self, tick: i64) -> f32 {
        self.lane_position_at(self.nav.track_cursor, tick)
    }

    /// The place on track `track`'s shown lane at `tick` — its setting
    /// where it has no points. The keys' and the mouse's one answer.
    pub(super) fn lane_position_at(&self, track: usize, tick: i64) -> f32 {
        let Some(t) = self.nav.tracks.get(track) else { return 0.0 };
        let param = envelope::shown_param(t);
        t.automation
            .shown_lane()
            .and_then(|lane| lane.position_at(tick))
            .or_else(|| envelope::setting_position(t, param))
            .unwrap_or(0.0)
    }

    /// `j`/`k`: the value at the cursor — the held point's, the point
    /// under it, or a new point on the line there — up or down by `delta`
    /// of the travel. On mute, on or off.
    fn nudge_lane(&mut self, delta: f32) {
        let held = self.nav.automation.held;
        let here = held.or_else(|| self.lane_point_here());
        let tick = here.and_then(|i| self.held_point(i)).map_or(self.nav.automation.cursor, |p| p.tick);
        let was = here.and_then(|i| self.held_point(i)).map_or_else(|| self.lane_line_at(tick), |p| p.position);
        let mute = self.lane_param_here() == Some(Param::Mute);
        let to = if mute { f32::from(u8::from(!envelope::is_muted(was))) } else { (was + delta).clamp(0.0, 1.0) };
        let gesture = Some(UndoGesture::Lane { track_idx: self.nav.track_cursor, tick });
        let at = self.edit_lane("draw automation", gesture, |lane| match here {
            Some(i) if i < lane.points.len() => {
                lane.points[i].position = to;
                i
            }
            _ => lane.write(tick, to),
        });
        if let (Some(at), Some(_)) = (at, held) {
            self.nav.automation.held = Some(at);
        }
        self.say_lane_here();
    }

    /// `a`: a point on the line at the cursor, where the curve already is.
    fn add_lane_point(&mut self) {
        if self.lane_point_here().is_some() {
            return self.flash("a point is here \u{00b7} j/k sets it, d deletes");
        }
        let tick = self.nav.automation.cursor;
        let at = self.lane_line_at(tick);
        self.edit_lane("add automation point", None, |lane| lane.write(tick, at));
        self.say_lane_here();
    }

    /// Enter: hold the point under the cursor — or one put there on the
    /// line — to move it with h/l and j/k; again lets it go.
    fn hold_lane_point(&mut self) {
        if self.nav.automation.held.take().is_some() {
            return self.flash("let go \u{00b7} Enter holds a point");
        }
        let at = match self.lane_point_here() {
            Some(at) => Some(at),
            None => {
                let tick = self.nav.automation.cursor;
                let line = self.lane_line_at(tick);
                self.edit_lane("add automation point", None, |lane| lane.write(tick, line))
            }
        };
        self.nav.automation.held = at;
        if let Some(point) = at.and_then(|i| self.held_point(i)) {
            self.nav.automation.cursor = point.tick;
            self.flash("held \u{00b7} h/l moves it \u{00b7} j/k sets it \u{00b7} Esc lets go");
        }
    }

    /// The point whose segment the cursor is on: the one at it, or the
    /// last before it.
    fn segment_here(&self) -> Option<usize> {
        if let Some(i) = self.nav.automation.held.or_else(|| self.lane_point_here()) {
            return Some(i);
        }
        let lane = self.nav.current_track()?.automation.shown_lane()?;
        lane.neighbours(self.nav.automation.cursor).0
    }

    /// `,`/`.`: the segment from the point under the cursor (or before it)
    /// bent down or up a step.
    fn bend_lane(&mut self, steps: i32) {
        let Some(i) = self.segment_here() else { return self.flash("no segment here \u{00b7} draw two points") };
        let tick = self.held_point(i).map_or(0, |p| p.tick);
        let gesture = Some(UndoGesture::Lane { track_idx: self.nav.track_cursor, tick });
        match self.edit_lane("bend automation", gesture, |lane| lane.bend(i, steps)).flatten() {
            Some(bend) => self.flash(format!("bend {:+.1} \u{00b7} , and . bend \u{00b7} | steps", bend)),
            None => self.flash("mute only steps \u{00b7} no bend on a switch"),
        }
    }

    /// `0`: the segment from the point under the cursor straight again —
    /// its bend, and any step, taken off.
    fn straighten_lane(&mut self) {
        let Some(i) = self.segment_here() else { return self.flash("no segment here \u{00b7} draw two points") };
        let Some(point) = self.held_point(i) else { return };
        let steps = -(point.bend / phosphor_app::envelope::edit::BEND_STEP).round() as i32;
        if steps == 0 && !point.hold {
            return self.flash("already straight \u{00b7} , and . bend");
        }
        let gesture = Some(UndoGesture::Lane { track_idx: self.nav.track_cursor, tick: point.tick });
        match self.edit_lane("straighten automation", gesture, |lane| lane.bend(i, steps)).flatten() {
            Some(_) => self.flash("straight \u{00b7} , and . bend"),
            None => self.flash("mute only steps \u{00b7} no bend on a switch"),
        }
    }

    /// `|`: the segment from the point under the cursor holds its value to
    /// the next point — a step — or slopes again.
    fn hold_lane_segment(&mut self) {
        let Some(i) = self.segment_here() else { return self.flash("no segment here \u{00b7} draw two points") };
        match self.edit_lane("step automation", None, |lane| lane.toggle_hold(i)).flatten() {
            Some(true) => self.flash("a step \u{00b7} holds to the next point \u{00b7} | slopes"),
            Some(false) => self.flash("a slope again \u{00b7} | steps it"),
            None => self.flash("mute always steps"),
        }
    }

    /// `d`: the point under the cursor, gone at once — or, with none there
    /// and the brace showing, every point in the brace, after asking.
    fn delete_lane_point(&mut self) {
        if let Some(i) = self.nav.automation.held.take().or_else(|| self.lane_point_here()) {
            self.edit_lane("delete automation point", None, |lane| lane.remove_point(i));
            return self.flash("point deleted \u{00b7} u brings it back");
        }
        if crate::ui::brace_shown(&self.nav) {
            let range = (self.nav.loop_editor.start, self.nav.loop_editor.end);
            return self.ask_clear_lane(Some(range));
        }
        self.flash("no point here \u{00b7} H/L jump to one");
    }

    /// Ask before the points in `range` — or, `None`, the whole lane — go.
    fn ask_clear_lane(&mut self, range: Option<(i64, i64)>) {
        let Some(track) = self.nav.current_track() else { return };
        let Some(lane) = track.automation.shown_lane() else { return self.flash("nothing drawn on this lane") };
        let (start, end) = range.unwrap_or((i64::MIN, i64::MAX));
        let count = lane.points.iter().filter(|p| (start..end).contains(&p.tick)).count();
        if count == 0 {
            return self.flash(if range.is_some() { "no points in the brace" } else { "nothing drawn on this lane" });
        }
        let name = phosphor_app::state::elide_right(&envelope::name(track, lane.param), 12);
        let s = if count == 1 { "" } else { "s" };
        let question = match range {
            Some(_) => format!("Delete {count} {name} point{s} in the brace?  y/n"),
            None => format!("Clear {name} automation? {count} point{s}  y/n"),
        };
        self.nav.automation.clearing = Some((start, end));
        self.nav.confirm_modal.show(crate::state::ConfirmKind::ClearLanePoints, &question);
    }

    /// The answer to "delete points?": yes.
    pub(crate) fn clear_lane_points_asked(&mut self) {
        let Some((start, end)) = self.nav.automation.clearing.take() else { return };
        self.nav.automation.held = None;
        if let Some(gone) = self.edit_lane("clear automation", None, |lane| lane.clear_range(start, end)) {
            self.flash(format!("{gone} point{} deleted \u{00b7} u brings them back", if gone == 1 { "" } else { "s" }));
        }
    }

    /// `y`: the point under the cursor, or every point in the brace.
    fn copy_lane_points(&mut self) {
        let Some(lane) = self.nav.current_track().and_then(|t| t.automation.shown_lane()) else {
            return self.flash("nothing drawn to copy");
        };
        let copied = match self.lane_point_here() {
            Some(i) => {
                let (start, end) = self.lane_cursor_span();
                let at = lane.points[i].tick;
                (lane.copy_range(at, at + 1), (end - start).max(1))
            }
            None if crate::ui::brace_shown(&self.nav) => {
                let (start, end) = (self.nav.loop_editor.start, self.nav.loop_editor.end);
                (lane.copy_range(start, end), end - start)
            }
            None => return self.flash("no point here \u{00b7} the brace copies a stretch"),
        };
        let n = copied.0.len();
        if n == 0 {
            return self.flash("no points in the brace");
        }
        self.nav.automation.copied = Some(copied);
        self.flash(format!("{n} point{} copied \u{00b7} p pastes at the cursor", if n == 1 { "" } else { "s" }));
    }

    /// `p`: what `y` copied, laid at the cursor over what lies under it.
    fn paste_lane_points(&mut self) {
        let Some((points, span)) = self.nav.automation.copied.clone() else {
            return self.flash("nothing copied \u{00b7} y on a point copies it");
        };
        let at = self.nav.automation.cursor;
        self.edit_lane("paste automation", None, |lane| lane.paste(at, span, &points));
        self.flash(format!("{} point{} pasted \u{00b7} u undoes", points.len(), if points.len() == 1 { "" } else { "s" }));
    }

    /// Backspace: an overridden lane plays its automation again.
    fn reenable_lane(&mut self) {
        let Some(param) = self.lane_param_here() else { return };
        let Some(track) = self.nav.tracks.get_mut(self.nav.track_cursor) else { return };
        let name = phosphor_app::state::elide_right(&envelope::name(track, param), 16);
        let shown = track.automation.shown;
        if track.automation.reenable(shown) {
            self.flash(format!("{name} plays its automation again"));
        } else {
            self.flash(format!("{name} is playing its automation"));
        }
    }

    /// Space R, or the transport's `auto` cell: every overridden lane plays
    /// its automation again — Ableton's back-to-arrangement button.
    pub(crate) fn reenable_all_lanes(&mut self) {
        match self.nav.reenable_all_lanes() {
            0 => self.flash("every lane is playing its automation"),
            1 => self.flash("1 lane plays its automation again"),
            n => self.flash(format!("{n} lanes play their automation again")),
        }
    }

    /// `[`/`]`: the track's next lane under it, or the one before.
    fn cycle_lane(&mut self, step: i32) {
        let Some(track) = self.nav.tracks.get_mut(self.nav.track_cursor) else { return };
        if track.automation.len() < 2 {
            return self.flash("one lane here \u{00b7} c picks another control");
        }
        track.automation.cycle(step);
        self.nav.automation.held = None;
        self.say_lane_here();
    }

    /// What the lane says where its cursor is, or the playhead without
    /// the keys: `volume -6 dB at 9.3.1`.
    pub(crate) fn say_lane_here(&mut self) {
        let Some(track) = self.nav.current_track() else { return };
        let Some(param) = self.lane_param_here() else {
            return self.flash("its control is gone \u{00b7} c picks another");
        };
        let tick = self.nav.automation.cursor;
        let at = self.lane_line_at(tick);
        let value = envelope::value_of(track, param, at)
            .map(|v| crate::ui::envelope_readout(&self.nav, track, param, v))
            .unwrap_or_default();
        let name = phosphor_app::state::elide_right(&envelope::name(track, param), 14);
        let when = phosphor_app::state::position_words(&self.nav.tempo, tick);
        self.flash(format!("{name} {value} at {when}"));
    }
}
