//! `config.json`: the player's preferences on this machine, one key each.
//!
//! The theme lives here, and the folder exports go to. Every write reads the
//! file, changes its own key and writes the rest back as it found it, so
//! that remembering one preference never forgets another — the theme used
//! to write the whole file as `{"theme": n}`, which would have wiped any
//! second key the first time the player changed palettes.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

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
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<Map<String, Value>>(&text).ok()?.remove(key)
}

/// [`write`], into a file of the caller's choosing. A file that will not
/// parse is replaced rather than merged: its keys are already unreadable.
pub fn write_in(path: &Path, key: &str, value: Value) -> std::io::Result<()> {
    let mut map = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Map<String, Value>>(&text).ok())
        .unwrap_or_default();
    map.insert(key.to_string(), value);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(&Value::Object(map)).unwrap_or_default();
    std::fs::write(path, text)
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
}
