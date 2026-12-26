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
    keep_named(dir, &table.name, bytes)
}

/// A table's file `bytes` kept in the library folder `dir` under `name` —
/// the player's own for it — or the next free one: the path it is at.
///
/// # Errors
///
/// Words for a player when the folder or the file cannot be written.
pub fn keep_named(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let base = file_name(name);
    for n in 1..=NAMES_TRIED {
        let path = dir.join(format!("{}.wav", numbered(&base, n)));
        match std::fs::read(&path) {
            Ok(there) if there == bytes => return Ok(path),
            // A name that is not free is never written over — and only a
            // file that is not there is free: one that is there but will
            // not read (locked, unreadable) is someone's, and is left be.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                phosphor_core::safe_file::write(&path, bytes).map_err(|e| format!("could not write {}: {e}", path.display()))?;
                return Ok(path);
            }
            _ => {}
        }
    }
    Err(format!("{name} could not be kept: {NAMES_TRIED} names in {} are taken or unreadable", dir.display()))
}

/// How many names [`keep_in`] tries before it gives up rather than search
/// a folder it cannot read for ever.
const NAMES_TRIED: usize = 1_000;

/// The `n`th name a table called `base` is kept under: `pad`, `pad 2`, ….
fn numbered(base: &str, n: usize) -> String {
    if n == 1 { base.to_string() } else { format!("{base} {n}") }
}

/// The table called `name` whose id is `id`, looked for in the library
/// folder `dir`: under its name, or a numbered copy of it, in that order.
/// Matched by name first, so only those few files are read and built —
/// each a whole build — and the first whose table is the one wins.
#[must_use]
pub fn find_in(dir: &Path, name: &str, id: u64, place: usize) -> Option<UserTable> {
    let base = file_name(name);
    let stems: std::collections::HashSet<String> =
        std::fs::read_dir(dir).ok()?.flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned())).collect();
    let mut taken: Vec<usize> = stems
        .iter()
        .filter_map(|stem| if *stem == base { Some(1) } else { stem.strip_prefix(&format!("{base} "))?.parse::<usize>().ok().filter(|&n| n >= 2) })
        .collect();
    taken.sort_unstable();
    taken.into_iter().find_map(|n| {
        let bytes: Arc<[u8]> = Arc::from(std::fs::read(dir.join(format!("{}.wav", numbered(&base, n)))).ok()?);
        UserTable::from_bytes(name, bytes, place).ok().filter(|t| t.id == id)
    })
}
