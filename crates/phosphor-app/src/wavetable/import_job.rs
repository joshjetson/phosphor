//! A table file imported on a thread of its own: reading and decoding the
//! file, then working out its frames one at a time, which for a long table
//! takes long enough to want a progress line — and Esc to stop it — while
//! the screen stays alive. What it builds is [`super::user`]'s; this is the
//! thread, the watching and the stopping.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;

use super::user::{self, Building, Imported};

/// An import under way.
pub struct ImportJob {
    thread: JoinHandle<Result<Imported, String>>,
    building: Arc<Building>,
    /// What it is of, for the progress line.
    pub name: String,
}

impl std::fmt::Debug for ImportJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportJob").field("name", &self.name).finish()
    }
}

/// What an import is made from: a file, cut as it says or at a size given,
/// or points already read, waiting for the size the player typed.
pub enum Source {
    File { path: PathBuf, frame: Option<usize> },
    Points { name: String, points: Vec<f32>, frame: usize },
}

impl ImportJob {
    /// The import of `source` begun, for an oscillator whose table knob
    /// names factory place `place`.
    ///
    /// # Errors
    ///
    /// Words for a player when the thread cannot be started.
    pub fn start(source: Source, place: usize) -> Result<Self, String> {
        let name = match &source {
            Source::File { path, .. } => super::files::table_name(path),
            Source::Points { name, .. } => name.clone(),
        };
        let building = Arc::new(Building::default());
        let watched = Arc::clone(&building);
        let thread = std::thread::Builder::new()
            .name("phosphor-table-import".into())
            .spawn(move || match source {
                Source::File { path, frame } => user::import(&path, frame, place, &watched),
                Source::Points { name, points, frame } => {
                    user::from_points(&name, &points, frame, true, place, &watched).map(Imported::Table)
                }
            })
            .map_err(|e| format!("the import could not start: {e}"))?;
        Ok(Self { thread, building, name })
    }

    /// "importing pad · 12 of 64 frames · esc cancels".
    #[must_use]
    pub fn line(&self) -> String {
        let (done, total) = (self.building.done.load(Ordering::Relaxed), self.building.total.load(Ordering::Relaxed));
        if self.building.cancel.load(Ordering::Relaxed) {
            return format!("stopping the import of {}", self.name);
        }
        let progress = if total == 0 { "reading the file".to_string() } else { format!("{done} of {total} frames") };
        format!("importing {} \u{00b7} {progress} \u{00b7} esc cancels", self.name)
    }

    /// Esc: stop it at its next frame.
    pub fn cancel(&self) {
        self.building.cancel.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Its outcome, waiting for it if it is still going.
    ///
    /// # Errors
    ///
    /// Words for a player, or [`user::CANCELLED`].
    pub fn outcome(self) -> Result<Imported, String> {
        self.thread.join().unwrap_or_else(|_| Err("the import stopped".to_string()))
    }
}
