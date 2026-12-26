//! App methods: a wavetable synth's own tables, brought in and kept.
//!
//! ```text
//! i      on an oscillator page: import a table file onto it — a WAV, a
//!        .wt or an MP3, from the picker (/ types a path); a file that does
//!        not say its frame size asks, offering 2048
//! x      on an oscillator page: keep its table in the library, as a WAV
//!        the common wavetable synths read
//! ```
//!
//! What a file holds and how a table is made of it is
//! `phosphor_app::wavetable` (`files`, `user`); this opens the picker and the
//! question, and says what happened.

use super::*;

use phosphor_app::state::{InputModalKind, PickerPurpose};
use phosphor_app::wavetable::files::library;
use phosphor_app::wavetable::user::{self, Imported, UserTable};

/// An import under way: the oscillator it is for, and a file waiting for
/// its frame size.
#[derive(Debug, Default)]
pub(crate) struct TableImport {
    osc: usize,
    waiting: Option<(String, Vec<f32>)>,
}

impl App {
    /// `i` on an oscillator page: the picker, for a table file.
    pub(crate) fn open_table_import(&mut self) {
        let Some(o) = self.nav.osc_page_here() else {
            self.flash("i on an oscillator page brings a table in");
            return;
        };
        self.table_import = TableImport { osc: o, waiting: None };
        let dir = self.browse_samples.clone().unwrap_or_else(phosphor_app::paths::sample_browse_dir);
        self.nav.file_picker.show(PickerPurpose::ImportTable(o), dir, None);
    }

    /// A table file chosen: onto the oscillator, or, where the file does not
    /// say its frame size, the question.
    pub(crate) fn import_table_file(&mut self, path: &std::path::Path) {
        let o = self.table_import.osc;
        match user::import(path, None, self.nav.table_place(o)) {
            Ok(Imported::Table(table)) => self.put_table(o, table),
            Ok(Imported::AskFrameSize { name, points }) => {
                self.table_import.waiting = Some((name, points));
                self.nav.input_modal.open_named(InputModalKind::FrameSize, "2048");
            }
            Err(e) => self.flash(format!("could not import: {e}")),
        }
    }

    /// The frame size typed for the file waiting for one.
    pub(crate) fn frame_size_typed(&mut self, text: &str) {
        let Some((name, points)) = self.table_import.waiting.take() else { return };
        let Some(frame) = text.trim().parse::<usize>().ok().filter(|&n| n >= 2) else {
            self.flash("a frame size is a number of points, 2 or more \u{00b7} 2048 is usual");
            return;
        };
        let o = self.table_import.osc;
        match user::from_points(&name, &points, frame, true, self.nav.table_place(o)) {
            Ok(table) => self.put_table(o, table),
            Err(e) => self.flash(format!("could not import: {e}")),
        }
    }

    /// `table` onto oscillator `o`, kept in the library on the way, and
    /// said.
    fn put_table(&mut self, o: usize, table: UserTable) {
        let frames = table.table().map_or(0, |t| t.frames());
        let kept = library::dir().map(|dir| library::keep_in(&dir, &table));
        let name = table.name.clone();
        self.nav.put_user_table(o, table);
        self.reconcile_wavetables();
        let osc = ["a", "b"][o.min(1)];
        match kept {
            Some(Err(e)) => self.flash(format!("{name} on oscillator {osc} \u{00b7} {frames} frames \u{00b7} not kept in the library: {e}")),
            _ => self.flash(format!("{name} on oscillator {osc} \u{00b7} {frames} frames \u{00b7} u takes it back")),
        }
    }

    /// `x` on an oscillator page: its table kept in the library.
    pub(crate) fn keep_table_here(&mut self) {
        let Some(table) = self.nav.osc_page_here().and_then(|o| self.nav.table_to_keep(o)) else {
            self.flash("x on an oscillator page keeps its table in the library");
            return;
        };
        let Some(dir) = library::dir() else { return };
        match library::keep_in(&dir, &table) {
            Ok(path) => self.flash(format!("{} kept \u{00b7} {}", table.name, path.display())),
            Err(e) => self.flash(format!("could not keep {}: {e}", table.name)),
        }
    }
}
