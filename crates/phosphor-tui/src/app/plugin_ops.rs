//! Plugins in the terminal front end: the scan running in the background,
//! and the list they are picked from.
//!
//! The scan is the application's (`phosphor_app::plugins::scan`); what is
//! here is when it runs, how it is watched from the frame loop, and the
//! keys of the plugin list that opens from the bottom row of the
//! add-instrument and insert menus (`phosphor_app::state::plugin_browser`).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use phosphor_app::plugins::scan::{self, Scanning};
use phosphor_app::plugins::{self, PluginId};
use phosphor_app::state::plugin_browser::{Row, RECENT};
use phosphor_app::state::{FxType, InstrumentType, PluginBrowser};

use super::App;

/// What the bottom bar says when a plugin the player picked would not load.
pub(crate) fn plugin_failed(id: PluginId) -> String {
    let why = plugins::why_missing(id).unwrap_or_else(|| "would not load".into());
    format!("{} {why} \u{00b7} try again, or pick another", plugins::name(id))
}

impl App {
    /// What the real launch does for plugins, and only the real launch: say
    /// that this run may write what it learns into Phosphor's folder, bring
    /// back the recent list, ask about a plugin that crashed the last run,
    /// and start the background scan.
    pub(crate) fn start_plugins(&mut self) {
        plugins::arm();
        self.nav.recent_plugins = plugins::recent::load();
        if let Some((note, times)) = plugins::crash::last_run() {
            // Held back unless the answer is yes: the safe answer is the one
            // that needs no key.
            plugins::crash::hold_back(&note);
            if times >= 2 {
                self.flash(format!(
                    "{} crashed Phosphor again while loading \u{00b7} skipped until you rescan (Space A \u{203a} plugins)",
                    note.name
                ));
            } else {
                let question = format!("{} crashed Phosphor last time \u{2014} load it anyway?  y/n", note.name);
                self.nav.confirm_modal.show(crate::state::ConfirmKind::LoadCrashedPlugin, &question);
                self.crashed_plugin = Some(note);
            }
        }
        self.start_plugin_scan(false);
    }

    /// The player said yes: the plugin that crashed last time may load.
    pub(crate) fn release_crashed_plugin(&mut self) {
        if let Some(note) = self.crashed_plugin.take() {
            plugins::crash::release(&note);
        }
    }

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

    /// Called every frame: the plugins' home duties (see
    /// `phosphor_host::live::service`), the progress line while a scan
    /// runs, and its findings once it is done.
    /// Keep the engine's delay compensation matching the mix: when how late
    /// any path is has changed, plan new delay lines here and send them.
    ///
    /// Read once a frame from the mirror — a lookup per plugin slot, tens to
    /// a few hundred on the screen's thread — rather than flagged at each of
    /// the dozen places a chain, an instrument or a bypass changes, where
    /// one missed would leave the mix out of time with nothing to show it.
    pub(crate) fn sync_compensation(&mut self) {
        use phosphor_core::mixer::{Compensation, MixerCommand};
        let now = phosphor_app::plugins::latency::of_mirror(&self.nav.tracks);
        if now == self.compensated || !(now.is_late() || self.compensated.is_late()) {
            return;
        }
        let plan = Compensation::plan(&now);
        self.nav.audio_setup.plugin_delay = plan.total;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetCompensation(Box::new(plan)));
        self.compensated = now;
    }

    pub(crate) fn poll_plugins(&mut self) {
        // What the mix has finished with is dropped here, on the thread its
        // plugins live on; then the plugins' own requests are answered.
        if let Some(retired) = &self.retired {
            while let Ok(done) = retired.try_recv() {
                drop(done);
            }
        }
        phosphor_app::plugins::host::live::service();
        self.sync_compensation();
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
                Some(Row::Plugin(id)) => self.pick_plugin(id),
                None => {}
            },
            _ => {}
        }
        true
    }

    /// The plugin under the cursor, picked: a new track playing it, from the
    /// add-instrument menu, or an insert on the track under the cursor,
    /// from the insert menu. Either way it goes to the top of the recent
    /// ones.
    fn pick_plugin(&mut self, id: PluginId) {
        let instrument = self.nav.plugin_browser().is_some_and(|b| b.instrument);
        self.close_plugin_browser();
        self.autosave_before_plugin();
        if instrument {
            self.nav.instrument_modal.open = false;
            self.create_instrument_track_undoable(InstrumentType::Plugin(id));
        } else {
            self.nav.fx_menu.open = false;
            let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx {
                track_idx: self.nav.track_cursor,
            });
            let outcome = self.nav.add_fx(FxType::Plugin(id));
            self.apply_fx_add(outcome);
            self.nav.commit_undo(before, "add effect");
        }
        if !plugins::is_missing(id) {
            self.remember_plugin(id);
        }
    }

    /// Save the song aside before a plugin is loaded into it — to
    /// `autosave/<song>.phos` in Phosphor's folder, never over the song's
    /// own file — because a plugin that crashes takes everything unsaved
    /// with it, and there is no catching that afterwards.
    fn autosave_before_plugin(&mut self) {
        let Some(dir) = plugins::autosave_dir() else { return };
        self.nav.refresh_plugins();
        let name = self
            .session_path
            .as_deref()
            .and_then(std::path::Path::file_stem)
            .map_or_else(|| "untitled".to_string(), |s| s.to_string_lossy().into_owned());
        let path = dir.join(format!("{name}.phos"));
        if let Err(e) = crate::session::save(&path, &self.nav, &self.engine.transport) {
            crate::debug_log::system(&format!("autosave before a plugin: {e}"));
        }
    }

    /// Put `id` at the top of the recently used plugins, and keep the list.
    fn remember_plugin(&mut self, id: PluginId) {
        let recent = &mut self.nav.recent_plugins;
        recent.retain(|&r| r != id);
        recent.insert(0, id);
        recent.truncate(RECENT);
        plugins::recent::save(recent);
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
