//! App methods: a wavetable synth's own tables, brought in and kept.
//!
//! ```text
//! i      on an oscillator page: import a table file onto it — a WAV, a
//!        .wt or an MP3, from the picker (/ types a path); a file that does
//!        not say its frame size asks, offering 2048. It imports on its own
//!        thread, a progress line up, Esc stopping it.
//! w      on an oscillator page, or in the table editor: write its table to
//!        the library under a name (the table's own offered), as a WAV the
//!        common wavetable synths read
//! ```
//!
//! What a file holds and how a table is made of it is
//! `phosphor_app::wavetable` (`files`, `user`, `import_job`); this opens
//! the picker and the questions, watches the import, and says what
//! happened.

use super::*;

use phosphor_app::state::{InputModalKind, PickerPurpose};
use phosphor_app::wavetable::files::library;
use phosphor_app::wavetable::import_job::{ImportJob, Source};
use phosphor_app::wavetable::user::{self, Imported, UserTable};

/// An import's place: the track and oscillator it is for, the import
/// running on its own thread, and a file waiting for its frame size.
#[derive(Debug, Default)]
pub(crate) struct TableImport {
    track: usize,
    osc: usize,
    job: Option<ImportJob>,
    waiting: Option<(String, Vec<f32>)>,
}

impl App {
    /// `i` on an oscillator page: the picker, for a table file.
    pub(crate) fn open_table_import(&mut self) {
        let Some(o) = self.nav.osc_page_here() else {
            self.flash("i on an oscillator page brings a table in");
            return;
        };
        if self.table_importing() {
            self.flash("a table is importing \u{00b7} esc stops it");
            return;
        }
        self.table_import = TableImport { track: self.nav.track_cursor, osc: o, job: None, waiting: None };
        let dir = self.browse_samples.clone().unwrap_or_else(phosphor_app::paths::sample_browse_dir);
        self.nav.file_picker.show(PickerPurpose::ImportTable(o), dir, None);
    }

    /// A table file chosen: its import begun on its own thread, for the
    /// track the picker was opened on (it is modal: the cursor is still
    /// there).
    pub(crate) fn import_table_file(&mut self, path: &std::path::Path) {
        self.table_import.track = self.nav.track_cursor;
        self.start_table_import(Source::File { path: path.to_path_buf(), frame: None });
    }

    /// The frame size typed for the file waiting for one: its import begun.
    pub(crate) fn frame_size_typed(&mut self, text: &str) {
        let Some((name, points)) = self.table_import.waiting.take() else { return };
        let Some(frame) = text.trim().parse::<usize>().ok().filter(|&n| n >= 2) else {
            self.flash("a frame size is a number of points, 2 or more \u{00b7} 2048 is usual");
            return;
        };
        self.start_table_import(Source::Points { name, points, frame });
    }

    fn start_table_import(&mut self, source: Source) {
        let place = self.nav.table_place(self.table_import.osc);
        match ImportJob::start(source, place) {
            Ok(job) => {
                self.flash(job.line());
                self.table_import.job = Some(job);
            }
            Err(e) => self.flash(e),
        }
    }

    /// Whether a table is importing now.
    pub(crate) fn table_importing(&self) -> bool {
        self.table_import.job.is_some()
    }

    /// Esc while a table imports: it stops at its next frame.
    pub(crate) fn cancel_table_import(&mut self) {
        if let Some(job) = &self.table_import.job {
            job.cancel();
            self.flash(job.line());
        }
    }

    /// Quitting, or the song closing: stop an import and wait for it.
    pub(crate) fn abandon_table_import(&mut self) {
        if let Some(job) = self.table_import.job.take() {
            job.cancel();
            let _ = job.outcome();
        }
    }

    /// Once a frame: the progress line, or the finished import put on its
    /// oscillator — or the question its file leaves.
    pub(crate) fn poll_table_import(&mut self) {
        let Some(job) = &self.table_import.job else { return };
        if !job.finished() {
            let line = job.line();
            self.flash(line);
            return;
        }
        let Some(job) = self.table_import.job.take() else { return };
        let name = job.name.clone();
        match job.outcome() {
            Ok(Imported::Table(table)) => self.put_table(table),
            Ok(Imported::AskFrameSize { name, points }) => {
                self.table_import.waiting = Some((name, points));
                self.nav.input_modal.open_named(InputModalKind::FrameSize, "2048");
            }
            Err(e) if e == user::CANCELLED => self.flash(format!("{name} not imported \u{00b7} the oscillator kept its table")),
            Err(e) => self.flash(format!("could not import {name}: {e}")),
        }
    }

    /// An imported table onto the oscillator its import was for, kept in
    /// the library on the way, and said.
    fn put_table(&mut self, table: UserTable) {
        let (track, o) = (self.table_import.track, self.table_import.osc);
        let frames = table.table().map_or(0, |t| t.frames());
        let kept = library::dir().map(|dir| library::keep_in(&dir, &table));
        let name = table.name.clone();
        if !self.nav.put_user_table_on(track, o, table, "import table") {
            self.flash(format!("{name} imported, but its track is no longer a wavetable synth"));
            return;
        }
        self.reconcile_wavetables();
        let osc = ["a", "b"][o.min(1)];
        match kept {
            Some(Err(e)) => self.flash(format!("{name} on oscillator {osc} \u{00b7} {frames} frames \u{00b7} not kept in the library: {e}")),
            _ => self.flash(format!("{name} on oscillator {osc} \u{00b7} {frames} frames \u{00b7} u takes it back")),
        }
    }

    /// `w` on an oscillator page or in the table editor: the name to write
    /// its table to the library under, the table's own offered.
    pub(crate) fn ask_table_name(&mut self) {
        let Some(table) = self.nav.osc_page_here().and_then(|o| self.nav.table_to_keep(o)) else {
            self.flash("w on an oscillator page writes its table to your library");
            return;
        };
        self.nav.input_modal.open_named(InputModalKind::TableName, &table.name);
    }

    /// The name typed: the oscillator's table written to the library under
    /// it — or, if a different table has it, the next free name, never
    /// written over.
    pub(crate) fn table_name_typed(&mut self, text: &str) {
        let Some(table) = self.nav.osc_page_here().and_then(|o| self.nav.table_to_keep(o)) else { return };
        let (Some(dir), Some(bytes)) = (library::dir(), table.bytes()) else { return };
        let name = if text.trim().is_empty() { table.name.as_str() } else { text.trim() };
        match library::keep_named(&dir, name, bytes) {
            Ok(path) => {
                let file = path.file_stem().map_or_else(|| name.to_string(), |s| s.to_string_lossy().into_owned());
                let renamed = if file == library::file_name(name) { String::new() } else { format!(" (as {file}: {name} is another table)") };
                self.flash(format!("{name} written to your wavetables{renamed}"));
            }
            Err(e) => self.flash(format!("could not write {name}: {e}")),
        }
    }
}
