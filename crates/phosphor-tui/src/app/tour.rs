//! App methods: the first-run tour.
//!
//! The steps, the keys and the first-launch decision are in
//! `phosphor_app::tour`; this is where the running app starts it, routes
//! keys to it while it is up and says how it ended. The disk is touched
//! only from the real launch path (see [`crate::run`]), never from
//! `App::new`, so no test ever meets the tour by constructing an app.

use super::*;
use crossterm::event::{KeyEvent, KeyModifiers};
use phosphor_app::tour::Ended;

impl App {
    /// On the very first launch on this computer, put the tour up and
    /// remember it was shown. Answers whether it did, so the launch shows
    /// the "what's new" card only when it did not: a new player gets one
    /// card, not two.
    pub(crate) fn start_tour_on_first_launch(&mut self) -> bool {
        if !phosphor_app::tour::first_launch() {
            return false;
        }
        phosphor_app::tour::mark_shown(env!("CARGO_PKG_VERSION"));
        self.nav.tour.start(false);
        true
    }

    /// "tour" in help: the cards again, and back to help after.
    pub(crate) fn start_tour_from_help(&mut self) {
        self.nav.tour.start(true);
    }

    /// A key while the tour is up. Answers whether the tour took it: every
    /// key while it is up, except Ctrl+C, which ends the tour and goes on
    /// to ask about quitting — a new player is never trapped.
    pub(crate) fn tour_key(&mut self, key: KeyEvent) -> bool {
        if !self.nav.tour.is_open() {
            return false;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
        let ended = match key.code {
            KeyCode::Char('c') if ctrl => {
                self.nav.tour.close();
                return false;
            }
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => self.nav.tour.advance(),
            KeyCode::Char('h') | KeyCode::Left => {
                self.nav.tour.back();
                None
            }
            KeyCode::Esc => self.nav.tour.close(),
            _ => None,
        };
        if let Some(ended) = ended {
            self.tour_ended(ended);
        }
        true
    }

    /// Say how it ended and where it lives; opened from help, go back to
    /// the help list with the tour's row under the cursor.
    fn tour_ended(&mut self, ended: Ended) {
        let from_help = self.nav.tour.from_help();
        if from_help {
            self.nav.space_menu.open = true;
            self.nav.space_menu.section = phosphor_app::state::SpaceMenuSection::Help;
            self.nav.space_menu.cursor = phosphor_app::state::HELP_TOPICS
                .iter()
                .position(|t| t.title == phosphor_app::state::TOUR_TOPIC)
                .unwrap_or(0);
        }
        self.flash(ended.words(from_help));
    }
}
