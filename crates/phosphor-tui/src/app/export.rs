//! Space+B: the song as an audio file — the panel's keys, the questions it
//! asks, and the render it starts on a thread of its own.
//!
//! The panel's state is [`phosphor_app::state::export_panel`]; the job is
//! [`phosphor_app::export::Job`]. This file is the glue: it snapshots the
//! song, asks before it overwrites or exports with sounds missing, pauses
//! the transport, and watches the render once a frame so the screen keeps
//! drawing and Esc stops it without waiting.

use super::*;

use std::path::PathBuf;
use std::sync::Arc;

use phosphor_app::export::{self, stems, Failed, Job, Report, Running};
use phosphor_app::render::{Progress, Song};
use phosphor_app::state::export_panel::{self, Phase, Row};
use phosphor_app::state::PickerPurpose;

/// The render on its way: its thread, and the switch that stops it.
pub(crate) struct ExportJob {
    thread: std::thread::JoinHandle<Result<Report, Failed>>,
    progress: Arc<Progress>,
}

/// The `config.json` key the export folder is kept under.
const EXPORT_DIR_KEY: &str = "export_dir";

impl App {
    /// Space+B.
    pub(crate) fn open_export_panel(&mut self) {
        crate::debug_log::user("Space+b \u{2192} export panel");
        self.nav.export.folder = self.export_folder();
        // A stems export a crash cut short left its `.part` folder there:
        // gone before the panel names the next folder. Only one last
        // touched before this run began, and a minute ago at least — never
        // one another Phosphor is writing.
        let before = phosphor_app::process::started().min(std::time::SystemTime::now() - std::time::Duration::from_secs(60));
        stems::sweep_stale_parts(&self.nav.export.folder, before);
        // An untitled song opened from a MIDI file goes by that file's name.
        self.nav.export.default_stem = match &self.untitled_stem {
            Some(stem) if self.session_path.is_none() => stem.clone(),
            _ => export::default_name(self.session_path.as_deref(), export::today()),
        };
        self.nav.export.open(self.nav.sample_rate);
    }

    /// The folder exports go to: where the player last chose, else the
    /// music folder.
    pub(super) fn export_folder(&self) -> PathBuf {
        self.export_dir
            .clone()
            .or_else(|| phosphor_app::config::read(EXPORT_DIR_KEY)?.as_str().map(PathBuf::from))
            .or_else(phosphor_app::paths::export_dir)
            .unwrap_or_else(|| self.projects_dir())
    }

    /// One key while the panel is open. Every key is the panel's.
    pub(crate) fn handle_export_keys(&mut self, key: crossterm::event::KeyEvent) {
        match self.nav.export.phase {
            Phase::Running(_) => {
                if key.code == KeyCode::Esc {
                    self.cancel_export();
                }
            }
            Phase::Done(_) => match key.code {
                KeyCode::Esc => self.nav.export.close(),
                KeyCode::Enter => self.nav.export.phase = Phase::Settings,
                _ => {}
            },
            Phase::Settings => match key.code {
                KeyCode::Esc => self.nav.export.close(),
                KeyCode::Char('j') | KeyCode::Down => self.nav.export.move_cursor(1),
                KeyCode::Char('k') | KeyCode::Up => self.nav.export.move_cursor(-1),
                KeyCode::Char('h') | KeyCode::Left => self.nav.export.adjust(-1),
                KeyCode::Char('l') | KeyCode::Right => self.nav.export.adjust(1),
                KeyCode::Enter => match self.nav.export.row() {
                    Row::To => self.open_export_picker(),
                    Row::Export => self.request_export(),
                    // Enter on a setting steps it, round past the last
                    // choice, the way it toggles a switch everywhere else.
                    _ => self.nav.export.cycle(),
                },
                _ => {}
            },
        }
    }

    /// Enter on `to`: the export list, in the export folder, on this name.
    /// A folder that is not there yet is made — the music folder on a
    /// machine that has never exported — or, failing that, the nearest one
    /// above it opens.
    fn open_export_picker(&mut self) {
        let target = self.nav.export.target();
        let folder = phosphor_app::paths::browse_dir(self.nav.export.folder.clone());
        let purpose = PickerPurpose::Export(self.nav.export.settings.format);
        self.nav.file_picker.show(purpose, folder, None);
        // Stems go in a folder of their own, the mix's Master.wav with them.
        if self.nav.export.settings.stems() {
            self.nav.file_picker.stems = Some(phosphor_app::export::stems::plan(&self.nav).len() + 1);
        }
        if let Some(stem) = target.file_stem() {
            self.nav.file_picker.suggest_name(&stem.to_string_lossy());
        }
    }

    /// The picker's answer: the file to export to. Its name is the song's
    /// (saved with it); its folder is the player's, remembered for every
    /// song.
    pub(crate) fn choose_export_target(&mut self, path: PathBuf) {
        if let Some(dir) = path.parent() {
            self.export_dir = Some(dir.to_path_buf());
            self.nav.export.folder = dir.to_path_buf();
            // Not under test: a suite run must not move the player's own
            // export folder.
            if !cfg!(test) {
                phosphor_app::config::write(EXPORT_DIR_KEY, serde_json::Value::from(dir.display().to_string()));
            }
        }
        // The song's own name is not stored: a song renamed later exports
        // under its new name.
        let stem = export::with_audio_extension(&path, "wav")
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|stem| *stem != self.nav.export.default_stem);
        self.nav.export.settings.name = stem;
        self.nav.file_picker.close();
    }

    /// Enter on export: refuse while recording or when the settings cannot
    /// export this song, then ask about missing sounds, then about
    /// overwriting, then go. Refusals come first, so no question is
    /// answered for an export that was never going to happen.
    fn request_export(&mut self) {
        if self.engine.transport.is_recording() {
            self.flash("stop recording first (spc+r) \u{00b7} then export");
            return;
        }
        let brace = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        let settings = &self.nav.export.settings;
        if let Err(refused) = Job::check(&self.nav.tracks, &self.nav.tempo, settings, self.nav.sample_rate, brace) {
            return self.flash(refused.sentence());
        }
        let external = export_panel::external_synths(&self.nav.tracks);
        if external > 0 && self.nav.export.settings.format.is_audio() {
            let synths = if external == 1 { "1 external synth isn't" } else { "external synths aren't" };
            let question = format!("{synths} in the file \u{b7} export anyway?  y/n");
            self.nav.confirm_modal.show(ConfirmKind::ExportExternal, &question);
            return;
        }
        self.export_past_external();
    }

    /// The external-synths question answered yes, or never asked: on to
    /// the missing sounds.
    pub(crate) fn export_past_external(&mut self) {
        // A MIDI file holds notes, not the sounds behind them: a missing
        // sample, recording or plugin costs it nothing.
        let sounds = export_panel::missing_sounds(&self.nav.tracks);
        let plugins = export_panel::missing_plugins(&self.nav.tracks, &self.nav.tempo, &self.nav.chord_map);
        if let Some(question) = export_panel::missing_question(sounds, plugins)
            .filter(|_| self.nav.export.settings.format.is_audio())
        {
            self.nav.confirm_modal.show(ConfirmKind::ExportMissingSounds, &question);
            return;
        }
        self.export_past_missing_sounds();
    }

    /// The missing-sounds question answered yes, or never asked: ask about
    /// every file the export would replace, in one question.
    pub(crate) fn export_past_missing_sounds(&mut self) {
        // Stems go into a folder of their own, a new one every time:
        // there is nothing for them to replace.
        if self.nav.export.settings.stems() {
            return self.start_export();
        }
        let targets = self.nav.export.settings.targets(&self.nav.export.target());
        let existing: Vec<String> = targets
            .iter()
            .filter(|t| t.path.exists())
            .filter_map(|t| t.path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        if !existing.is_empty() {
            let message = format!("Overwrite {}?  y/n", existing.join(" and "));
            self.nav.confirm_modal.show(ConfirmKind::OverwriteExport, &message);
            return;
        }
        self.start_export();
    }

    /// Pause the transport, snapshot the song, and render it on a thread.
    pub(crate) fn start_export(&mut self) {
        // The render builds its own plugins from the state each slot
        // carries, so that state is read from the live ones first: the file
        // is what was being heard.
        self.nav.refresh_plugins();
        let song = Song::of(&self.nav);
        let brace = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        let target = self.nav.export.target();
        let mut job = match Job::new(song, &self.nav.export.settings, self.nav.sample_rate, brace, &target) {
            Ok(job) => job,
            Err(refused) => return self.flash(refused.sentence()),
        };
        self.nav.export.stem_count = None;
        if self.nav.export.settings.stems() {
            let files = stems::plan(&self.nav);
            if files.is_empty() {
                return self.flash("nothing heard to make stems of \u{00b7} check mutes and solos");
            }
            self.nav.export.stem_count = Some(files.len());
            job = job.with_stems(files, self.nav.export.stems_folder());
        }
        // An export is not heard: whatever was playing pauses where it is,
        // the way it does for every other job that takes the song over. A
        // MIDI file renders nothing, and is written before a pause would
        // be noticed.
        if self.nav.export.settings.format.is_audio() {
            self.stop_playback();
        }

        let progress = Arc::new(Progress::default());
        let running = Running::for_job(&job, Arc::clone(&progress));
        crate::debug_log::user(&format!("export \u{2192} {}", target.display()));
        let watched = Arc::clone(&progress);
        let thread = std::thread::Builder::new()
            .name("phosphor-export".into())
            .spawn(move || job.run(&watched));
        match thread {
            Ok(thread) => {
                self.export_job = Some(ExportJob { thread, progress });
                self.nav.export.phase = Phase::Running(running);
            }
            Err(e) => self.flash(format!("export could not start: {e}")),
        }
    }

    /// Esc while rendering: ask the render to stop. It notices within a
    /// block, takes its `.part` files with it, and the next frame's poll
    /// says so — the screen does not wait for it.
    fn cancel_export(&mut self) {
        if let Some(job) = &self.export_job {
            job.progress.cancel.store(true, Ordering::Relaxed);
        }
        if let Phase::Running(running) = &mut self.nav.export.phase {
            running.cancelling = true;
        }
    }

    /// Once a frame: has the render finished?
    pub(crate) fn poll_export(&mut self) {
        if self.export_job.as_ref().is_some_and(|job| job.thread.is_finished()) {
            self.collect_export();
        }
    }

    /// Quitting: stop a render that is still going and wait for it, so its
    /// `.part` files are gone before the application is.
    pub(crate) fn abandon_export(&mut self) {
        let Some(job) = self.export_job.take() else { return };
        job.progress.cancel.store(true, Ordering::Relaxed);
        let _ = job.thread.join();
    }

    /// Show what came of a finished render.
    fn collect_export(&mut self) {
        let Some(job) = self.export_job.take() else { return };
        let asked_to_stop = job.progress.cancel.load(Ordering::Relaxed);
        let outcome = job.thread.join().unwrap_or_else(|_| Err(Failed::Write("the render stopped".into())));
        match outcome {
            Ok(report) => {
                let name = report
                    .paths
                    .first()
                    .and_then(|p| p.file_name())
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                crate::debug_log::user(&format!("export done: {}", report.lines().join(" | ")));
                // Esc pressed after the last block was down: the files are
                // whole, and saying "cancelled" would be a lie.
                if asked_to_stop {
                    self.flash(format!("too late to cancel \u{00b7} {name} was already finished"));
                } else {
                    self.flash(format!("exported \u{00b7} {name}"));
                }
                self.nav.export.phase = Phase::Done(report);
            }
            Err(failed) => {
                self.nav.export.phase = Phase::Settings;
                self.flash(failed.sentence());
            }
        }
    }
}
