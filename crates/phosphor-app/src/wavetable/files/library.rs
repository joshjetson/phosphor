//! The player's own tables, kept in `<app dir>/wavetables` as the WAV files
//! the common wavetable synths read, so a table made or imported here can
//! be taken to another synth.
//!
//! Every write goes through the one safe-write helper. A name already taken
//! by a different table is never written over: the new one takes the next
//! free name (`pad 2`). The same table under its own name is left as it
//! is.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::wavetable::user::UserTable;

/// The library folder.
#[must_use]
pub fn dir() -> Option<PathBuf> {
    crate::paths::app_dir().map(|d| d.join("wavetables"))
}

/// A name made safe to be a file's: letters, digits, spaces, `-` and `_`
/// kept, anything else a `-`, never empty.
#[must_use]
pub fn file_name(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '-' }).collect();
    let clean = clean.trim().to_string();
    if clean.is_empty() { "table".to_string() } else { clean }
}

/// `table` kept in the library folder `dir`, under its name or the next
/// free one: the path it is at.
///
/// # Errors
///
/// Words for a player when the folder or the file cannot be written.
pub fn keep_in(dir: &Path, table: &UserTable) -> Result<PathBuf, String> {
    let bytes = table.bytes().ok_or_else(|| format!("{} is missing and cannot be kept", table.name))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let base = file_name(&table.name);
    for n in 1.. {
        let stem = if n == 1 { base.clone() } else { format!("{base} {n}") };
        let path = dir.join(format!("{stem}.wav"));
        match std::fs::read(&path) {
            Ok(there) if *there == **bytes => return Ok(path),
            Ok(_) => continue,
            Err(_) => {
                phosphor_core::safe_file::write(&path, bytes).map_err(|e| format!("could not write {}: {e}", path.display()))?;
                return Ok(path);
            }
        }
    }
    unreachable!("an endless count runs out of names")
}

/// The table called `name` whose id is `id`, looked for in the library
/// folder `dir`: under its name, or a numbered copy of it.
#[must_use]
pub fn find_in(dir: &Path, name: &str, id: u64, place: usize) -> Option<UserTable> {
    let base = file_name(name);
    let entries = std::fs::read_dir(dir).ok()?;
    entries.flatten().map(|e| e.path()).filter(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().starts_with(&base))).find_map(|path| {
        let bytes: Arc<[u8]> = Arc::from(std::fs::read(&path).ok()?);
        UserTable::from_bytes(name, bytes, place).ok().filter(|t| t.id == id)
    })
}
