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

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};

/// What the bottom bar calls this file.
const LABEL: &str = "settings";

/// One change at a time: each is a read, a change and a write, and two
/// threads interleaving them would each write back a file without the
/// other's key.
static CHANGING: Mutex<()> = Mutex::new(());

/// Where the file lives: the application folder (see [`crate::paths`]).
#[must_use]
pub fn config_file() -> Option<PathBuf> {
    crate::paths::app_dir().map(|dir| dir.join("config.json"))
}

/// One preference, if the file has it.
#[must_use]
pub fn read(key: &str) -> Option<Value> {
    read_in(&config_file()?, key)
}

/// Remember one preference. Quietly does nothing where there is nowhere to
/// keep it: a preference is not worth an error on the screen.
pub fn write(key: &str, value: Value) {
    if let Some(path) = config_file() {
        let _ = write_in(&path, key, value);
    }
}

/// [`read`], from a file of the caller's choosing.
#[must_use]
pub fn read_in(path: &Path, key: &str) -> Option<Value> {
    crate::player_file::load::<Map<String, Value>>(path, LABEL)?.remove(key)
}

/// [`write`], into a file of the caller's choosing. A damaged file is never
/// written over: the load moves it aside and brings back the backup, whose
/// keys this one joins.
pub fn write_in(path: &Path, key: &str, value: Value) -> std::io::Result<()> {
    let _held = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut map = crate::player_file::load::<Map<String, Value>>(path, LABEL).unwrap_or_default();
    map.insert(key.to_string(), value);
    crate::player_file::save(path, LABEL, &map)
}

#[cfg(test)]
mod tests {
    use super::*;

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
