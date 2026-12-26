//! App methods: the tracks pane's keys for the snap switch, the grid, the
//! menu and widening a selection across tracks — `#`, `` ` ``, `?` and
//! unheld `J`/`K` —
//! asked before the pane's own keys, so none of them is taken for an edit
//! of a frozen track: they change no music.

use super::*;

impl App {
    /// A key of the lanes' own, held clip or not: `#` snap on or off;
    /// `` ` `` the next grid; `?`
    /// (Shift+F10 and the Menu key, from a terminal that sends them) the
    /// right-click menu for what the cursor is on; and, on a selected clip
    /// not held, `J`/`K` (Shift+↓/↑) the selection widened to the track
    /// below or above. Answers whether it was one.
    pub(crate) fn arranger_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        if self.nav.fx_menu.open {
            return false;
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let widens = !self.nav.element_locked && self.nav.cursor_clip().is_some();
        match key.code {
            KeyCode::Char('#') => self.toggle_clip_snap(),
            KeyCode::Char('`') => self.step_lane_grid(),
            KeyCode::Char('?') | KeyCode::Menu => self.open_menu_here(),
            KeyCode::F(10) if shift => self.open_menu_here(),
            KeyCode::Char('J') if widens => self.widen_clip_selection_across(true),
            KeyCode::Char('K') if widens => self.widen_clip_selection_across(false),
            KeyCode::Down if widens && shift => self.widen_clip_selection_across(true),
            KeyCode::Up if widens && shift => self.widen_clip_selection_across(false),
            _ => return false,
        }
        true
    }
}
