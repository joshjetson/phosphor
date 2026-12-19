//! The keys of the Space menu's search (`/`): every letter types — h j k l
//! and Space too — the arrows or Ctrl+J/K move, Enter runs what is under
//! the cursor, Backspace takes a letter back (and on nothing goes back to
//! the sheet), Esc clears the text and then closes the menu.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::App;

impl App {
    pub(crate) fn handle_space_search_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let menu = &mut self.nav.space_menu;
        match key.code {
            KeyCode::Esc => {
                if !menu.clear_search() {
                    menu.search = None;
                    menu.open = false;
                }
            }
            KeyCode::Backspace => menu.backspace(),
            KeyCode::Down => menu.move_down(),
            KeyCode::Up => menu.move_up(),
            KeyCode::Char('j') if ctrl => menu.move_down(),
            KeyCode::Char('k') if ctrl => menu.move_up(),
            KeyCode::Enter => {
                if let Some(action) = self.nav.enter() {
                    crate::debug_log::user(&format!("space search: Enter → {action:?}"));
                    self.handle_space_action(action);
                }
            }
            KeyCode::Char(ch) if !ctrl => menu.type_letter(ch),
            _ => {}
        }
    }
}
