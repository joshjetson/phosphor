//! Where recordings wait before a song is first saved: a folder of this
//! run's own under the system's temporary folder, named for the process.
//! The first save moves them into the song's sidecar; a clean exit removes
//! the folder; and a run that did not exit cleanly has its folder swept by
//! the next one, once nothing is running under its number — except a
//! folder holding a recording a saved version of an untitled song still
//! names, which waits until none does. The caller says which those are
//! (`crate::versions::audio::named_by_untitled`).

use std::path::{Path, PathBuf};

const PREFIX: &str = "phosphor-recordings-";

/// This run's folder.
#[must_use]
pub fn folder() -> PathBuf {
    std::env::temp_dir().join(format!("{PREFIX}{}", std::process::id()))
}

/// Remove this run's folder and whatever is left in it — at a clean exit,
/// where a recording never saved into a song is one the player let go.
/// Unless one of `named` — the recordings saved versions name, asked for
/// only when there is a folder to remove — is in it: then it waits.
pub fn remove(named: impl FnOnce() -> Vec<PathBuf>) {
    let folder = folder();
    if folder.exists() && !held_by_versions(&folder, &named()) {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// Remove the folders of runs that ended without removing their own —
/// those holding none of `named`, asked for only when there is one to
/// remove. Answers how many went.
pub fn sweep_stale(named: impl FnOnce() -> Vec<PathBuf>) -> usize {
    sweep_in_keeping(&std::env::temp_dir(), named)
}

/// Whether `path` is a recording waiting in a run's folder — this run's
/// or one that ended without saving it.
#[must_use]
pub fn holds(path: &Path) -> bool {
    let run = path.parent();
    run.and_then(Path::parent) == Some(std::env::temp_dir().as_path())
        && run.and_then(Path::file_name).and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(PREFIX))
}

fn held_by_versions(folder: &Path, named: &[PathBuf]) -> bool {
    named.iter().any(|path| path.starts_with(folder))
}

#[cfg(test)]
fn sweep_in(temp: &Path) -> usize {
    sweep_in_keeping(temp, Vec::new)
}

fn sweep_in_keeping(temp: &Path, named: impl FnOnce() -> Vec<PathBuf>) -> usize {
    let Ok(entries) = std::fs::read_dir(temp) else { return 0 };
    let own = std::process::id();
    let stale: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let pid = name.to_str().and_then(|n| n.strip_prefix(PREFIX)).and_then(|n| n.parse::<u32>().ok());
            pid.is_some_and(|pid| pid != own && !crate::process::running(pid))
        })
        .map(|entry| entry.path())
        .collect();
    if stale.is_empty() {
        return 0;
    }
    let named = named();
    stale
        .iter()
        .filter(|folder| !held_by_versions(folder, &named))
        .filter(|folder| std::fs::remove_dir_all(folder).is_ok())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_runs_folder_is_swept_and_a_live_ones_is_not() {
        let temp = std::env::temp_dir().join(format!("phosphor-scratch-sweep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        let mine = temp.join(format!("{PREFIX}{}", std::process::id()));
        // No process runs as the largest number a pid can be.
        let dead = temp.join(format!("{PREFIX}{}", i32::MAX));
        let other = temp.join("phosphor-recordings-notapid");
        for dir in [&mine, &dead, &other] {
            std::fs::create_dir_all(dir.join("inner")).unwrap();
        }
        if cfg!(unix) {
            assert_eq!(sweep_in(&temp), 1);
            assert!(!dead.exists(), "a dead run's folder stayed");
        }
        assert!(mine.exists() && other.exists(), "a folder that is not a dead run's went");
        let _ = std::fs::remove_dir_all(&temp);
    }
}
