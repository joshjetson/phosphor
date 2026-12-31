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
use phosphor_app::state::narrowing::Narrowing;
use phosphor_app::state::plugin_browser::{Row, RECENT};
use phosphor_app::state::{FxType, InstrumentType, PluginBrowser};

use super::App;

/// A plugin about to load, held for one frame so the screen can say so
/// first: a pick from the list, or a jump forward through the undo history
/// over a step that brings one back.
pub(crate) enum PluginWait {
    /// A new track playing it (`instrument`), or an insert on the track
    /// under the cursor.
    Pick { id: PluginId, instrument: bool },
    /// That many redos, the first plugin among them `id`.
    Forward { id: PluginId, steps: usize },
}

/// A plugin's name as a short message carries it.
pub(crate) fn short_name(id: PluginId) -> String {
    phosphor_app::state::elide_right(&plugins::name(id), 20)
}

/// What the bottom bar says when a plugin the player picked would not load:
/// its name and the reason, kept to what a small terminal shows.
pub(crate) fn plugin_failed(id: PluginId) -> String {
    let why = plugins::why_missing(id).unwrap_or_else(|| "would not load".into());
    let line = format!("{} {why}", short_name(id));
    format!("{} \u{00b7} pick another", phosphor_app::state::elide_right(&line, 44))
}

impl App {
    /// The real launch's first step: this run may write the player's
    /// files, and the ones it keeps are read — the recent plugins, the add
    /// browser's recents and favourites, the Dream Synth's banks.
    pub(crate) fn open_player_files(&mut self) {
        plugins::arm();
        self.read_player_files(phosphor_app::dream::library::Library::default_path());
    }

    /// The player's files read, the Dream Synth's from `dream`: what a run
    /// that writes them starts from. A test names a scratch file.
    pub(crate) fn read_player_files(&mut self, dream: Option<std::path::PathBuf>) {
        self.nav.recent_plugins = plugins::recent::load();
        self.nav.instrument_modal.prefs = phosphor_app::state::add_browser::prefs::Prefs::load();
        self.nav.fx_menu.prefs = phosphor_app::state::fx_browser::FxPrefs::load();
        self.nav.dream = phosphor_app::state::dream_panel::DreamPanel::new(phosphor_app::dream::library::Library::load(dream));
    }

    /// What the real launch does for plugins, and only the real launch: say
    /// that this run may write what it learns into Phosphor's folder, bring
    /// back the recent list (and the add browser's recents and favourites,
    /// kept by the same rule), start keeping saved versions — offering the
    /// newest back when the last run did not exit, a plugin's crash or any
    /// other — then ask about a plugin that crashed it, and start the
    /// background scan.
    pub(crate) fn start_plugins(&mut self) {
        self.open_player_files();
        let crashed = plugins::crash::last_run();
        let copy = crashed.as_ref().and_then(|(note, _)| note.autosave.clone()).filter(|p| p.is_file());
        if let Some((note, times)) = crashed {
            // Held back unless the answer is yes: the safe answer is the one
            // that needs no key.
            plugins::crash::hold_back(&note);
            self.crashed_plugin = Some((note, times < 2));
        }
        if !self.start_versions(plugins::autosave_dir(), copy) {
            self.ask_about_crashed_plugin();
        }
        // A run that crashed left its unsaved recordings behind: they go,
        // but for the ones a saved version can still bring back.
        let swept = phosphor_app::audio_track::scratch::sweep_stale(|| self.untitled_audio());
        if swept > 0 {
            crate::debug_log::log("RECORD", &format!("{swept} old scratch folder(s) swept"));
        }
        self.start_plugin_scan(false);
    }

    /// The question after a crash about the plugin that caused it — after
    /// the one about the song, when there was one: may it load again? A
    /// plugin that crashed twice is not asked about — it is skipped until a
    /// rescan, and the bar says so.
    pub(crate) fn ask_about_crashed_plugin(&mut self) {
        let Some((note, ask)) = &self.crashed_plugin else { return };
        let name = phosphor_app::state::elide_right(&note.name, 20);
        if *ask {
            let question = format!("load {name} again? it crashed Phosphor  y/n");
            self.nav.confirm_modal.show(crate::state::ConfirmKind::LoadCrashedPlugin, &question);
        } else {
            self.flash(format!("{name} crashed again \u{00b7} skipped until a rescan (spc+a)"));
            self.crashed_plugin = None;
        }
    }

    /// The player said yes after a crash: go back to the version offered —
    /// with a plugin that crashed still held back, so it opens safely — and
    /// then ask about the plugin.
    pub(crate) fn open_crash_copy(&mut self) {
        self.restore_pending_version();
        self.ask_about_crashed_plugin();
    }

    /// The player said yes: the plugin that crashed last time may load.
    pub(crate) fn release_crashed_plugin(&mut self) {
        if let Some((note, _)) = self.crashed_plugin.take() {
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

    /// Keep the engine's delay compensation matching the mix: when how late
    /// any path is has changed, plan new delay lines here and send them.
    ///
    /// Read once a frame from the mirror — a lookup per plugin slot, tens to
    /// a few hundred on the screen's thread — rather than flagged at each of
    /// the dozen places a chain, an instrument or a bypass changes, where
    /// one missed would leave the mix out of time with nothing to show it.
    pub(crate) fn sync_compensation(&mut self) {
        if let Some(plan) = self.fresh_compensation() {
            let _ = self.engine.shared.mixer_command_tx.send(phosphor_core::mixer::MixerCommand::SetCompensation(plan));
        }
    }

    /// The plan for the mix as the mirror has it, when that differs from
    /// the last one sent — its total put on the screen and it remembered as
    /// sent.
    pub(crate) fn fresh_compensation(&mut self) -> Option<Box<phosphor_core::mixer::Compensation>> {
        let now = self.changed_latencies()?;
        let plan = phosphor_core::mixer::Compensation::plan(&now);
        self.sent_latencies(now, plan.total);
        Some(Box::new(plan))
    }

    /// The same for the control that moved a delay to send with it (see
    /// `write_fx_param`): where the lines in the mix serve the new delays
    /// as they are — a pitch shifter's mode turned, its reach the same —
    /// only the delays, so the turn allocates no lines; otherwise new ones.
    pub(crate) fn fresh_replan(&mut self) -> Option<phosphor_core::mixer::Replan> {
        use phosphor_core::mixer::{Compensation, Replan, Retime};
        let now = self.changed_latencies()?;
        let replan = if self.compensated.keeps_lines(&now) {
            Replan::Delays(Box::new(Retime::of(&now)))
        } else {
            Replan::Lines(Box::new(Compensation::plan(&now)))
        };
        self.sent_latencies(now, replan.total());
        Some(replan)
    }

    /// How late every path of the mix the mirror describes is, when that
    /// differs from what the last plan sent was for.
    fn changed_latencies(&self) -> Option<phosphor_core::mixer::Latencies> {
        let now = phosphor_app::plugins::latency::of_mirror(&self.nav.tracks, &self.nav.tempo, &self.nav.chord_map, self.nav.sample_rate);
        (now != self.compensated && (now.is_late() || self.compensated.is_late())).then_some(now)
    }

    /// A plan for `now` sent: its total on the screen, and it remembered.
    fn sent_latencies(&mut self, now: phosphor_core::mixer::Latencies, total: usize) {
        self.nav.audio_setup.plugin_delay = total;
        self.compensated = now;
    }

    /// Called every frame: the plugins' home duties (see
    /// `phosphor_host::live::service`), the delay compensation, the
    /// progress line while a scan runs, and its findings once it is done.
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
        if let Some((made, runs)) = phosphor_app::plugins::host::faces::rate_mismatch() {
            self.flash(format!("a plugin made for {made} Hz is silent at {runs} \u{00b7} reopen"));
        }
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
            // Short enough for the narrowest screen: the counts are on the
            // rescan row.
            Some("scan stopped \u{00b7} rescan for the rest".to_string())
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

    /// Open the effect plugins' list in the effects browser's Plugins
    /// section. The instrument plugins are the add browser's own Plugins
    /// family.
    pub(crate) fn open_plugin_browser(&mut self) {
        self.nav.fx_menu.point_at(phosphor_app::state::fx_browser::Entry::Plugins);
        self.nav.fx_menu.plugins = Some(PluginBrowser::new(false));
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
                Some(Row::Plugin(id)) => self.pick_plugin(id, false),
                None => {}
            },
            _ => {}
        }
        true
    }

    /// A plugin picked: a new track playing it, from the add browser, or
    /// an insert on the track under the cursor, from the insert menu.
    /// Either way it goes to the top of the recent ones.
    ///
    /// A plugin can take seconds to load, and the screen cannot draw while
    /// it does, so the pick is only noted here, with "loading …" on the
    /// bottom bar: the frame loop draws that, then loads it
    /// ([`App::load_waiting_plugin`]).
    pub(crate) fn pick_plugin(&mut self, id: PluginId, instrument: bool) {
        self.close_plugin_browser();
        self.nav.instrument_modal.close();
        self.nav.fx_menu.close();
        self.flash(format!("loading {}\u{2026}", short_name(id)));
        self.plugin_wait = Some(PluginWait::Pick { id, instrument });
    }

    /// The plugin waiting a frame, loaded now that the screen says so: a
    /// new track playing it, an insert on the track under the cursor, or
    /// the steps of a history jump that bring it back.
    pub(crate) fn load_waiting_plugin(&mut self) {
        let Some(wait) = self.plugin_wait.take() else { return };
        let (id, instrument) = match wait {
            PluginWait::Pick { id, instrument } => (id, instrument),
            PluginWait::Forward { id, steps } => {
                self.keep_before_plugin(id);
                return self.move_through_history(phosphor_app::state::history::Jump::Forward(steps));
            }
        };
        self.keep_before_plugin(id);
        if instrument {
            self.create_instrument_track_undoable(InstrumentType::Plugin(id));
        } else {
            let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx {
                track_idx: self.nav.track_cursor,
            });
            let outcome = self.nav.add_fx(FxType::Plugin(id));
            self.apply_fx_add(outcome);
            self.nav.commit_undo(before, "add effect");
        }
        if !plugins::is_missing(id) {
            self.remember_plugin(id);
            if instrument {
                let pick = phosphor_app::state::add_browser::Pick::instrument(InstrumentType::Plugin(id));
                self.nav.instrument_modal.prefs.remember(pick);
            }
        }
    }

    /// Keep a version of the song before a plugin is loaded into it,
    /// waited for, and name it in the crash note — because a plugin that
    /// crashes takes everything unsaved with it, and there is no catching
    /// that afterwards. A song with no changes since it was saved needs
    /// none: its file is the copy.
    fn keep_before_plugin(&mut self, id: PluginId) {
        if !self.versions.is_on() {
            return;
        }
        let kept = self
            .nav
            .undo_stack
            .is_changed()
            .then(|| self.keep_version_now(phosphor_app::versions::Reason::Plugin(plugins::name(id))))
            .flatten();
        plugins::crash::saved_aside(kept);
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

    /// Back from the plugin list to the effects browser's sections, on
    /// Plugins, where it opened from.
    fn close_plugin_browser(&mut self) {
        self.nav.fx_menu.plugins = None;
        self.nav.fx_menu.left();
    }
}
