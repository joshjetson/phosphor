//! Keys → a strip's own page: the right side of a return's, the master's
//! or a group's clip view (see `ui::strip_panel`).

use super::*;

impl App {
    /// One key on a strip's page. `h` and `Esc` go back to its rack, where
    /// its effects are; `a` adds one from there. On the master's, `Enter`
    /// starts the loudness reading over.
    pub(crate) fn handle_strip_page_keys(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Enter if self.nav.master_page_shown() => self.reset_master_reading(),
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
