//! The undo history behind Space+Z, in the terminal front end: opening it,
//! its keys, and the jump. What the list holds and what it says are the
//! application's — see `phosphor_app::state::history`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use phosphor_app::state::history::{self, Jump};

use super::plugin_ops::{short_name, PluginWait};
use super::App;

impl App {
    /// Space+Z: open the history on now, or close it when it is up.
    pub(crate) fn toggle_history(&mut self) {
        if self.nav.history.open {
            return self.nav.history.close();
        }
        // A carry on the ruler becomes its step before the list is read,
        // as it does before any undo.
        self.drop_ruler_hold();
        let stack = &self.nav.undo_stack;
        if stack.done().is_empty() && stack.undone().is_empty() {
            return self.flash("nothing to undo yet");
        }
        self.nav.history.show(&self.nav.undo_stack);
    }

    /// The card's keys. Space is left to the menu, so Space+Z closes it
    /// and the transport stays where it always is.
    pub(crate) fn handle_history_key(&mut self, key: KeyEvent) {
        let stack = &self.nav.undo_stack;
        let history = &mut self.nav.history;
        match key.code {
            KeyCode::Esc => history.close(),
            KeyCode::Char('j') | KeyCode::Down => history.move_cursor(stack, 1),
            KeyCode::Char('k') | KeyCode::Up => history.move_cursor(stack, -1),
            KeyCode::Char('g') | KeyCode::Home => history.move_cursor(stack, -isize::MAX),
            KeyCode::Char('G') | KeyCode::End => history.move_cursor(stack, isize::MAX),
            KeyCode::Enter => self.jump_in_history(),
            KeyCode::Char('u') => {
                self.perform_undo();
                self.nav.history.follow_now(&self.nav.undo_stack);
            }
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.perform_redo();
                self.nav.history.follow_now(&self.nav.undo_stack);
            }
            _ => {}
        }
    }

    /// Enter: move the song to the cursor's row — as many presses of `u`
    /// or Ctrl+R as the rows between, down the same road, with one word on
    /// the status bar instead of one per step. The jump is not a step of
    /// its own: the steps it passed stay on the stack to go forward again.
    ///
    /// Refused while a take is being made, or is still landing: the steps
    /// would move under the recorder. Going forward over a step that brings
    /// a plugin back waits a frame to say so, and keeps a version first, as
    /// picking one from the list does — a plugin that crashes on load takes
    /// the song with it.
    fn jump_in_history(&mut self) {
        if self.recording_rolls() || self.nav.recording_grace > 0 {
            return self.flash("stop to jump \u{00b7} u still scraps the pass");
        }
        let jump = self.nav.history.jump(&self.nav.undo_stack);
        if let Jump::Forward(steps) = jump {
            let undone = self.nav.undo_stack.undone();
            // Redo takes from the end: the last `steps` are the ones ahead.
            let ahead = &undone[undone.len() - steps..];
            if let Some(id) = ahead.iter().rev().find_map(|step| step.after.plugin_brought_back()) {
                self.flash(format!("loading {}\u{2026}", short_name(id)));
                self.plugin_wait = Some(PluginWait::Forward { id, steps });
                return;
            }
        }
        self.move_through_history(jump);
    }

    /// The jump itself, and the one word on it.
    pub(crate) fn move_through_history(&mut self, jump: Jump) {
        match jump {
            Jump::Here => {}
            Jump::Back(n) => {
                for _ in 0..n {
                    self.step_back();
                }
            }
            Jump::Forward(n) => {
                for _ in 0..n {
                    self.step_forward();
                }
            }
        }
        self.nav.history.follow_now(&self.nav.undo_stack);
        self.flash(history::landed_words(&self.nav.undo_stack, jump));
    }
}
