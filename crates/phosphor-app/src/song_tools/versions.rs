//! `phosphor --versions song.phos`: the copies Phosphor kept of a song
//! ([`crate::versions`]), numbered newest first, so `--diff song.phos
//! --version 2` can name one. The numbers are the list's: the next kept
//! version becomes 1 and moves the rest down one.

use std::path::{Path, PathBuf};

use crate::versions::{self, Version};
use crate::wall_clock::Local;

/// The kept versions of the song at `song`, newest first. A song whose
/// file has gone still has its versions — that is what they are for — so
/// only a name with neither is refused.
pub fn of(song: &Path) -> Result<Vec<Version>, String> {
    let path = crate::paths::find_session(song);
    let folder = versions::folder_of(&path);
    if !path.exists() && !folder.is_dir() {
        return Err(crate::export::headless::no_such_file(&path));
    }
    Ok(versions::list(&folder))
}

/// `2026-12-31 22:14`: when a version was kept, or a song saved, whole.
pub(crate) fn stamp(at: Local) -> String {
    let (y, mo, d) = crate::wall_clock::date(at);
    let (h, mi, _) = crate::wall_clock::time(at);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

/// The listing: a line each, `  1  2026-12-31 22:14  today 22:14 · auto
/// · 4 KB`, or what to do when there are none.
#[must_use]
pub fn lines(song: &Path, list: &[Version], now: Local) -> Vec<String> {
    if list.is_empty() {
        return vec![format!(
            "{} has no kept versions yet \u{00b7} Phosphor keeps one as you work and each time you save",
            song.display()
        )];
    }
    let mut lines = vec![format!("{} \u{00b7} {}, newest first", song.display(), crate::song_tools::count(list.len(), "kept version"))];
    lines.extend(list.iter().enumerate().map(|(index, version)| {
        format!("{:>3}  {}  {} \u{00b7} {}", index + 1, stamp(version.at), versions::row(version, now), versions::size_words(version.bytes))
    }));
    lines.push("compare one with the song: phosphor --diff SONG --version N".into());
    lines
}

/// The listing for a script.
#[must_use]
pub fn json(list: &[Version]) -> serde_json::Value {
    let rows: Vec<_> = list
        .iter()
        .enumerate()
        .map(|(index, v)| {
            serde_json::json!({
                "number": index + 1,
                "path": v.path.display().to_string(),
                "kept": stamp(v.at),
                "reason": v.reason,
                "bytes": v.bytes,
            })
        })
        .collect();
    serde_json::Value::Array(rows)
}

/// Version `number` of the song at `song`, counting the newest as 1.
pub fn pick(song: &Path, number: usize) -> Result<PathBuf, String> {
    let list = of(song)?;
    match number.checked_sub(1).and_then(|index| list.get(index)) {
        Some(version) => Ok(version.path.clone()),
        None if list.is_empty() => Err(format!("{} has no kept versions yet", song.display())),
        None => Err(format!(
            "there is no version {number} \u{00b7} {} has {} (phosphor --versions {} lists them)",
            song.display(),
            list.len(),
            song.display()
        )),
    }
}
