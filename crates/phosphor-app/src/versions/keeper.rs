//! When versions are kept and where, for one running copy: the clock, the
//! edit it last kept, the untitled song's folder, the write in flight, and
//! the two things said only once a run.
//!
//! The clock is two numbers — when it last started and which edit was last
//! kept — so asking whether a version is due is constant time, once a
//! frame. The edit is the undo history's own id for the song's state
//! (`UndoStack::edit_id`), the same signal the unsaved-changes questions
//! use: every change a player makes is an undo step, so a song whose id has
//! not moved has nothing new to keep.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::writer::{Done, Job, Writer};

/// How often a changed song is kept.
pub const INTERVAL: Duration = Duration::from_secs(5 * 60);

/// Said once a run, when a version would not write.
pub const FAILED: &str = "couldn't keep a version \u{00b7} check disk space";

/// Said once a run, when an untitled song has nowhere to keep versions.
pub const NO_HOME: &str = "can't keep versions \u{00b7} no home folder";

pub struct Keeper {
    /// Whether this run keeps versions at all — only the real launch does,
    /// so no test writes beside a song unless it asks to.
    on: bool,
    /// The autosave folder in Phosphor's own: untitled songs' versions and
    /// the running notes. `None` when there is no home folder.
    root: Option<PathBuf>,
    /// How long a changed song waits to be kept. A field so a test can
    /// make the clock run without sleeping.
    pub interval: Duration,
    /// When the clock last started: a version, a save, an open.
    since: Instant,
    /// The edit the newest version, save or open holds.
    kept: u64,
    /// This untitled song's folder, once it has needed one.
    untitled: Option<PathBuf>,
    writer: Writer,
    said_failed: bool,
    said_no_home: bool,
}

impl Default for Keeper {
    fn default() -> Self {
        Self {
            on: false,
            root: None,
            interval: INTERVAL,
            since: Instant::now(),
            kept: 0,
            untitled: None,
            writer: Writer::default(),
            said_failed: false,
            said_no_home: false,
        }
    }
}

impl Keeper {
    /// Start keeping versions, untitled ones in `root`.
    pub fn turn_on(&mut self, root: Option<PathBuf>) {
        self.on = true;
        self.root = root;
    }

    #[must_use]
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The autosave folder, when there is one.
    #[must_use]
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref().filter(|_| self.on)
    }

    /// The untitled song's folder, when it has one.
    #[must_use]
    pub fn untitled(&self) -> Option<&Path> {
        self.untitled.as_deref()
    }

    /// Where versions of the song at `song` go — beside it, or, for a song
    /// with no file, in its own folder in the autosave folder. `Err` is a
    /// message to say, once a run.
    pub fn folder(&mut self, song: Option<&Path>) -> Result<PathBuf, Option<&'static str>> {
        if let Some(song) = song {
            return Ok(super::folder_of(song));
        }
        let Some(root) = self.root.as_deref() else {
            return Err((!std::mem::replace(&mut self.said_no_home, true)).then_some(NO_HOME));
        };
        Ok(self.untitled.get_or_insert_with(|| super::untitled_folder(root, crate::wall_clock::now())).clone())
    }

    /// When the clock will next say to keep one, for a song at `edit`:
    /// `None` when off or nothing has changed since the last.
    #[must_use]
    pub fn next_due(&self, edit: u64) -> Option<Instant> {
        (self.on && edit != self.kept).then(|| self.since + self.interval)
    }

    /// Whether the clock says to keep a version now: the interval has run
    /// since the last one and the song has changed since. Never while
    /// recording, and never while a write is still going.
    #[must_use]
    pub fn due(&self, now: Instant, edit: u64, recording: bool) -> bool {
        self.on && edit != self.kept && !recording && now.duration_since(self.since) >= self.interval && !self.writer.busy()
    }

    /// The song as it is at `edit` is kept — by a version, a save or an
    /// open — and the clock starts again.
    pub fn kept(&mut self, edit: u64, now: Instant) {
        self.kept = edit;
        self.since = now;
    }

    /// Another song is open: it starts with nothing to keep, and an
    /// untitled one gets a folder of its own when it first needs one.
    /// `untitled` is the folder it should keep using — a recovered
    /// untitled song's own.
    pub fn new_song(&mut self, edit: u64, untitled: Option<PathBuf>) {
        self.untitled = untitled;
        self.kept(edit, Instant::now());
    }

    /// Where the song with no file keeps its versions from now on: `None`
    /// once its first save has moved them in beside it, or the folder they
    /// were moved to when that save then failed — so they are not lost
    /// track of, and the next save takes them from there.
    pub fn move_untitled(&mut self, folder: Option<PathBuf>) {
        self.untitled = folder;
    }

    /// The song on the screen is not one any version holds — a version
    /// brought back, which its file does not hold either: the next turn of
    /// the clock keeps it.
    pub fn unkept(&mut self) {
        self.kept = u64::MAX;
    }

    /// Start writing `job`; whatever was in flight finishes first, and its
    /// answer comes back.
    pub fn start(&mut self, job: Job) -> Option<Done> {
        self.writer.start(job)
    }

    /// Whether a write is still going.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.writer.busy()
    }

    /// Once a frame: the finished write's answer, once.
    pub fn poll(&mut self) -> Option<Done> {
        self.writer.poll()
    }

    /// Wait for the write in flight, and answer how it went.
    pub fn wait(&mut self) -> Option<Done> {
        self.writer.wait()
    }

    /// A write's answer heard: a failure leaves the song to be kept again
    /// at the next turn of the clock, and is said to the player once a
    /// run — a disk that is full stays full, and one line is enough.
    pub fn heard(&mut self, done: &Done) -> Option<&'static str> {
        matches!(done, Done::Failed(_)).then_some(())?;
        self.unkept();
        (!std::mem::replace(&mut self.said_failed, true)).then_some(FAILED)
    }
}
