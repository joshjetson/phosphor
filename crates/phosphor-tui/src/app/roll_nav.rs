//! App methods: getting about a long clip in the piano roll.
//!
//! `z` / `Z` zoom in and out as they do on the lanes, `w` shows the whole
//! clip (or the highlight) and goes back, `G` goes to a bar, `(` / `)`
//! step to the track's previous or next clip without leaving the roll,
//! Home / End and PageUp / PageDown move along it. The mouse has the same
//! moves: the wheel sideways (or with Shift) scrolls the clip, with Ctrl or
//! Alt it zooms, and the overview strip over the roll is the whole clip,
//! the window boxed on it, to click, drag and zoom by its ends. While the
//! song plays the window turns its pages with the playhead, until the
//! player scrolls by hand; `g` or the next play brings it back.
//!
//! All of it moves where the player is looking and nothing else: no undo
//! step, nothing saved. The window itself is `PianoRollState`'s (see
//! `phosphor_app::state::clip_view::zoom`).

use crossterm::event::{KeyEvent, MouseEvent};

use super::mouse_drag::Grab;
use super::*;
use crate::state::context_menu::{ContextMenu, MenuAction, Scope};
use crate::state::{TrackElement, Whole};
use crate::ui::hit::Target;

/// What a press on the overview strip took hold of: the box to carry, or
/// one of its ends to move.
const CARRY: i64 = 0;
const LEFT_END: i64 = 1;
const RIGHT_END: i64 = 2;

impl App {
    /// A navigation key of the roll while browsing. Answers whether it was
    /// one.
    pub(crate) fn roll_nav_key(&mut self, key: KeyEvent) -> bool {
        let pr = &mut self.nav.clip_view.piano_roll;
        match key.code {
            KeyCode::Char('z') => self.zoom_roll(true, None),
            KeyCode::Char('Z') => self.zoom_roll(false, None),
            KeyCode::Char('w') => self.roll_whole(),
            KeyCode::Char('G') => self.ask_roll_bar(None),
            KeyCode::Char('(') => self.step_roll_clip(-1),
            KeyCode::Char(')') => self.step_roll_clip(1),
            KeyCode::Home => pr.cursor_to_edge(false),
            KeyCode::End => pr.cursor_to_edge(true),
            KeyCode::PageUp => pr.page(false),
            KeyCode::PageDown => pr.page(true),
            // Zoomed out past a grid step a cell, a column number is no
            // place to aim at: a digit then asks for the bar it starts.
            // At the opening width and closer the digits jump to columns,
            // as they always have.
            KeyCode::Char(c @ '0'..='9') if pr.digits_go_to_bars() => self.ask_roll_bar(Some(c)),
            _ => return false,
        }
        true
    }

    /// `z` / `Z`: a rung closer or further out, about `anchor` — the
    /// pointer's column — or the cursor.
    pub(crate) fn zoom_roll(&mut self, closer: bool, anchor: Option<usize>) {
        let pr = &mut self.nav.clip_view.piano_roll;
        if !pr.zoom_step(closer, anchor.unwrap_or(pr.column)) {
            return self.flash(if closer { "as close as it goes: one beat" } else { "the whole clip shows already" });
        }
        // Zoomed about the pointer, the cursor comes into the window.
        if anchor.is_some() {
            pr.scroll_to(pr.scroll_x as i64);
        }
        let zoom = pr.zoom.words().unwrap_or_default();
        let view = self.nav.roll_view_words().unwrap_or_default();
        self.flash(format!("zoom {zoom} \u{b7} {view}"));
    }

    /// The column the note under edit mode's cursor starts in: what its
    /// zoom keys zoom about.
    pub(crate) fn edit_cursor_column(&self) -> Option<usize> {
        let clip = self.nav.active_clip()?;
        let note = clip.notes.get(self.nav.clip_view.piano_roll.edit_cursor)?;
        let count = self.nav.clip_view.piano_roll.column_count;
        Some(Self::column_of_tick(note.start_tick, count, clip.content_ticks()) as usize)
    }

    /// `w`: the whole clip, or the highlight — and back.
    pub(crate) fn roll_whole(&mut self) {
        let words = match self.nav.clip_view.piano_roll.toggle_whole() {
            Whole::Clip => "the whole clip \u{b7} w goes back".to_string(),
            Whole::Selection => "zoomed to the highlight \u{b7} w goes back".to_string(),
            Whole::Back => format!("back \u{b7} {}", self.nav.roll_view_words().unwrap_or_default()),
        };
        self.flash(words);
    }

    /// `G`, or a digit while the header numbers bars: the bar to go to,
    /// asked for, with the digit already typed.
    pub(crate) fn ask_roll_bar(&mut self, typed: Option<char>) {
        let Some(bars) = self.nav.roll_bars() else { return self.flash("no clip open \u{b7} pick one on the lanes") };
        let here = bars.bar_of(self.nav.clip_view.piano_roll.column).to_string();
        self.nav.input_modal.open_named(InputModalKind::RollBar, &here);
        if let Some(c) = typed {
            self.nav.input_modal.type_char(c);
        }
    }

    /// The bar typed into `G`'s prompt: the cursor to its start, the
    /// window starting there.
    pub(crate) fn roll_bar_typed(&mut self, text: &str) {
        let Some(bars) = self.nav.roll_bars() else { return };
        let (first, last) = bars.range();
        let Ok(bar) = text.trim().parse::<i64>() else {
            return self.flash(format!("type a bar number, {first} to {last}"));
        };
        if !(first..=last).contains(&bar) {
            return self.flash(format!("bar {bar} is outside this clip \u{b7} {first}-{last}"));
        }
        let col = bars.column_of_bar(bar);
        self.nav.clip_view.piano_roll.go_to_column(col);
        self.flash(format!("bar {bar}"));
    }

    /// `(` / `)`: the track's clip before or after this one, in the roll
    /// with the zoom and the pitch kept, the window on its first note. The
    /// lanes' cursor goes with it, so Esc lands on the clip being edited.
    /// A track keeps its clips in time order (`TrackState::order_clips`),
    /// so the next clip is the next place, and its number is the one the
    /// header and the lanes show.
    pub(crate) fn step_roll_clip(&mut self, delta: i64) {
        let Some((track, now)) = self.nav.clip_view_target else { return };
        let Some(clips) = self.nav.tracks.get(track).map(|t| &t.clips) else { return };
        let Some(next) = now.checked_add_signed(delta as isize).filter(|&i| i < clips.len()) else {
            return self.flash(if delta < 0 { "this is the track's first clip" } else { "this is the track's last clip" });
        };
        // The song tick of its first note, or of its start when it has none.
        let start = clips[next].start_tick;
        let lands = start + clips[next].notes.iter().map(|n| n.start_tick).min().unwrap_or(0);
        let (count, place) = (clips.len(), next + 1);
        let pr = &self.nav.clip_view.piano_roll;
        let (pitch, bottom) = (pr.cursor_note, pr.view_bottom_note);
        self.nav.track_cursor = track;
        self.nav.track_selected = true;
        self.nav.element_locked = false;
        self.nav.track_element = TrackElement::Clip(next);
        self.nav.open_clip_view(track, next);
        let pr = &mut self.nav.clip_view.piano_roll;
        while pr.can_escape() {
            pr.escape();
        }
        pr.clear_all_highlights();
        pr.highlight_locked = false;
        (pr.cursor_note, pr.view_bottom_note) = (pitch, bottom);
        pr.scroll_x = 0;
        self.refresh_roll_columns();
        if let Some(bars) = self.nav.roll_bars() {
            let col = bars.column_of(lands);
            let bar_col = bars.column_of_bar(bars.bar_of(col));
            let pr = &mut self.nav.clip_view.piano_roll;
            pr.go_to_column(bar_col);
            pr.column = col;
            pr.ensure_column_visible();
        }
        let view = self.nav.roll_view_words().unwrap_or_default();
        self.flash(format!("clip {place} of {count} \u{b7} {view}"));
    }

    /// The open clip's length in the roll's columns and the bar its zoom
    /// levels count in, at once rather than at the next layout: a clip
    /// opened by a key has its own columns for that key's own work.
    pub(crate) fn refresh_roll_columns(&mut self) {
        let ppq = Transport::PPQ;
        let total_beats = self
            .nav
            .active_clip()
            .map(|c| ((c.content_ticks() as f64) / ppq as f64).ceil() as usize)
            .unwrap_or(16)
            .max(1);
        let pr = &mut self.nav.clip_view.piano_roll;
        pr.total_beats = total_beats;
        pr.update_column_count();
        let bar_columns = self.nav.roll_bars().map_or(0.0, |bars| bars.bar_columns());
        let pr = &mut self.nav.clip_view.piano_roll;
        pr.bar_columns = bar_columns;
        pr.relayout();
    }

    /// A frame: the roll's window turns its page when the playhead leaves
    /// it — not while a column, a note or a stretch is held, where a page
    /// turning under the edit would lose it.
    pub(crate) fn follow_roll(&mut self, snap: &phosphor_core::transport::TransportSnapshot) {
        let cv = &self.nav.clip_view;
        let pr = &cv.piano_roll;
        let shown = self.nav.clip_view_visible && cv.clip_tab == ClipTab::PianoRoll && !self.nav.clip_view_is_audio();
        // A press held on the roll — a note carried, a note drawn and
        // stretched, a box being drawn, a right-drag erasing, the strip —
        // keeps its page too, or what is under the pointer jumps away; and
        // the lane drawing under a column it shares.
        let held = pr.focus != PianoRollFocus::Navigation
            || pr.highlight_locked
            || pr.edit_mode
            || pr.automation_focus
            || self.mouse.grab.is_some();
        let count = pr.column_count;
        let at = self.nav.active_clip().filter(|_| shown && !held).and_then(|clip| {
            let pos = clip.content_position(snap.position_ticks)?;
            Some(Self::column_of_tick(pos, count, clip.content_ticks()) as usize)
        });
        self.nav.clip_view.piano_roll.follow_playhead(snap.playing, at);
    }

    /// The wheel sideways over the roll, or with Shift: the window along
    /// the clip, an eighth of it a notch.
    pub(crate) fn wheel_roll_along(&mut self, forward: bool) {
        let pr = &mut self.nav.clip_view.piano_roll;
        let by = pr.wheel_columns() as i64;
        pr.scroll_by(if forward { by } else { -by });
    }

    /// The wheel with Ctrl or Alt over the roll, or plain over its strip:
    /// a zoom about the column under the pointer. Answers whether `target`
    /// is the roll's.
    pub(crate) fn wheel_zooms_roll(&mut self, target: Target, x: u16, closer: bool) -> bool {
        use crate::ui::hit::{KeyRoom, ViewTab};
        let anchor = match target {
            Target::RollCell { col, .. } => Some(usize::from(col)),
            Target::Overview => self.overview_column(x),
            Target::Note(_) | Target::NoteStart(_) | Target::NoteEnd(_) | Target::PianoKey(KeyRoom::Roll, _) | Target::Tab(ViewTab::Main(ClipTab::PianoRoll)) => None,
            _ => return false,
        };
        if self.nav.clip_view_is_audio() {
            return false;
        }
        self.zoom_roll(closer, anchor);
        true
    }

    /// The clip column under screen column `x` of the overview strip.
    fn overview_column(&self, x: u16) -> Option<usize> {
        let rect = self.mouse.hits.find(Target::Overview)?;
        let count = self.nav.clip_view.piano_roll.column_count.max(1);
        let into = usize::from(x.clamp(rect.x, rect.right().saturating_sub(1)) - rect.x);
        Some(into * count / usize::from(rect.width.max(1)))
    }

    /// A press on the overview strip: on the box, hold of it to carry; on
    /// its first or last cell, hold of that end; elsewhere the window
    /// centred there and held. Every press is its own: two quick clicks at
    /// two places on the strip are two places to go, never a double click
    /// that does something else.
    pub(crate) fn press_overview(&mut self, event: &MouseEvent) {
        if !self.take_roll_for(false) {
            return;
        }
        let (Some(rect), Some(col)) = (self.mouse.hits.find(Target::Overview), self.overview_column(event.column)) else {
            return;
        };
        let pr = &mut self.nav.clip_view.piano_roll;
        let win = phosphor_app::state::RollWindow { first: pr.scroll_x, cols: pr.visible_columns.max(1), cells: pr.grid_cells };
        let (b0, b1) = crate::ui::roll_overview::box_cells(&win, pr.column_count, usize::from(rect.width));
        let x = usize::from(event.column.saturating_sub(rect.x));
        let ends = b1 - b0 >= 3;
        let hold = if ends && x == b0 {
            LEFT_END
        } else if ends && x + 1 == b1 {
            RIGHT_END
        } else {
            if !(b0..b1).contains(&x) {
                pr.centre_on(col);
            }
            CARRY
        };
        let offset = col as i64 - pr.scroll_x as i64;
        self.take_hold(Target::Overview, event, (hold, offset));
    }

    /// The pointer moved with the strip held: the box carried, or an end
    /// moved — a zoom that keeps the other end where it is.
    pub(crate) fn drag_overview(&mut self, grab: &mut Grab) {
        let Some(rect) = self.mouse.hits.find(Target::Overview) else { return };
        let pr = &mut self.nav.clip_view.piano_roll;
        let count = pr.column_count.max(1);
        let w = usize::from(rect.width.max(1));
        let x = usize::from(grab.at.0.clamp(rect.x, rect.right().saturating_sub(1)) - rect.x);
        let (first, end) = (pr.scroll_x, pr.scroll_x + pr.visible_columns.max(1));
        match grab.origin.0 {
            LEFT_END => {
                let to = (x * count / w).min(end - 1);
                pr.show_span(to, end - to);
            }
            RIGHT_END => {
                let to = ((x + 1) * count / w).max(first + 1);
                pr.show_span(first, to - first);
            }
            _ => pr.scroll_to((x * count / w) as i64 - grab.origin.1),
        }
    }

    /// The right-click menu of the roll's overview strip: the roll's own
    /// navigation keys.
    pub(crate) fn open_roll_menu(&mut self, at: (u16, u16)) {
        let standing = vec![Default::default(); Scope::Roll.lines().len()];
        let title = self.nav.roll_view_words().unwrap_or_else(|| "piano roll".into());
        self.nav.context_menu = Some(ContextMenu::new(Scope::Roll, title, self.nav.track_cursor, at, standing));
    }

    /// An item of the roll's menu, run as its key on the roll.
    pub(crate) fn run_roll_item(&mut self, action: MenuAction) {
        let Some(key) = roll_key(action) else { return };
        if self.take_roll_for(false) {
            self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
        }
    }
}

/// The roll's key an item of its overview's menu presses.
pub(crate) fn roll_key(action: MenuAction) -> Option<char> {
    Some(match action {
        MenuAction::ZoomIn => 'z',
        MenuAction::ZoomOut => 'Z',
        MenuAction::WholeClip => 'w',
        MenuAction::GoToBar => 'G',
        MenuAction::GoToPlayhead => 'g',
        MenuAction::PrevClip => '(',
        MenuAction::NextClip => ')',
        _ => return None,
    })
}
