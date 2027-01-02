//! App methods: the right-click menus of the bar numbers, the loop brace on
//! them and the ruler's strip rows (Space+T) — opened, and their items run.
//!
//! Each item is a key of the loop editor's or of the ruler's, pressed with
//! the editor on the brace or the ruler's cursor on the row and bar
//! right-clicked, so its rules, words and undo step are the key's own. The
//! menu itself is `context_menu`'s.

use super::*;
use crate::state::context_menu::{ContextMenu, MenuAction, Scope};
use crate::state::ruler::{self, RulerRow};
use crate::ui::hit::Target;

/// The strip row a ruler row's menu is about.
fn strip_row(scope: Scope) -> Option<RulerRow> {
    match scope {
        Scope::TempoRow => Some(RulerRow::Tempo),
        Scope::SignatureRow => Some(RulerRow::Signature),
        Scope::ChordRow => Some(RulerRow::Chords),
        _ => None,
    }
}

impl App {
    /// The bar numbers' menu, about the place under `at`: a right-click on
    /// them, the loop brace on them or a section's name. Answers whether
    /// the press was the menu's.
    pub(super) fn open_ruler_menu(&mut self, target: Target, at: (u16, u16)) -> bool {
        // The cell's middle: the grid line whose label is drawn in it (see
        // `lane_tick_mid`). The bar is the one the cell ends in: a bar's
        // number is drawn in the cell its line falls in.
        let Some(tick) = self.lane_tick_within(at.0).and(self.lane_tick_mid(at.0)) else { return false };
        let Some((_, cell_end)) = self.lane_column_span(at.0) else { return false };
        if self.make_way(target, false) {
            return true;
        }
        if self.nav.razor.on {
            self.leave_razor();
        }
        self.release_held_clip();
        // The brace's own menu: the loop editor's keys, the editor on it.
        if matches!(target, Target::Brace(_)) {
            return self.open_brace_menu(at);
        }
        // The place on the grid, for a section pasted here; the bar's
        // items take the bar it is in.
        let here = self.grid_place(tick).max(0);
        let map = &self.nav.tempo;
        let start = map.bar_start(map.bar_at(cell_end - 1));
        let title = ruler::at_words(map, start);
        let begun = ruler::point_at(map, RulerRow::Section, start).is_some();
        let lifted = self.nav.section_clip.is_some();
        let standing = self.standing(Scope::Ruler, |action| match action {
            MenuAction::AddSection => (begun, None),
            MenuAction::PasteSection => (!lifted, None),
            _ => (false, None),
        });
        let mut menu = ContextMenu::new(Scope::Ruler, title, self.nav.track_cursor, at, standing);
        (menu.tick, menu.place) = (Some(start), Some(here));
        self.nav.context_menu = Some(menu);
        true
    }

    /// The loop brace's menu: what is between its markers, on every track
    /// — copied, cut, stamped, repeated — as the loop editor's keys do it.
    fn open_brace_menu(&mut self, at: (u16, u16)) -> bool {
        self.nav.loop_editor.focus();
        let (lifted, on) = (self.nav.section_clip.is_some(), self.nav.loop_editor.enabled);
        let standing = self.standing(Scope::Brace, |action| match action {
            MenuAction::LoopKey('p' | 'P') => (!lifted, None),
            MenuAction::LoopKey('\n') => (false, Some(on)),
            _ => (false, None),
        });
        let title = format!("loop {}", self.nav.loop_editor.display(&self.nav.tempo));
        self.nav.context_menu = Some(ContextMenu::new(Scope::Brace, title, self.nav.track_cursor, at, standing));
        true
    }

    /// The ruler up with its cursor on `row` at `tick`, a point it carried
    /// put down first.
    pub(super) fn ruler_on(&mut self, row: RulerRow, tick: i64) {
        if !self.nav.ruler.open {
            self.toggle_ruler();
        }
        self.drop_held_edit();
        self.nav.ruler.row = row;
        self.nav.ruler.cursor = tick;
    }

    /// The strip row's menu, about the bar under `at`: the bar numbers'
    /// own on the sections row, the row's keys on the others. The cursor
    /// goes there first, so the menu and the keys after it agree.
    pub(super) fn open_strip_menu(&mut self, row: RulerRow, at: (u16, u16)) -> bool {
        let Some(tick) = self.strip_tick(row, at.0) else { return false };
        self.ruler_on(row, tick);
        let scope = match row {
            RulerRow::Section => return self.open_ruler_menu(Target::Strip(row), at),
            RulerRow::Tempo => Scope::TempoRow,
            RulerRow::Signature => Scope::SignatureRow,
            RulerRow::Chords => Scope::ChordRow,
        };
        let title = ruler::at_words(&self.nav.tempo, tick);
        // An item whose key would refuse here is dim, as on every menu.
        let (map, chords) = (&self.nav.tempo, &self.nav.chords);
        let track = self.nav.tracks.get(self.nav.track_cursor);
        let refused = |key: char| match key {
            'r' => ruler::toggle_ramp(map, tick).is_err(),
            'd' if row == RulerRow::Chords => ruler::delete_chord(chords, tick).is_err(),
            'd' => ruler::delete(map, row, tick).is_err(),
            'f' => track.is_none_or(|t| t.follow_refusal().is_some() || t.chordulator_leads()),
            _ => false,
        };
        let standing = self.standing(scope, |action| match action {
            MenuAction::RulerKey(key) => (refused(key), None),
            _ => (false, None),
        });
        let mut menu = ContextMenu::new(scope, title, self.nav.track_cursor, at, standing);
        menu.tick = Some(tick);
        self.nav.context_menu = Some(menu);
        true
    }

    /// An item of the bar numbers', the brace's or a strip row's menu.
    pub(super) fn run_ruler_item(&mut self, action: MenuAction, menu: &ContextMenu) {
        let here = menu.tick.unwrap_or(0);
        let map = Arc::clone(&self.nav.tempo);
        let bar = map.bar_start(map.bar_at(here));
        match action {
            // The brace on the bar, switched on as Enter on a section
            // braces it, and its editor focused as Space L focuses it, so
            // h/l and H/L reshape it from there.
            MenuAction::LoopBar => {
                self.brace_span(bar, map.bar_start(map.bar_at(bar) + 1));
                self.nav.loop_editor.focus();
                self.flash(format!("loop on {} \u{b7} h/l H/L reshape it \u{b7} esc", ruler::at_words(&map, bar)));
            }
            // The section copied, stamped where the bar numbers were
            // right-clicked: the brace there first, as long as the
            // section, then `p` — the brace leapfrogs on, ready for more.
            MenuAction::PasteSection => {
                let at = menu.place.unwrap_or(here);
                if let Some(len) = self.nav.section_clip.as_ref().map(|s| s.len_ticks) {
                    self.edit_loop_range(|l, _| l.set_region(at, at + len));
                }
                self.nav.loop_editor.focus();
                self.press_code(KeyCode::Char('p'), KeyModifiers::NONE);
            }
            // The loop editor's own key, the editor on the brace.
            MenuAction::LoopKey(key) => {
                self.nav.loop_editor.focus();
                let code = if key == '\n' { KeyCode::Enter } else { KeyCode::Char(key) };
                self.press_code(code, KeyModifiers::NONE);
            }
            // The strip's row right-clicked, its key pressed at the bar.
            MenuAction::RulerKey(key) => {
                if let Some(row) = strip_row(menu.scope) {
                    self.ruler_on(row, here);
                    self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
                }
            }
            // The ruler's own keys on its sections row, at the bar.
            MenuAction::AddSection | MenuAction::SongEnd => {
                self.ruler_on(RulerRow::Section, bar);
                let key = if action == MenuAction::AddSection { 'a' } else { 'e' };
                self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
            }
            _ => {}
        }
    }
}
