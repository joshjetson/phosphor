//! Plugins in the terminal front end: the scan running in the background,
//! and the list they are picked from.
//!
//! The scan is the application's (`phosphor_app::plugins::scan`); what is
//! here is when it runs, how it is watched from the frame loop, and the
//! keys of the plugin list that opens from the bottom row of the
//! add-instrument and insert menus (`phosphor_app::state::plugin_browser`).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use phosphor_app::plugins::scan::{self, Scanning};
use phosphor_app::state::plugin_browser::Row;
use phosphor_app::state::PluginBrowser;

use super::App;

impl App {
    /// Start a scan of the plugin folders, unless one is running. The first
    /// one of a launch fills the menus from the cache before it starts, so
    /// they are full from the first frame. `manual` is the player asking —
    /// the skip list is tried again, and the result is said out loud.
    pub(crate) fn start_plugin_scan(&mut self, manual: bool) {
        if self.plugin_scan.is_some() {
            return;
        }
        if !manual {
            self.nav.plugin_scan.report = scan::load_cached();
        }
        let scanning = Scanning::start(manual);
        self.nav.plugin_scan.running = Some(scanning.line());
        self.plugin_scan = Some((scanning, manual));
    }

    /// Called every frame: the progress line while a scan runs, and its
    /// findings once it is done.
    pub(crate) fn poll_plugin_scan(&mut self) {
        let Some((scanning, manual)) = self.plugin_scan.take() else { return };
        if !scanning.is_finished() {
            self.nav.plugin_scan.running = Some(scanning.line());
            self.plugin_scan = Some((scanning, manual));
            return;
        }
        let before = self.nav.plugin_scan.report.found;
        let report = scanning.finish();
        self.nav.plugin_scan.running = None;
        // A background scan speaks only when it has news: plugins that were
        // not there before. One the player started always answers.
        let message = if report.stopped {
            Some(format!("scan stopped \u{00b7} {} \u{00b7} rescan finishes the rest", report.summary()))
        } else if manual || report.found > before {
            Some(format!("found {}", report.summary()))
        } else {
            None
        };
        if let Some(message) = message {
            crate::debug_log::system(&format!("plugin scan: {message}"));
            self.flash(message);
        }
        self.nav.plugin_scan.report = report;
        if let Some(browser) = self.nav.plugin_browser_mut() {
            browser.cursor = 0;
        }
    }

    /// Open the plugin list in the menu that is up — instruments from the
    /// add-instrument menu, effects from the insert menu.
    pub(crate) fn open_plugin_browser(&mut self, instrument: bool) {
        let browser = Some(PluginBrowser::new(instrument));
        if instrument {
            self.nav.instrument_modal.plugins = browser;
        } else {
            self.nav.fx_menu.plugins = browser;
        }
    }

    /// The plugin list's keys, while it is open. `true` when the key was
    /// its to take.
    pub(crate) fn handle_plugin_browser_key(&mut self, key: KeyEvent) -> bool {
        let rows = match self.nav.plugin_browser() {
            Some(browser) => browser.rows(&self.nav.plugin_scan, &self.nav.recent_plugins).len(),
            None => return false,
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let owns_letters = self.nav.plugin_browser().is_some_and(PluginBrowser::list_owns_letters);
        match key.code {
            KeyCode::Esc => {
                // One step back at a time: a running scan first — its line
                // is on this list, saying `esc stops` — then the typed
                // filter, then the list itself, back to the menu.
                if let Some((scanning, _)) = &self.plugin_scan {
                    scanning.cancel();
                } else if let Some(browser) = self.nav.plugin_browser_mut().filter(|b| !b.filter.is_empty()) {
                    browser.filter.clear();
                    browser.cursor = 0;
                } else {
                    self.close_plugin_browser();
                }
            }
            KeyCode::Backspace => {
                if !self.nav.plugin_browser_mut().is_some_and(PluginBrowser::backspace) {
                    self.close_plugin_browser();
                }
            }
            KeyCode::Down => self.move_plugin_cursor(1, rows),
            KeyCode::Up => self.move_plugin_cursor(-1, rows),
            KeyCode::Char('n') if ctrl => self.move_plugin_cursor(1, rows),
            KeyCode::Char('p') if ctrl => self.move_plugin_cursor(-1, rows),
            KeyCode::Char(_) if ctrl => {}
            KeyCode::Char('j') if owns_letters => self.move_plugin_cursor(1, rows),
            KeyCode::Char('k') if owns_letters => self.move_plugin_cursor(-1, rows),
            // A search does not start with a space.
            KeyCode::Char(' ') if owns_letters => {}
            KeyCode::Char(ch) => {
                if let Some(browser) = self.nav.plugin_browser_mut() {
                    browser.type_letter(ch);
                }
            }
            KeyCode::Enter => match self.nav.plugin_row() {
                Some(Row::Rescan | Row::Skipped(_)) => self.start_plugin_scan(true),
                Some(Row::Plugin(_)) | None => {}
            },
            _ => {}
        }
        true
    }

    fn move_plugin_cursor(&mut self, delta: isize, rows: usize) {
        if let Some(browser) = self.nav.plugin_browser_mut() {
            browser.move_cursor(delta, rows);
        }
    }

    /// Back from the plugin list to the menu it opened from.
    fn close_plugin_browser(&mut self) {
        self.nav.instrument_modal.plugins = None;
        self.nav.fx_menu.plugins = None;
    }
}
