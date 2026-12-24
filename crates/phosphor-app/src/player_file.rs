//! The player's own JSON files — preferences, practice progress, the
//! progression library — read and written so that none of them is ever
//! lost to one bad moment.
//!
//! Every save goes through [`crate::safe_file`], so a crash mid-write leaves
//! the old file, and then again to a `.bak` copy beside it: the last good
//! version, for the day the file itself is damaged anyway (a hand edit gone
//! wrong, a failing disk). A file that will not parse is never written over:
//! it is moved aside to `<name>.unreadable-<date>` where the player can still
//! get at it, the backup is brought back if there is one, and the bottom bar
//! says which happened, once.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Serialize;

/// One reader or writer of the player's files at a time, so two threads
/// cannot both find a damaged file and both move it.
static BUSY: Mutex<()> = Mutex::new(());

fn busy() -> MutexGuard<'static, ()> {
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the bottom bar has yet to say about a damaged file.
static NOTICES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Whether [`NOTICES`] has anything: the screen asks every frame, and a
/// load is all that asking should cost.
static PENDING: AtomicBool = AtomicBool::new(false);

/// `config.json` → `config.json.bak`: the last good copy.
#[must_use]
pub fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Read `path`. `None` when there is no such file, when it cannot be read,
/// or when it was damaged and there was no backup to bring back. `label`
/// names the file to the player: "settings", "practice".
#[must_use]
pub fn load<T: DeserializeOwned>(path: &Path, label: &str) -> Option<T> {
    let _held = busy();
    let bytes = std::fs::read(path).ok()?;
    if let Ok(value) = serde_json::from_slice(&bytes) {
        return Some(value);
    }
    if let Err(e) = set_aside(path) {
        // Left where it is; a save will refuse to write over it.
        tracing::warn!("{} would not read and could not be moved: {e}", path.display());
        return None;
    }
    let backup = std::fs::read(backup_path(path)).ok();
    let restored = backup.and_then(|bytes| serde_json::from_slice::<T>(&bytes).ok().map(|value| (value, bytes)));
    notify(message(label, restored.is_some()));
    let (value, bytes) = restored?;
    // Back under its own name, so the next read needs no rescue.
    let _ = crate::safe_file::write(path, &bytes);
    Some(value)
}

/// Write `value` to `path`, whole or not at all, and keep it as the backup
/// too. A file already there that is not JSON at all is moved aside first,
/// never written over.
///
/// # Errors
///
/// The file system's, or that a damaged file could not be moved aside.
pub fn save<T: Serialize + ?Sized>(path: &Path, label: &str, value: &T) -> io::Result<()> {
    let _held = busy();
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let damaged = std::fs::read(path).is_ok_and(|old| serde_json::from_slice::<IgnoredAny>(&old).is_err());
    if damaged {
        set_aside(path)?;
        notify(message(label, false));
    }
    crate::safe_file::write(path, &bytes)?;
    // The file itself is saved: a backup that could not be written costs
    // only the rescue of a later accident, not this save.
    let _ = crate::safe_file::write(&backup_path(path), &bytes);
    Ok(())
}

/// Move a damaged file out of the way under a name of its own, never over
/// one set aside before, answering where it went. One that will not move
/// is left exactly where it is.
///
/// # Errors
///
/// The file system's, when the rename is refused.
pub fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let aside = aside_path(path);
    std::fs::rename(path, &aside)?;
    tracing::warn!("{} would not read; kept as {}", path.display(), aside.display());
    Ok(aside)
}

/// `config.json` → `config.json.unreadable-20261224-103000`, numbered on if
/// one from the same second is already there.
fn aside_path(path: &Path) -> PathBuf {
    let now = crate::wall_clock::now();
    let (y, mo, d) = crate::wall_clock::date(now);
    let (h, mi, s) = crate::wall_clock::time(now);
    let stamped = with_suffix(path, &format!(".unreadable-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}"));
    let mut aside = stamped.clone();
    let mut n = 2;
    while aside.exists() {
        aside = with_suffix(&stamped, &format!("-{n}"));
        n += 1;
    }
    aside
}

/// What the bar says about a damaged file named `label`.
fn message(label: &str, restored: bool) -> String {
    if restored {
        format!("{label} file was damaged \u{00b7} restored from backup")
    } else {
        format!("{label} file was damaged \u{00b7} reset, old copy kept")
    }
}

fn notify(words: String) {
    NOTICES.lock().unwrap_or_else(PoisonError::into_inner).push(words);
    PENDING.store(true, Ordering::Release);
}

/// What the bottom bar should say about damaged files since it last asked,
/// if anything: one file's own words, or a count for several.
#[must_use]
pub fn take_notice() -> Option<String> {
    if !PENDING.swap(false, Ordering::Acquire) {
        return None;
    }
    let notices = std::mem::take(&mut *NOTICES.lock().unwrap_or_else(PoisonError::into_inner));
    match notices.len() {
        0 => None,
        1 => notices.into_iter().next(),
        n => Some(format!("{n} files were damaged \u{00b7} old copies kept")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-player-file-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn unreadable(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().contains(".unreadable-"))
            .collect()
    }

    #[test]
    fn a_damaged_file_comes_back_from_its_backup_and_is_kept_aside() {
        let dir = scratch("restore");
        let path = dir.join("config.json");
        save(&path, "settings", &json!({"theme": 3, "export_dir": "/music"})).unwrap();
        std::fs::write(&path, b"{\"theme\": 3, \"expo").unwrap();

        let back: Value = load(&path, "settings").unwrap();
        assert_eq!(back, json!({"theme": 3, "export_dir": "/music"}));
        // Restored under its own name, and the damaged one is still there.
        let again: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(again, back);
        let aside = unreadable(&dir);
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(&aside[0]).unwrap(), b"{\"theme\": 3, \"expo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_file_with_no_backup_is_kept_aside_not_written_over() {
        let dir = scratch("aside");
        let path = dir.join("practice.json");
        std::fs::write(&path, b"not json, but the player's").unwrap();
        assert_eq!(load::<Value>(&path, "practice"), None);
        save(&path, "practice", &json!({"a": 1})).unwrap();
        let aside = unreadable(&dir);
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(&aside[0]).unwrap(), b"not json, but the player's");
        assert_eq!(load::<Value>(&path, "practice"), Some(json!({"a": 1})));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_never_writes_over_a_file_that_is_not_json() {
        let dir = scratch("guard");
        let path = dir.join("progressions.json");
        std::fs::write(&path, b"[{\"name\": \"half").unwrap();
        // Saved without a load first: the damaged file still moves aside.
        save(&path, "progressions", &json!([])).unwrap();
        let aside = unreadable(&dir);
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(&aside[0]).unwrap(), b"[{\"name\": \"half");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_file_is_nothing_and_touches_nothing() {
        let dir = scratch("missing");
        let path = dir.join("config.json");
        std::fs::write(backup_path(&path), b"{\"theme\": 1}").unwrap();
        // The player deleted it to start again: the backup is not forced on them.
        assert_eq!(load::<Value>(&path, "settings"), None);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_messages_fit_the_bar() {
        for label in ["settings", "practice", "progressions"] {
            for restored in [false, true] {
                assert!(message(label, restored).chars().count() <= 60, "{}", message(label, restored));
            }
        }
    }
}
