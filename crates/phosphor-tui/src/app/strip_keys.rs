//! Keys → a strip's own page: the right side of a return's, the master's
//! or a group's clip view (see `ui::strip_panel`).

use super::*;

impl App {
    /// One key on a strip's page. `h` and `Esc` go back to its rack, where
    /// its effects are; `a` adds one from there. The master's page has its
    /// controls' keys first (see `App::master_page_key`).
    pub(crate) fn handle_strip_page_keys(&mut self, key: crossterm::event::KeyEvent) {
        if self.nav.master_page_shown() && self.master_page_key(key.code) {
            return;
        }
        match key.code {
            KeyCode::Char('h') | KeyCode::Left => self.nav.clip_view.focus = ClipViewFocus::FxPanel,
            KeyCode::Char('a') => {
                self.nav.clip_view.focus = ClipViewFocus::FxPanel;
                self.nav.open_fx_menu();
            }
            KeyCode::Esc => self.nav.escape(),
            _ => {}
        }
    }
}
