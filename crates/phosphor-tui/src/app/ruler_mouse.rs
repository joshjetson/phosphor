//! App methods: the mouse on the bar numbers over the lanes — the loop
//! line — and on the ruler's strip (Space+T).
//!
//! The loop brace on the bar numbers is the loop editor's (Space then l)
//! under the pointer. A press on it puts the editor on it (`-- LOOP --`),
//! so its keys carry on from there — y, x, p, P, D, the counts. Its ends
//! drag and its middle slides it on the lanes' grid, the one a clip's edge
//! lands on: the zoom's on auto, so a close zoom reaches a sixteenth and a
//! far one whole bars, or the grid `` ` `` picked; with snap off (`#`), or
//! Alt held, where the pointer is. Never shorter than a thirty-second, the
//! brace's floor everywhere. A double click on it is Enter: the loop on or
//! off. A drag along the bar numbers off the brace draws a new one there,
//! loop on, as a drag in Logic's cycle area does; a click there puts the
//! playhead on the grid line under it, at the next bar line while the song
//! plays, as a section's jump does.
//!
//! On the strip, a click puts the cursor on that row at that bar, a double
//! click is `a` there, and a click on the bar numbers under the strip moves
//! the cursor along its row. A press on a point that moves — a tempo or
//! signature change past bar 1, a chord, a section's boundary — holds it
//! as Enter does (`v` on the sections row), a drag carries it with h/l,
//! and letting go puts it down: one undo step, as the keys' carry is. The right-click's menus are `context_menu`'s.
//!
//! Every click moves the same cursor or brace the keys move, so the keys
//! carry on from wherever the pointer put it.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::state::ruler::{self, RulerRow};
use crate::state::MIN_LOOP_TICKS;
use crate::ui::hit::{BracePart, Target};

/// The most h/l presses a drag along the strip walks in one move: a screen
/// of bars, with room to spare.
const WALK_STEPS: usize = 512;

impl App {
    /// The cursor's tick for a click at column `x` on `row`: the bar under
    /// it, or the beat on a row walking beats (`g`).
    pub(super) fn strip_tick(&self, row: RulerRow, x: u16) -> Option<i64> {
        let tick = self.lane_tick_within(x)?.max(0);
        let map = &self.nav.tempo;
        let bar = map.bar_start(map.bar_at(tick));
        if !(self.nav.ruler.beats && row.walks_beats()) {
            return Some(bar);
        }
        let beat = map.signature_at(tick).beat_ticks();
        Some(bar + (tick - bar) / beat * beat)
    }

    /// A click on `row` of the strip at the pointer: the cursor there — a
    /// point being carried put down where it was first — and, the second
    /// of two, `a` there. On the row's name, at the left, the row is
    /// picked and the cursor keeps its bar.
    pub(super) fn click_strip(&mut self, row: RulerRow, double: bool) {
        let tick = self.mouse.at.and_then(|(x, _)| self.strip_tick(row, x)).unwrap_or_else(|| {
            let (map, cursor) = (&self.nav.tempo, self.nav.ruler.cursor);
            if row.on_bars() { map.bar_start(map.bar_at(cursor)) } else { cursor }
        });
        self.ruler_on(row, tick);
        if double {
            self.press_code(KeyCode::Char('a'), KeyModifiers::NONE);
        }
    }

    /// A press on `row` of the strip: the click's cursor there, and — on a
    /// point that moves (not bar 1's tempo or signature) — the point held
    /// as Enter holds it (`v` on the sections row), for the drag to carry.
    pub(super) fn press_strip(&mut self, target: Target, event: &MouseEvent, row: RulerRow, double: bool) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        self.click_strip(row, double);
        if double || !self.nav.ruler.open || self.nav.ruler.row != row {
            return;
        }
        let (map, at) = (&self.nav.tempo, self.nav.ruler.cursor);
        let point = match row {
            RulerRow::Chords => ruler::chord_index_at(&self.nav.chords, at),
            _ => ruler::point_at(map, row, at),
        };
        // Bar 1's tempo and signature are the song's own and stay put.
        let moves = !matches!((row, point), (_, None) | (RulerRow::Tempo | RulerRow::Signature, Some(0)));
        if moves {
            let key = if row == RulerRow::Section { KeyCode::Char('v') } else { KeyCode::Enter };
            self.press_code(key, KeyModifiers::NONE);
        }
        self.mouse.hold_view = true;
        self.take_hold(target, event, (at, 0)).opened = self.nav.ruler.held;
    }

    /// A held point dragged along its row: the cursor walked to the bar
    /// under the pointer by h and l, which carry it, stopping where a
    /// neighbour blocks the way.
    pub(super) fn drag_strip(&mut self, grab: &mut Grab) {
        let Target::Strip(row) = grab.target else { return };
        if !grab.opened || !self.nav.ruler.held {
            return;
        }
        let Some(to) = self.strip_tick(row, grab.at.0) else { return };
        for _ in 0..WALK_STEPS {
            let now = self.nav.ruler.cursor;
            if now == to {
                break;
            }
            self.press_code(KeyCode::Char(if to > now { 'l' } else { 'h' }), KeyModifiers::NONE);
            if self.nav.ruler.cursor == now {
                break;
            }
        }
    }

    /// The button up over a held point: put down, as Enter puts it down.
    pub(super) fn put_down_strip(&mut self, grab: &Grab) {
        if grab.opened && self.nav.ruler.held {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
        }
    }

    /// A press on the brace, a section's name or the bar numbers.
    pub(super) fn press_ruler(&mut self, target: Target, event: &MouseEvent, double: bool) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        let free = event.modifiers.contains(KeyModifiers::ALT);
        // The lanes hold still under a brace being dragged, as under a
        // clip: what the hand took stays under it.
        self.mouse.hold_view = matches!(target, Target::Brace(_) | Target::Ruler);
        match target {
            // `'` and the section's digit — `0` for the tenth.
            Target::Section(index) => self.jump_to_section((index as u32 + 1) % 10),
            // Enter, from the mouse: the loop on or off.
            Target::Brace(_) if double => {
                self.nav.loop_editor.focus();
                self.press_code(KeyCode::Enter, KeyModifiers::NONE);
                self.flash(if self.nav.loop_editor.enabled { "loop on" } else { "loop off \u{00b7} the brace stays for y and p" });
            }
            // The press's tick, and the edge a drag moves from: the end
            // for the end, the start for the start and the middle.
            Target::Brace(part) => {
                let Some(tick) = self.lane_tick_mid(event.column) else { return };
                self.focus_brace();
                let le = &self.nav.loop_editor;
                let edge = if part == BracePart::End { le.end } else { le.start };
                self.take_hold(target, event, (tick, edge)).free = free;
            }
            // The press's tick, and whether the loop was on — Esc on the
            // drag turns it back off (see `cancel_grab`).
            Target::Ruler => {
                let Some(tick) = self.lane_tick_within(event.column).and(self.lane_tick_mid(event.column)) else { return };
                let on = i64::from(self.nav.loop_editor.enabled);
                self.take_hold(target, event, (tick, on)).free = free;
            }
            _ => {}
        }
    }

    /// The loop editor on the brace, as Space then l puts it, said once.
    fn focus_brace(&mut self) {
        if !self.nav.loop_editor.active {
            self.nav.loop_editor.focus();
            self.flash("loop brace \u{00b7} drag its ends \u{00b7} y copy \u{00b7} p stamp \u{00b7} D repeat \u{00b7} esc done");
        }
    }

    /// Where the brace's edge goes for the pointer at `tick` (a cell's
    /// middle, see `lane_tick_mid`): on the lanes' grid line nearest it, or
    /// — snap off, or Alt held — there.
    fn brace_place(&self, tick: i64, free: bool) -> i64 {
        if free { tick } else { self.grid_place(tick) }.max(0)
    }

    /// The pointer moved with the brace held: the edge pressed, or the
    /// whole brace, moved by as far as the pointer has come, onto the grid.
    pub(super) fn drag_brace(&mut self, grab: &mut Grab) {
        let Target::Brace(part) = grab.target else { return };
        let Some(tick) = self.lane_tick_mid(grab.at.0) else { return };
        let (start, end) = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        let at = self.brace_place(grab.origin.1 + tick - grab.origin.0, grab.free);
        let region = match part {
            BracePart::Start => (at.min(end - MIN_LOOP_TICKS).max(0), end),
            BracePart::End => (start, at.max(start + MIN_LOOP_TICKS)),
            BracePart::Body => (at, at + (end - start)),
        };
        if region != (start, end) {
            self.edit_loop_range(|l, _| l.set_region(region.0, region.1));
            self.say_brace();
            self.fold_grab(grab);
        }
    }

    /// The pointer moved with the bar numbers pressed off the brace: a new
    /// brace from the grid line in the pressed cell to the one in the
    /// pointer's, the loop on and its editor on it — at the least one grid
    /// step, the one after the press's line.
    pub(super) fn draw_brace(&mut self, grab: &mut Grab) {
        let (from, to) = (grab.pressed.0.min(grab.at.0), grab.pressed.0.max(grab.at.0));
        let (Some(a), Some(b)) = (self.lane_tick_mid(from), self.lane_tick_mid(to)) else { return };
        let (a, b) = (self.brace_place(a, grab.free), self.brace_place(b, grab.free));
        let b = if b > a { b } else { self.key_place(a, 1) }.max(a + MIN_LOOP_TICKS);
        self.focus_brace();
        if (self.nav.loop_editor.start, self.nav.loop_editor.end) != (a, b) {
            self.edit_loop_range(|l, _| l.set_region(a, b));
        }
        if !self.nav.loop_editor.enabled {
            self.nav.loop_editor.enabled = true;
            self.sync_loop_to_transport();
        }
        self.say_brace();
        self.fold_grab(grab);
    }

    /// The bar numbers let go of without a drag: the playhead to the grid
    /// line under the press.
    pub(super) fn click_bar_numbers(&mut self, grab: &Grab) {
        if grab.target != Target::Ruler || grab.travelled {
            return;
        }
        let at = self.brace_place(grab.origin.0, grab.free);
        let words = phosphor_app::state::position_words(&self.nav.tempo, at);
        self.jump_playhead(at, &words, &format!("bar {words}"));
    }

    /// A click on the song strip in the transport: the playhead onto the
    /// bar under the pointer, the strip spanning the song as it draws it —
    /// the bar numbers' click, from where the whole song shows.
    pub(super) fn click_song_strip(&mut self) {
        let (Some((x, _)), Some(strip)) = (self.mouse.at, self.mouse.hits.find(Target::SongStrip)) else { return };
        let end = crate::ui::transport::minimap::span_end(&self.nav, &self.engine.transport.snapshot());
        let tick = i64::from(x.saturating_sub(strip.x)) * end / i64::from(strip.width.max(1));
        let map = std::sync::Arc::clone(&self.nav.tempo);
        let at = map.bar_start(map.bar_at(tick));
        let words = phosphor_app::state::position_words(&map, at);
        self.jump_playhead(at, &words, &format!("bar {words}"));
    }

    /// Where the brace is now, on the status bar as a drag moves it:
    /// "loop 1.2.3-1.3.1 · 1 sixteenth".
    fn say_brace(&mut self) {
        let le = &self.nav.loop_editor;
        let words = format!("loop {} \u{00b7} {}", le.display(&self.nav.tempo), le.length_words(&self.nav.tempo));
        self.flash(words);
    }
}
