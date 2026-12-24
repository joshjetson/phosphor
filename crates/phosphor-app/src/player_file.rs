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
/// cannot both find a damaged file and both move it. Per process: two
/// Phosphors open at once can still race on practice or progressions,
/// where the atomic write keeps the cost to one save, never the file.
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

/// The bytes at `path`: `None` only when there is no such file. Any other
/// failure — no permission, a disk error, a file another program holds —
/// is an error, and the bar says so once: such a file is there, and is
/// never taken for missing and written over.
fn read(path: &Path, label: &str) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => {
            tracing::warn!("{} could not be read: {e}", path.display());
            notify(unreadable(label));
            Err(e)
        }
    }
}

/// Read `path`. `None` when there is no such file, or when it was damaged
/// and there was no backup to bring back. `label` names the file to the
/// player: "settings", "practice".
///
/// # Errors
///
/// The file is there and could not be read (see [`read`]).
pub fn load<T: DeserializeOwned>(path: &Path, label: &str) -> io::Result<Option<T>> {
    let _held = busy();
    let Some(bytes) = read(path, label)? else { return Ok(None) };
    if let Ok(value) = serde_json::from_slice(&bytes) {
        return Ok(Some(value));
    }
    if let Err(e) = set_aside(path) {
        // Left where it is; a save will refuse to write over it.
        tracing::warn!("{} would not read and could not be moved: {e}", path.display());
        return Ok(None);
    }
    let backup = std::fs::read(backup_path(path)).ok();
    let restored = backup.and_then(|bytes| serde_json::from_slice::<T>(&bytes).ok().map(|value| (value, bytes)));
    notify(message(label, restored.is_some()));
    let Some((value, bytes)) = restored else { return Ok(None) };
    // Back under its own name, so the next read needs no rescue.
    let _ = crate::safe_file::write(path, &bytes);
    Ok(Some(value))
}

/// Write `value` to `path`, whole or not at all, and keep it as the backup
/// too. A file already there that is not JSON at all is moved aside first,
/// and one that is there but cannot be read is not written at all.
///
/// # Errors
///
/// The file system's; that the file there could not be read; or that a
/// damaged file could not be moved aside.
pub fn save<T: Serialize + ?Sized>(path: &Path, label: &str, value: &T) -> io::Result<()> {
    let _held = busy();
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let old = read(path, label)?;
    if old.as_deref().is_some_and(|old| serde_json::from_slice::<IgnoredAny>(old).is_err()) {
        set_aside(path)?;
        notify(message(label, false));
    }
    crate::safe_file::write(path, &bytes)?;
    // The file itself is saved: a backup that could not be written costs
    // only the rescue of a later accident, not this save. One already
    // holding these bytes is not written again.
    let backup = backup_path(path);
    if std::fs::read(&backup).ok().as_deref() != Some(bytes.as_slice()) {
        let _ = crate::safe_file::write(&backup, &bytes);
    }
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

/// What the bar says about a file named `label` that is there and cannot
/// be read.
fn unreadable(label: &str) -> String {
    format!("{label} file could not be read \u{00b7} left as it is")
}

/// Queue `words` for the bar — once a run: a file that cannot be read is
/// met again at every read, and the bar should not repeat itself.
fn notify(words: String) {
    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    if said.contains(&words) {
        return;
    }
    said.push(words.clone());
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
        n => Some(format!("{n} files damaged or unreadable \u{00b7} nothing overwritten")),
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

        let back: Value = load(&path, "settings").unwrap().unwrap();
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
        assert_eq!(load::<Value>(&path, "practice").unwrap(), None);
        save(&path, "practice", &json!({"a": 1})).unwrap();
        let aside = unreadable(&dir);
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(&aside[0]).unwrap(), b"not json, but the player's");
        assert_eq!(load::<Value>(&path, "practice").unwrap(), Some(json!({"a": 1})));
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
        assert_eq!(load::<Value>(&path, "settings").unwrap(), None);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_messages_fit_the_bar() {
        for label in ["settings", "practice", "progressions"] {
            for restored in [false, true] {
                assert!(message(label, restored).chars().count() <= 60, "{}", message(label, restored));
            }
            let words = super::unreadable(label);
            assert!(words.chars().count() <= 60, "{words}");
        }
    }

    /// The hole this closes: a file that is there but cannot be read was
    /// taken for missing, and the next save replaced it — and its backup —
    /// with almost nothing.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_never_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("unreadable");
        let path = dir.join("practice.json");
        save(&path, "practice", &json!({"a": 1, "b": 2})).unwrap();
        let before = std::fs::read(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads anyway; there is nothing to show then.
        if std::fs::read(&path).is_err() {
            assert!(load::<Value>(&path, "practice").is_err());
            assert!(save(&path, "practice", &json!({"c": 3})).is_err(), "it wrote over a file it could not read");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), before);
            assert_eq!(std::fs::read(backup_path(&path)).unwrap(), before, "the backup was replaced");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
