//! A table of the player's own on an oscillator.
//!
//! An oscillator's table knob steps the factory tables. Importing a file
//! puts a user table on the oscillator in their place, remembering which
//! factory place the knob named: the user table plays while the knob stays
//! there and
//! shows as `USER:<name>`; a turn of the knob is back on the factory list,
//! and an undo of the turn brings the user table back with the knob.
//!
//! A user table *is* its file's bytes — the 2048-point float WAV with its
//! `clm ` chunk that [`super::files::table_bytes`] writes — and the table
//! those bytes build. The same bytes always build the same table, so the
//! library, a song's folder and memory all hold the one thing, and the
//! table's id names it across all of them. One that could not be found
//! when its song was opened keeps its place, its name and its id, and the
//! oscillator plays Basic Shapes, the first factory table, until it is
//! found.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use phosphor_dsp::wavetable::table::build::{assemble, Builder};

use phosphor_dsp::wavetable::panel::OSCS;
use phosphor_dsp::wavetable::{factory_table, factory_tables};
use phosphor_dsp::wavetable::table::factory;
use phosphor_plugin::wavetable::{Wavetable, FRAME};

use super::files::{self, Contents};

/// One user table, found or missing; see the module notes.
#[derive(Debug)]
pub struct UserTable {
    pub name: String,
    /// The id of the table its bytes build.
    pub id: u64,
    /// The factory table the oscillator's table knob named when the table
    /// was put on it — a place in the list, not the knob's value, so a list
    /// that grows (and with it every place's value) keeps it on.
    pub place: usize,
    /// The file and what it holds; `None` while it is missing.
    pub found: Option<Found>,
}

/// A found user table: its file, the points the file holds — the frames as
/// drawn or imported, before the build brings the table to one level and
/// takes out its DC — and the table they build. The editor works on the
/// points, so a run of edits never compounds the build's levelling.
#[derive(Debug)]
pub struct Found {
    pub bytes: Arc<[u8]>,
    pub points: Arc<[f32]>,
    pub table: Arc<Wavetable>,
}

/// Each oscillator's user table, where it has one.
pub type UserTables = [Option<Arc<UserTable>>; OSCS];

impl UserTable {
    /// The table a file's bytes build — a file this program wrote, or one
    /// in the same layout.
    ///
    /// # Errors
    ///
    /// Words for a player when the bytes are not such a file.
    pub fn from_bytes(name: &str, bytes: Arc<[u8]>, place: usize) -> Result<Self, String> {
        let wav = files::riff::read(&bytes)?;
        let smooth = wav.clm.as_deref().and_then(files::riff::clm_frames).and_then(|(_, s)| s).unwrap_or(true);
        let table = files::build_table(name, &wav.samples, FRAME, smooth).ok_or("the table file holds no whole frame")?;
        let points = Arc::from(&wav.samples[..table.frames() * FRAME]);
        Ok(Self { name: name.to_string(), id: table.id(), place, found: Some(Found { bytes, points, table: Arc::new(table) }) })
    }

    /// A table a song names that could not be found.
    #[must_use]
    pub fn missing(name: &str, id: u64, place: usize) -> Self {
        Self { name: name.to_string(), id, place, found: None }
    }

    /// The table, while it is found.
    #[must_use]
    pub fn table(&self) -> Option<&Arc<Wavetable>> {
        self.found.as_ref().map(|f| &f.table)
    }

    /// Its file's bytes, while it is found.
    #[must_use]
    pub fn bytes(&self) -> Option<&Arc<[u8]>> {
        self.found.as_ref().map(|f| &f.bytes)
    }

    /// The points its file holds, while it is found.
    #[must_use]
    pub fn points(&self) -> Option<&Arc<[f32]>> {
        self.found.as_ref().map(|f| &f.points)
    }
}

/// What reading a file to import came to.
#[derive(Debug)]
pub enum Imported {
    /// A table, ready to put on an oscillator.
    Table(UserTable),
    /// A file whose frame size it does not say: its points, for the
    /// question.
    AskFrameSize { name: String, points: Vec<f32> },
}

/// How far a table's building has come, for whoever watches it from
/// another thread, and the switch that stops it: an import on its own
/// thread shows the one and Esc throws the other.
#[derive(Debug, Default)]
pub struct Building {
    /// Frames worked out so far, of all there are to do.
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

/// What a cancelled build says.
pub const CANCELLED: &str = "cancelled";

/// The file at `path` as a user table for an oscillator whose table knob
/// names factory place `place` — or, with `frame`, its points cut into
/// frames of that size whatever the file says — its building told to
/// `building`.
///
/// # Errors
///
/// Words for a player when the file cannot be read or holds no frame, or
/// [`CANCELLED`].
pub fn import(path: &Path, frame: Option<usize>, place: usize, building: &Building) -> Result<Imported, String> {
    let name = files::table_name(path);
    let (points, frame, smooth) = match (files::read(path)?, frame) {
        (Contents::Frames { points, .. } | Contents::AskFrameSize { points }, Some(frame)) => (points, frame, true),
        (Contents::Frames { points, frame, smooth }, None) => (points, frame, smooth),
        (Contents::AskFrameSize { points }, None) => return Ok(Imported::AskFrameSize { name, points }),
    };
    from_points(&name, &points, frame, smooth, place, building).map(Imported::Table)
}

/// `points` in frames of `frame` as a user table: the table the file its
/// frames are written as always builds. Frames of 2048 points are built as
/// they are; frames of another size are made 2048-point frames by a first
/// build, whose cycles are the frames built. A frame at a time, each one
/// counted on `building` and the build stopped when it is cancelled.
///
/// # Errors
///
/// Words for a player when not one whole frame is there, or [`CANCELLED`].
pub fn from_points(name: &str, points: &[f32], frame: usize, smooth: bool, place: usize, building: &Building) -> Result<UserTable, String> {
    let frames = (points.len() / frame.max(2)).min(phosphor_plugin::wavetable::MAX_FRAMES);
    if frame < 2 || frames == 0 {
        return Err(format!("{name} is shorter than one frame of {frame} points"));
    }
    let points = &points[..frames * frame];
    let passes = if frame == FRAME { 1 } else { 2 };
    building.total.store(frames * passes, Ordering::Relaxed);
    let points: Vec<f32> = if frame == FRAME { points.to_vec() } else { build(name, points, frame, smooth, building)?.cycles().to_vec() };
    let table = build(name, &points, FRAME, smooth, building)?;
    Ok(built(name, points, smooth, table, place))
}

/// Cycles of `frame` points built into a table a frame at a time, as a
/// whole build of them makes it, each frame counted on `building`.
fn build(name: &str, points: &[f32], frame: usize, smooth: bool, building: &Building) -> Result<Wavetable, String> {
    let mut builder = Builder::new();
    let mut frames = Vec::with_capacity(points.len() / frame);
    for cycle in points.chunks_exact(frame) {
        if building.cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        let cycle: Vec<f64> = cycle.iter().map(|&p| f64::from(p)).collect();
        frames.push(builder.frame_of_cycle(&cycle));
        building.done.fetch_add(1, Ordering::Relaxed);
    }
    Ok(assemble(name, &frames, smooth))
}

/// A table the editor has assembled from `points`, as a user table with the
/// file those points are written as: the table their file would build, so
/// there is no second build to make from the bytes.
#[must_use]
pub(super) fn built(name: &str, points: Vec<f32>, smooth: bool, table: Wavetable, place: usize) -> UserTable {
    let bytes = Arc::from(files::riff::write(&points, FRAME, smooth));
    UserTable { name: name.to_string(), id: table.id(), place, found: Some(Found { bytes, points: Arc::from(points), table: Arc::new(table) }) }
}

/// Whether two sets of user tables are the same: oscillator by oscillator,
/// the same handle or none.
#[must_use]
pub fn same_tables(a: &UserTables, b: &UserTables) -> bool {
    a.iter().zip(b).all(|(x, y)| super::same_handle(x.as_ref(), y.as_ref()))
}

/// Oscillator `o`'s user table on `params`, while its table knob names the
/// factory place it did when the table was put on.
#[must_use]
pub fn active<'a>(params: &[f32], user: &'a UserTables, o: usize) -> Option<&'a Arc<UserTable>> {
    let place = factory_table(params, o);
    user.get(o)?.as_ref().filter(|u| u.place == place)
}

/// Every oscillator's table as it plays: its user table where one is
/// active (Basic Shapes while that is missing), its factory table
/// otherwise.
#[must_use]
pub fn tables_of(params: &[f32], user: &UserTables) -> [Arc<Wavetable>; OSCS] {
    let mut tables = factory_tables(params);
    for (o, table) in tables.iter_mut().enumerate() {
        if let Some(u) = active(params, user, o) {
            *table = u.table().cloned().unwrap_or_else(|| factory::table(0));
        }
    }
    tables
}

impl crate::state::NavState {
    /// The oscillator whose page the wavetable panel's cursor is on.
    #[must_use]
    pub fn osc_page_here(&self) -> Option<usize> {
        self.wavetable_panel()?;
        phosphor_dsp::wavetable::panel::osc_of(self.clip_view.synth_param_cursor).map(|(o, _)| o)
    }

    /// The factory place oscillator `o`'s table knob names now: what a
    /// table put on it remembers.
    #[must_use]
    pub fn table_place(&self, o: usize) -> usize {
        self.wavetable_panel().map_or(0, |p| factory_table(p, o))
    }

    /// `table` put on oscillator `o` of the cursor's wavetable track, as one
    /// undo step.
    pub fn put_user_table(&mut self, o: usize, table: UserTable) {
        self.put_user_table_as(o, table, "import table");
    }

    /// Oscillator `o`'s table as it plays, made a user table to keep: its
    /// own where it has one, the factory table it is on otherwise.
    #[must_use]
    pub fn table_to_keep(&self, o: usize) -> Option<Arc<UserTable>> {
        let params = self.wavetable_panel()?;
        let user = &self.tracks[self.track_cursor].user_tables;
        if let Some(found) = active(params, user, o).filter(|u| u.found.is_some()) {
            return Some(Arc::clone(found));
        }
        let table = tables_of(params, user)[o].clone();
        UserTable::from_bytes(table.name(), Arc::from(files::table_bytes(&table)), self.table_place(o)).ok().map(Arc::new)
    }

    /// What oscillator `o`'s table knob reads while a user table is on it:
    /// `USER:<name>`, and whether it is missing.
    #[must_use]
    pub fn user_table_reading(&self, o: usize) -> Option<(String, bool)> {
        let params = self.wavetable_panel()?;
        let user = active(params, &self.tracks[self.track_cursor].user_tables, o)?;
        Some((format!("USER:{}", user.name), user.found.is_none()))
    }
}

#[cfg(test)]
pub(crate) mod tests;
