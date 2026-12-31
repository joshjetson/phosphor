//! `config.json`: the player's preferences on this machine, one key each.
//!
//! The theme lives here, and the folder exports go to. Every write reads the
//! file, changes its own key and writes the rest back as it found it, so
//! that remembering one preference never forgets another — the theme used
//! to write the whole file as `{"theme": n}`, which would have wiped any
//! second key the first time the player changed palettes.
//!
//! The file is read and written through [`crate::player_file`]: a write is
//! whole or not at all, a last good copy is kept beside it, and a file that
//! will not parse is moved aside and the backup brought back — it was once
//! replaced outright, so one damaged write cost the player every setting.
//!
//! A write that is whole is a write that waits for the disk — tens of
//! milliseconds on a Mac, more on a Raspberry Pi's SD card — so [`write`]
//! does not do it on the caller's thread. It notes the change and a writer
//! thread saves once the changes stop for a moment: a held key that walks
//! the themes is one save, not one a press, and the screen never waits.
//! [`read`] answers from the noted changes first; [`flush`] saves them now,
//! for the end of the run.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

/// What the bottom bar calls this file.
const LABEL: &str = "settings";

/// How long the changes must stop before the writer saves them.
const QUIET: Duration = Duration::from_millis(250);

/// One change at a time: each is a read, a change and a write, and two
/// threads interleaving them would each write back a file without the
/// other's key. Per process: two Phosphors at once can still race, which
/// the atomic write keeps to losing a change, never the file.
static CHANGING: Mutex<()> = Mutex::new(());

/// Changes noted and not yet saved: the file, the key, the value — the
/// last for each key, a handful at most.
struct Noted {
    changes: Vec<(PathBuf, String, Value)>,
    last: Option<Instant>,
}

static NOTED: Mutex<Noted> = Mutex::new(Noted { changes: Vec::new(), last: None });
/// Wakes the writer when a change is noted.
static WAKE: Condvar = Condvar::new();
/// Held while noted changes are being saved, so [`flush`] waits for a save
/// the writer has already taken rather than finding nothing and returning.
static SAVING: Mutex<()> = Mutex::new(());
static WRITER: Once = Once::new();

fn noted() -> MutexGuard<'static, Noted> {
    NOTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where the file lives: the application folder (see [`crate::paths`]).
///
/// Built for tests, each test thread has a file of its own in the test
/// run's scratch home: the suite runs its tests side by side, and with one
/// shared file a test that flipped a preference was read back by whichever
/// test asked next — a pass or a fail by the order the threads ran. A test
/// naming a folder with the override still gets that folder's one file.
#[must_use]
pub fn config_file() -> Option<PathBuf> {
    #[cfg(any(test, feature = "test-home"))]
    if std::env::var_os(crate::paths::OVERRIDE_VAR).is_none() {
        let thread: String = format!("{:?}", std::thread::current().id()).chars().filter(char::is_ascii_digit).collect();
        return Some(crate::paths::test_home().join(format!("config-{thread}.json")));
    }
    crate::paths::app_dir().map(|dir| dir.join("config.json"))
}

/// One preference, if the file has it — or a change to it not saved yet.
#[must_use]
pub fn read(key: &str) -> Option<Value> {
    let path = config_file()?;
    let pending = noted().changes.iter().find(|(p, k, _)| *p == path && k == key).map(|(_, _, v)| v.clone());
    pending.or_else(|| read_in(&path, key))
}

/// Remember one preference, saved by the writer thread a moment later.
/// Quietly does nothing where there is nowhere to keep it: a preference is
/// not worth an error on the screen.
pub fn write(key: &str, value: Value) {
    let Some(path) = config_file() else { return };
    {
        let mut noted = noted();
        noted.changes.retain(|(p, k, _)| !(*p == path && k == key));
        noted.changes.push((path, key.to_string(), value));
        noted.last = Some(Instant::now());
    }
    WRITER.call_once(|| {
        let spawned = std::thread::Builder::new().name("settings".into()).spawn(writer);
        if spawned.is_err() {
            tracing::warn!("no settings writer thread: preferences are saved at exit");
        }
    });
    WAKE.notify_one();
}

/// Save every noted change now. The end of a run calls it, so a change
/// made just before quitting is not lost.
pub fn flush() {
    let _saving = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
    save_noted(std::mem::take(&mut noted().changes));
}

/// The writer: waits for a change, then for the changes to stop, then
/// saves them.
fn writer() {
    loop {
        let _saving;
        let changes = {
            let mut noted = noted();
            loop {
                match noted.last {
                    None => noted = WAKE.wait(noted).unwrap_or_else(PoisonError::into_inner),
                    Some(at) if at.elapsed() < QUIET => {
                        let rest = QUIET - at.elapsed();
                        noted = WAKE.wait_timeout(noted, rest).unwrap_or_else(PoisonError::into_inner).0;
                    }
                    Some(_) => break,
                }
            }
            noted.last = None;
            // Taken before the changes are, so a flush that comes now waits
            // for this save. Never waited on while a flush holds it and
            // wants the noted list: a flush takes the list only briefly.
            drop(noted);
            _saving = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut self::noted().changes)
        };
        save_noted(changes);
    }
}

/// Save `changes`, one load and one save for each file they touch.
fn save_noted(mut changes: Vec<(PathBuf, String, Value)>) {
    while let Some((path, _, _)) = changes.first() {
        let path = path.clone();
        let (these, rest): (Vec<_>, Vec<_>) = changes.into_iter().partition(|(p, _, _)| *p == path);
        changes = rest;
        if let Err(e) = write_all_in(&path, these.into_iter().map(|(_, k, v)| (k, v))) {
            tracing::warn!("settings not saved to {}: {e}", path.display());
        }
    }
}

/// [`read`], from a file of the caller's choosing.
#[must_use]
pub fn read_in(path: &Path, key: &str) -> Option<Value> {
    crate::player_file::load::<Map<String, Value>>(path, LABEL).ok()??.remove(key)
}

/// [`write`], into a file of the caller's choosing, saved before it
/// returns. A damaged file is never written over: the load moves it aside
/// and brings back the backup, whose keys this one joins. A file that is
/// there but cannot be read is left alone and the write refused.
pub fn write_in(path: &Path, key: &str, value: Value) -> std::io::Result<()> {
    write_all_in(path, std::iter::once((key.to_string(), value)))
}

fn write_all_in(path: &Path, changes: impl IntoIterator<Item = (String, Value)>) -> std::io::Result<()> {
    let _held = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut map = crate::player_file::load::<Map<String, Value>>(path, LABEL)?.unwrap_or_default();
    map.extend(changes);
    crate::player_file::save(path, LABEL, &map)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preference another test thread writes is never what this one
    /// reads: the race that flipped `test_automation_record`'s write mode
    /// under it, played out in order so it cannot pass by luck.
    #[test]
    fn a_test_never_reads_another_tests_preferences() {
        const KEY: &str = "test_config_isolation";
        std::thread::spawn(|| {
            write(KEY, Value::from("theirs"));
            flush();
        })
        .join()
        .unwrap();
        assert_eq!(read(KEY), None, "another test's preference reached this one");
        write(KEY, Value::from("mine"));
        flush();
        assert_eq!(read(KEY), Some(Value::from("mine")));
        let file = config_file().unwrap();
        assert!(file.starts_with(std::env::temp_dir()), "{file:?}");
    }

    /// A held key's changes are noted, read back before they are saved,
    /// and saved by a flush.
    #[test]
    fn changes_are_read_back_before_they_are_saved() {
        // Another test may point the folder elsewhere for a moment: then
        // there is nothing to compare.
        let Some(path) = config_file() else { return };
        for n in 0..50 {
            write("held_key_walk", Value::from(n));
        }
        if config_file().as_ref() != Some(&path) {
            return;
        }
        assert_eq!(read("held_key_walk"), Some(Value::from(49)), "a read missed a change not yet saved");
        flush();
        assert_eq!(read_in(&path, "held_key_walk"), Some(Value::from(49)), "the flush did not save it");
    }

    #[cfg(unix)]
    #[test]
    fn a_settings_file_that_cannot_be_read_is_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("unreadable");
        let path = dir.join("config.json");
        write_in(&path, "theme", Value::from(3)).unwrap();
        write_in(&path, "export_dir", Value::from("/music")).unwrap();
        let before = std::fs::read(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&path).is_err() {
            assert_eq!(read_in(&path, "theme"), None);
            assert!(write_in(&path, "theme", Value::from(4)).is_err(), "it wrote over settings it could not read");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), before);
            assert_eq!(std::fs::read(crate::player_file::backup_path(&path)).unwrap(), before);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writing_one_key_keeps_the_others() {
        let dir = std::env::temp_dir().join(format!("phosphor-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        write_in(&path, "theme", Value::from(3)).unwrap();
        write_in(&path, "export_dir", Value::from("/music")).unwrap();
        write_in(&path, "theme", Value::from(4)).unwrap();
        assert_eq!(read_in(&path, "theme"), Some(Value::from(4)));
        assert_eq!(read_in(&path, "export_dir"), Some(Value::from("/music")));
        assert_eq!(read_in(&path, "nothing"), None);
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-config-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The bug this guards: a damaged file followed by any preference
    /// change used to leave a file holding that one preference.
    #[test]
    fn a_damaged_file_and_a_change_keep_every_other_setting() {
        let dir = scratch("damaged");
        let path = dir.join("config.json");
        write_in(&path, "theme", Value::from(3)).unwrap();
        write_in(&path, "export_dir", Value::from("/music")).unwrap();
        write_in(&path, "mouse", Value::from(true)).unwrap();
        // A half file, as a power cut through a plain write would leave.
        std::fs::write(&path, b"{\n  \"export_dir\": \"/mu").unwrap();

        write_in(&path, "theme", Value::from(5)).unwrap();
        assert_eq!(read_in(&path, "theme"), Some(Value::from(5)));
        assert_eq!(read_in(&path, "export_dir"), Some(Value::from("/music")));
        assert_eq!(read_in(&path, "mouse"), Some(Value::from(true)));
        // And the damaged one is kept, not wiped.
        let aside: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("config.json.unreadable-"))
            .collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(aside[0].path()).unwrap(), b"{\n  \"export_dir\": \"/mu");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_write_that_cannot_finish_leaves_the_old_settings() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("locked");
        let path = dir.join("config.json");
        write_in(&path, "theme", Value::from(3)).unwrap();
        let before = std::fs::read(&path).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let refused = std::fs::write(dir.join("probe"), b"x").is_err();
        let result = write_in(&path, "theme", Value::from(4));
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        if refused {
            assert!(result.is_err());
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_threads_changing_settings_lose_neither_key() {
        let dir = scratch("threads");
        let path = dir.join("config.json");
        std::thread::scope(|s| {
            for key in ["theme", "cue_output"] {
                let path = &path;
                s.spawn(move || {
                    for n in 0..40 {
                        write_in(path, key, Value::from(n)).unwrap();
                    }
                });
            }
        });
        assert_eq!(read_in(&path, "theme"), Some(Value::from(39)));
        assert_eq!(read_in(&path, "cue_output"), Some(Value::from(39)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
