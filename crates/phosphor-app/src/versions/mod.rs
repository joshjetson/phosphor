//! Saved versions: copies of the song kept on their own, so that work is
//! never lost to a crash, a plugin, a wrong "quit anyway" or a save over
//! the wrong thing.
//!
//! # Where they are
//!
//! A saved song keeps its versions beside it, in a folder of its own that a
//! player can see: `neon.phos` keeps them in `neon.versions/`. A song that
//! has never been saved keeps them in Phosphor's folder, in
//! `autosave/untitled-<date>-<time>/`, and its first save moves them in
//! beside it ([`audio::adopt`]).
//!
//! Each version is a whole `.phos` file named for when and why it was kept —
//! `2026-12-16 14.32.05 auto.phos`, no colons, so every file system takes
//! it. The name is the record: the list is read from the names alone.
//!
//! # Audio is shared, never copied
//!
//! A version is the song's JSON and nothing else. The paths in it are the
//! song's own, relative to the song's folder, and a version inside a
//! `.versions` folder is read from the folder that holds that folder
//! ([`crate::session_load::session_dir`]) — so it opens with its audio from
//! anywhere, `--export` included, and never has a `.samples` of its own.
//! What that asks of the save is the trap this design has to close: the
//! save's sweep keeps every file a kept version names ([`audio::named_by`]).
//!
//! # What is kept
//!
//! The newest twenty, and the last of each day for two weeks ([`prune`]).

pub mod audio;
pub mod browser;
pub mod keeper;
pub mod running;
pub mod writer;

use std::path::{Path, PathBuf};

use crate::wall_clock::{self, Local, DAY};

pub use browser::Browser;
pub use keeper::Keeper;

/// What a saved song's versions folder ends in.
pub(crate) const SUFFIX: &str = ".versions";

/// What an untitled song's folder starts with, inside the autosave folder.
const UNTITLED: &str = "untitled-";

/// How many versions are always kept, whatever their age.
pub const NEWEST: usize = 20;

/// How many days back the last version of each day is kept.
pub const DAYS: i64 = 14;

/// Why a version was kept. Its words are part of the file's name, and so
/// what the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The clock: five minutes of changes.
    Auto,
    /// The file a save wrote over, kept as it was.
    Saved,
    /// Just before a plugin loaded, named for it.
    Plugin(String),
    /// The player answered yes to throwing changes away.
    Discarded,
    /// The song as it was, just before a version replaced it.
    BeforeRestore,
}

impl Reason {
    /// The words the name and the list use.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::Auto => "auto".into(),
            Self::Saved => "saved".into(),
            Self::Plugin(name) => format!("before {}", file_safe(name)),
            Self::Discarded => "discarded".into(),
            Self::BeforeRestore => "before restore".into(),
        }
    }
}

/// A plugin's name as part of a file name: letters, digits, spaces and a
/// few marks; anything a file system might refuse becomes a dash.
fn file_safe(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_+.".contains(c) { c } else { '-' })
        .take(40)
        .collect();
    safe.trim().to_string()
}

/// One version on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub path: PathBuf,
    /// When it was kept, on the player's clock.
    pub at: Local,
    /// Why, in the words its name carries.
    pub reason: String,
    /// Its size, for the list's header.
    pub bytes: u64,
}

/// The folder a saved song's versions are kept in: `neon.phos` →
/// `neon.versions`, beside it.
#[must_use]
pub fn folder_of(song: &Path) -> PathBuf {
    let stem = song.file_stem().unwrap_or(song.as_os_str());
    let mut name = stem.to_os_string();
    name.push(SUFFIX);
    song.with_file_name(name)
}

/// A new untitled song's folder inside the autosave folder `root`, named
/// for when it started: `untitled-2026-12-16-1432`, or `…-1432-2` when
/// another song started that minute.
#[must_use]
pub fn untitled_folder(root: &Path, at: Local) -> PathBuf {
    let (y, mo, d) = wall_clock::date(at);
    let (h, mi, _) = wall_clock::time(at);
    let stem = format!("{UNTITLED}{y:04}-{mo:02}-{d:02}-{h:02}{mi:02}");
    let mut folder = root.join(&stem);
    let mut n = 2;
    while folder.exists() {
        folder = root.join(format!("{stem}-{n}"));
        n += 1;
    }
    folder
}

/// What a version belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Home {
    /// A saved song, by its file.
    Song(PathBuf),
    /// A song never saved, by the folder its versions are in.
    Untitled(PathBuf),
}

/// What the `.phos` at `path` is a version of — `None` when it is not a
/// version at all, but a song. A version is named as this module names
/// one, and is in a `<song>.versions` folder or an untitled song's folder
/// in `autosave`: a player's own folder that happens to end `.versions`
/// holds songs, not versions.
#[must_use]
pub fn home_of(path: &Path) -> Option<Home> {
    parse_name(path.file_name()?.to_str()?)?;
    let folder = path.parent()?;
    let name = folder.file_name()?.to_str()?;
    if let Some(stem) = name.strip_suffix(SUFFIX).filter(|s| !s.is_empty()) {
        return Some(Home::Song(folder.with_file_name(format!("{stem}.phos"))));
    }
    let in_autosave = folder.parent().and_then(Path::file_name).is_some_and(|n| n == "autosave");
    (name.starts_with(UNTITLED) && in_autosave).then(|| Home::Untitled(folder.to_path_buf()))
}

/// Whether `path` is a saved song's version — whose paths are read from
/// the song's folder, the one above its own.
#[must_use]
pub fn is_song_version(path: &Path) -> bool {
    matches!(home_of(path), Some(Home::Song(_)))
}

/// The file name a version kept at `at` for `reason` has.
#[must_use]
pub fn file_name(at: Local, reason: &Reason) -> String {
    let (y, mo, d) = wall_clock::date(at);
    let (h, mi, s) = wall_clock::time(at);
    format!("{y:04}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02} {}.phos", reason.words())
}

/// When and why, read back from a version's file name. `None` for any file
/// this module did not name.
#[must_use]
pub fn parse_name(name: &str) -> Option<(Local, String)> {
    let stem = name.strip_suffix(".phos")?;
    let (date, rest) = stem.split_once(' ')?;
    let (time, reason) = rest.split_once(' ')?;
    let mut date = date.split('-').map(str::parse::<u32>);
    let (y, mo, d) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let mut time = time.split('.').map(str::parse::<u32>);
    let (h, mi, s) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    let at = wall_clock::at((i32::try_from(y).ok()?, mo, d), (h, mi, s))?;
    (!reason.is_empty()).then(|| (at, reason.to_string()))
}

/// Every version in `folder`, newest first. Nothing when there is no folder.
#[must_use]
pub fn list(folder: &Path) -> Vec<Version> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut versions: Vec<Version> = entries
        .flatten()
        .filter_map(|entry| {
            let (at, reason) = parse_name(entry.file_name().to_str()?)?;
            let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some(Version { path: entry.path(), at, reason, bytes: meta.len() })
        })
        .collect();
    newest_first(&mut versions);
    versions
}

/// The order every list of versions is in: newest first, and by name
/// within one second.
pub fn newest_first(versions: &mut [Version]) {
    versions.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.path.cmp(&a.path)));
}

/// Which of `versions` (newest first) to delete at `now`: all but the
/// newest [`NEWEST`] and the last of each of the last [`DAYS`] days.
#[must_use]
pub fn prune(versions: &[Version], now: Local) -> Vec<PathBuf> {
    let today = now.div_euclid(DAY);
    let mut days_kept: Vec<i64> = Vec::new();
    versions
        .iter()
        .enumerate()
        .filter(|(i, version)| {
            let day = version.at.div_euclid(DAY);
            // Newest first, so the first seen of a day is its last.
            let last_of_day = today - day < DAYS && !days_kept.contains(&day);
            if last_of_day {
                days_kept.push(day);
            }
            *i >= NEWEST && !last_of_day
        })
        .map(|(_, version)| version.path.clone())
        .collect()
}

/// When `at` was, as a short phrase from `now`: `14:32` today, `yesterday
/// 23:05`, `Dec 14 18:40` earlier this year, `2025-12-14 18:40` before it.
#[must_use]
pub fn when(at: Local, now: Local) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (h, mi, _) = wall_clock::time(at);
    let (y, mo, d) = wall_clock::date(at);
    let days = now.div_euclid(DAY) - at.div_euclid(DAY);
    match days {
        0 => format!("{h:02}:{mi:02}"),
        1 => format!("yesterday {h:02}:{mi:02}"),
        _ if wall_clock::date(now).0 == y => format!("{} {d} {h:02}:{mi:02}", MONTHS[(mo as usize - 1).min(11)]),
        _ => format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}"),
    }
}

/// Take away the untitled songs' folders in `root` that nothing has been
/// kept in for [`DAYS`] days. Answers how many went.
pub fn sweep_untitled(root: &Path, now: Local) -> usize {
    audio::untitled_folders(root)
        .into_iter()
        .filter(|folder| list(folder).first().is_some_and(|newest| now.div_euclid(DAY) - newest.at.div_euclid(DAY) >= DAYS))
        .filter(|folder| std::fs::remove_dir_all(folder).is_ok())
        .count()
}

/// When the version at `path` was kept, as the questions say it — `14:32`
/// today, `yesterday 23:05`, `Dec 14 18:40` — or `last` for a copy an
/// older build saved aside before a plugin, which has no time in its name.
#[must_use]
pub fn when_named(path: &Path, now: Local) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(parse_name)
        .map_or_else(|| "last".to_string(), |(at, _)| when(at, now))
}

/// Which copy the question after a crash offers, short enough for the
/// smallest terminal: `the 14:32`, `yesterday's`, `the Dec 14`.
#[must_use]
pub fn which_copy(path: &Path, now: Local) -> String {
    let at = path.file_name().and_then(|n| n.to_str()).and_then(parse_name).map(|(at, _)| at);
    match at.map(|at| (now.div_euclid(DAY) - at.div_euclid(DAY), at)) {
        Some((0, at)) => format!("the {}", when(at, now)),
        Some((1, _)) => "yesterday's".into(),
        Some((_, at)) => {
            let when = when(at, now);
            // The date without the time: `Dec 14`, `2025-12-14`.
            format!("the {}", when.rsplit_once(' ').map_or(when.as_str(), |(date, _)| date))
        }
        None => "the last".into(),
    }
}

/// A list row: `today 14:32 · auto`.
#[must_use]
pub fn row(version: &Version, now: Local) -> String {
    let when = when(version.at, now);
    let when = if now.div_euclid(DAY) == version.at.div_euclid(DAY) { format!("today {when}") } else { when };
    format!("{when} \u{00b7} {}", version.reason)
}

/// A size the way the list's header says it: `4.1 MB`, `830 KB`.
#[must_use]
pub fn size_words(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

#[cfg(test)]
mod tests;
