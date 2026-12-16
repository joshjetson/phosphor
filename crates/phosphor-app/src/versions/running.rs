//! Noticing, at launch, that the last run did not end: each running copy
//! of Phosphor leaves `running-<pid>.json` in the autosave folder, naming
//! the song it has open, and takes it away when it exits cleanly. A note
//! whose process is gone is a run that crashed, was killed, or lost its
//! power — and if it had kept a version newer than its song, that version
//! is offered back.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Version;

/// What a running copy has open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// The song's file, when it has one.
    #[serde(default)]
    pub song: Option<PathBuf>,
    /// The untitled song's versions folder, when it has none.
    #[serde(default)]
    pub untitled: Option<PathBuf>,
}

const PREFIX: &str = "running-";

fn own(root: &Path) -> PathBuf {
    root.join(format!("{PREFIX}{}.json", std::process::id()))
}

/// Say what this run has open. Small and rare — on a load and a first
/// save — and a failure is only a recovery not offered.
pub fn write(root: &Path, note: &Note) {
    let Ok(json) = serde_json::to_vec(note) else { return };
    let _ = crate::session::write_bytes(&own(root), &json);
}

/// A clean exit: nothing to recover.
pub fn remove(root: &Path) {
    let _ = std::fs::remove_file(own(root));
}

/// The notes left by runs that are no longer running, each taken away as
/// it is read: a crash is offered back once.
///
/// Read before this run leaves its own, so a note under this run's own
/// number is a previous run's: after a restart the system hands numbers
/// out again from the start, and a Raspberry Pi often gives the next run
/// the very number the crashed one had.
#[must_use]
pub fn leftovers(root: &Path) -> Vec<Note> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    let me = std::process::id();
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let pid: u32 = name.to_str()?.strip_prefix(PREFIX)?.strip_suffix(".json")?.parse().ok()?;
            if pid != me && crate::process::running(pid) {
                return None;
            }
            let note = std::fs::read(entry.path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
            let _ = std::fs::remove_file(entry.path());
            note
        })
        .collect()
}

/// The version worth offering after the run that left `note` ended
/// without exiting: the newest one kept after its song was last saved, or
/// an untitled song's newest. `None` when the song on disk is as new as
/// anything kept.
#[must_use]
pub fn worth_offering(note: &Note) -> Option<Version> {
    if let Some(song) = &note.song {
        let saved = std::fs::metadata(song).and_then(|m| m.modified()).map(crate::wall_clock::of).ok();
        return super::list(&super::folder_of(song)).into_iter().next().filter(|v| saved.is_none_or(|at| v.at > at));
    }
    super::list(note.untitled.as_deref()?).into_iter().next()
}
