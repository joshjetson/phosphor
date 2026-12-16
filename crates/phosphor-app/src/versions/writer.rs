//! Writing one version, off the screen's thread.
//!
//! The screen's thread does only what it must: it takes the snapshot a save
//! takes (`session::snapshot`), or the bytes of the file a save is about to
//! write over. Turning that into JSON, comparing it with the newest
//! version, writing it whole through a `.part`, putting it on the disk and
//! pruning the old ones all happen here, on a thread of its own — one
//! version at a time. The audio thread is never involved.

use std::path::PathBuf;
use std::thread::JoinHandle;

use super::{Reason, Version};
use crate::session::SessionFile;
use crate::wall_clock::Local;

/// What to keep.
pub enum Body {
    /// The song as it is, to be written out.
    Song(Box<SessionFile>),
    /// A file's bytes exactly: the song file a save is replacing.
    Bytes(Vec<u8>),
}

/// One version to write.
pub struct Job {
    /// The versions folder it goes in.
    pub folder: PathBuf,
    /// When it was kept: the time its name carries, and the one the prune
    /// counts days from.
    pub at: Local,
    pub reason: Reason,
    pub body: Body,
    /// A version the prune after this write must leave, whatever its age:
    /// the one a restore is about to bring back.
    pub spare: Option<PathBuf>,
}

/// How a write went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// Written, at this path.
    Kept(PathBuf),
    /// The newest version already held exactly this, and stands for it.
    Same(PathBuf),
    /// The disk refused: why, for the log.
    Failed(String),
}

impl Done {
    /// The version that now holds the song, written or already there.
    #[must_use]
    pub fn path(&self) -> Option<&PathBuf> {
        match self {
            Self::Kept(path) | Self::Same(path) => Some(path),
            Self::Failed(_) => None,
        }
    }
}

/// The write in flight, if any.
#[derive(Default)]
pub struct Writer {
    running: Option<JoinHandle<Done>>,
    /// An answer not yet heard that no thread holds: a write that could
    /// not start.
    unheard: Option<Done>,
}

impl Writer {
    /// Whether a write is still going.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.running.as_ref().is_some_and(|handle| !handle.is_finished())
    }

    /// Start writing `job`. The caller has checked [`Writer::busy`]; a job
    /// handed over while one runs waits for that one first.
    pub fn start(&mut self, job: Job) -> Option<Done> {
        let before = self.wait();
        match std::thread::Builder::new().name("versions".into()).spawn(move || keep(job)) {
            Ok(handle) => self.running = Some(handle),
            Err(e) => self.unheard = Some(Done::Failed(e.to_string())),
        }
        before
    }

    /// The finished write's answer, once — `None` while it runs or when
    /// there is none.
    pub fn poll(&mut self) -> Option<Done> {
        if self.busy() {
            return None;
        }
        self.wait()
    }

    /// Wait for the write in flight, and answer how it went.
    pub fn wait(&mut self) -> Option<Done> {
        if let Some(done) = self.unheard.take() {
            return Some(done);
        }
        let handle = self.running.take()?;
        Some(handle.join().unwrap_or_else(|_| Done::Failed("the writer stopped".into())))
    }
}

/// Write one version: skipped when the newest already holds the same
/// bytes, named for its time (a second on when that name is taken), and
/// the folder pruned after — never of the one just written, nor of the
/// one the job spares.
#[must_use]
pub fn keep(job: Job) -> Done {
    let bytes = match job.body {
        Body::Bytes(bytes) => bytes,
        Body::Song(file) => match crate::session::to_json(&file) {
            Ok(json) => json.into_bytes(),
            Err(e) => return Done::Failed(e.to_string()),
        },
    };
    let versions = super::list(&job.folder);
    if let Some(newest) = versions.first().filter(|v| std::fs::read(&v.path).is_ok_and(|held| held == bytes)) {
        return Done::Same(newest.path.clone());
    }
    let mut at = job.at;
    let mut path = job.folder.join(super::file_name(at, &job.reason));
    while path.exists() {
        at += 1;
        path = job.folder.join(super::file_name(at, &job.reason));
    }
    if let Err(e) = crate::session::write_bytes(&path, &bytes) {
        return Done::Failed(format!("{}: {e}", path.display()));
    }
    let mut kept = versions;
    kept.push(Version { path: path.clone(), at, reason: job.reason.words(), bytes: bytes.len() as u64 });
    super::newest_first(&mut kept);
    for old in super::prune(&kept, job.at) {
        if old != path && Some(&old) != job.spare.as_ref() {
            let _ = std::fs::remove_file(old);
        }
    }
    Done::Kept(path)
}
