//! Space+B: the song as an audio file — the panel's keys, the questions it
//! asks, and the render it starts on a thread of its own.
//!
//! The panel's state is [`phosphor_app::state::export_panel`]; the job is
//! [`phosphor_app::export::Job`]. This file is the glue: it snapshots the
//! song, asks before it overwrites or exports with sounds missing, stops the
//! transport, and watches the render once a frame so the screen keeps
//! drawing and Esc stops it at once.

use super::*;

use std::path::PathBuf;
use std::sync::Arc;

use phosphor_app::export::{self, Failed, Job, Report};
use phosphor_app::render::{Progress, Song};
use phosphor_app::state::export_panel::{self, Phase, Row, Running};
use phosphor_app::state::PickerPurpose;
use phosphor_app::timeline::{bars_covering, TICKS_PER_BAR};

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
        if self.export_job.is_some() {
            // Already rendering: the panel opens on its progress.
            self.nav.export.open = true;
            return;
        }
        crate::debug_log::user("Space+b \u{2192} export panel");
        self.nav.export.folder = self.export_folder();
        self.nav.export.stem = export::default_name(self.session_path.as_deref(), export::today());
        self.nav.export.open();
    }

    /// The folder exports go to: where the player last chose, else the
    /// music folder.
    fn export_folder(&self) -> PathBuf {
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
                KeyCode::Char('h') | KeyCode::Left => {
                    self.nav.export.adjust(-1);
                }
                KeyCode::Char('l') | KeyCode::Right => {
                    self.nav.export.adjust(1);
                }
                KeyCode::Enter => match self.nav.export.row() {
                    Row::To => self.open_export_picker(),
                    Row::Export => self.request_export(),
                    // Enter on a setting steps it, the way it toggles a
                    // switch everywhere else.
                    _ => {
                        self.nav.export.adjust(1);
                    }
                },
                _ => {}
            },
        }
    }

    /// Enter on `to`: the save picker, in the export folder, on this name.
    fn open_export_picker(&mut self) {
        let target = self.nav.export.target();
        let folder = target.parent().map_or_else(|| self.nav.export.folder.clone(), std::path::Path::to_path_buf);
        let purpose = PickerPurpose::ExportAudio(self.nav.export.settings.format);
        self.nav.file_picker.show(purpose, folder, None);
        if let Some(stem) = target.file_stem() {
            self.nav.file_picker.suggest_name(&stem.to_string_lossy());
        }
    }

    /// The picker's answer: the file to export to, and its folder
    /// remembered for next time.
    pub(crate) fn choose_export_target(&mut self, path: PathBuf) {
        if let Some(dir) = path.parent() {
            self.export_dir = Some(dir.to_path_buf());
            // Not under test: a suite run must not move the player's own
            // export folder.
            if !cfg!(test) {
                phosphor_app::config::write(EXPORT_DIR_KEY, serde_json::Value::from(dir.display().to_string()));
            }
        }
        self.nav.export.named = Some(path);
        self.nav.file_picker.close();
    }

    /// Enter on export: refuse while recording, ask about missing sounds,
    /// then about overwriting, then go.
    fn request_export(&mut self) {
        if self.engine.transport.is_recording() {
            self.flash("stop recording first \u{00b7} an export plays the song from the top");
            return;
        }
        let missing = export_panel::missing_sounds(&self.nav.tracks);
        if missing > 0 {
            let message = format!(
                "{missing} sound{} missing \u{2014} export anyway?  y/n",
                if missing == 1 { " is" } else { "s are" }
            );
            self.nav.confirm_modal.show(ConfirmKind::ExportMissingSounds, &message);
            return;
        }
        self.export_past_missing_sounds();
    }

    /// The missing-sounds question answered yes, or never asked.
    pub(crate) fn export_past_missing_sounds(&mut self) {
        let targets = self.nav.export.settings.targets(&self.nav.export.target());
        if let Some(existing) = targets.iter().find(|t| t.exists()) {
            let name = existing.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            self.nav.confirm_modal.show(ConfirmKind::OverwriteExport, &format!("Overwrite {name}?  y/n"));
            return;
        }
        self.start_export();
    }

    /// Stop the transport, snapshot the song, and render it on a thread.
    pub(crate) fn start_export(&mut self) {
        let song = Song { tracks: self.nav.tracks.clone(), tempo_bpm: self.engine.transport.tempo_bpm() };
        let brace = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        let job = match Job::new(song, &self.nav.export.settings, self.nav.sample_rate, brace, &self.nav.export.target()) {
            Ok(job) => job,
            Err(message) => return self.flash(message),
        };
        // An export is not heard: whatever was playing stops, the way it
        // does for every other job that takes the song over.
        self.stop_playback();
        self.engine.transport.stop();

        let progress = Arc::new(Progress::default());
        let first_bar = job.span.start / TICKS_PER_BAR + 1;
        let running = Running {
            progress: Arc::clone(&progress),
            rate: job.rate,
            first_bar,
            bars: (bars_covering(job.span.end) - (first_bar - 1)).max(1),
            song_frames: phosphor_app::render::span_frames(job.span, job.rate, job.song.tempo_bpm),
            started: std::time::Instant::now(),
        };
        crate::debug_log::user(&format!("export \u{2192} {}", job.targets[0].display()));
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

    /// Esc while rendering: stop at the next block. The thread notices
    /// within one block and takes its `.part` files with it.
    fn cancel_export(&mut self) {
        if let Some(job) = &self.export_job {
            job.progress.cancel.store(true, Ordering::Relaxed);
        }
        self.finish_export(true);
    }

    /// Once a frame: has the render finished?
    pub(crate) fn poll_export(&mut self) {
        if self.export_job.as_ref().is_some_and(|job| job.thread.is_finished()) {
            self.finish_export(false);
        }
    }

    /// Collect the render — waiting for it when `wait`, which a cancel does
    /// for at most one block — and show what came of it.
    pub(crate) fn finish_export(&mut self, wait: bool) {
        let Some(job) = self.export_job.take() else { return };
        if !wait && !job.thread.is_finished() {
            self.export_job = Some(job);
            return;
        }
        let outcome = job.thread.join().unwrap_or_else(|_| Err(Failed::Write("the render stopped".into())));
        match outcome {
            Ok(report) => {
                let name = report
                    .paths
                    .first()
                    .and_then(|p| p.file_name())
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                crate::debug_log::user(&format!("export done: {}", report.lines().join(" | ")));
                self.flash(format!("exported \u{00b7} {name}"));
                self.nav.export.phase = Phase::Done(report);
            }
            Err(failed) => {
                self.nav.export.phase = Phase::Settings;
                self.flash(failed.sentence());
            }
        }
    }
}
