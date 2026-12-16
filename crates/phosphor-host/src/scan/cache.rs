//! What every plugin file held the last time it was scanned, kept between
//! runs in `plugins.json` in Phosphor's own folder.
//!
//! Keyed by the file and its fingerprint — size and modification time — so
//! an unchanged plugin is never loaded again just to be listed, and an
//! updated one is. A file that could not be scanned stays on the skip list,
//! with its reason, until it changes or the player asks to try it again.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Found, Reason};
use crate::discover::Candidate;
use crate::Format;

/// The file's format version.
const VERSION: u32 = 1;

/// Everything known about the plugin files on this computer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cache {
    pub version: u32,
    #[serde(default)]
    pub files: Vec<Scanned>,
}

/// One plugin file, as it was when it was scanned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scanned {
    pub format: Format,
    pub path: PathBuf,
    pub mtime: u64,
    pub size: u64,
    /// What it holds. Empty for a skipped file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<Found>,
    /// Why it is on the skip list, when it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<Reason>,
}

impl Scanned {
    /// Whether this is still the file `candidate` found.
    #[must_use]
    pub fn matches(&self, candidate: &Candidate) -> bool {
        self.format == candidate.format
            && self.path == candidate.path
            && self.mtime == candidate.mtime
            && self.size == candidate.size
    }

    /// A file as found, with what scanning it gave.
    #[must_use]
    pub fn of(candidate: &Candidate, answer: Result<Vec<Found>, Reason>) -> Self {
        let (plugins, skipped) = match answer {
            Ok(plugins) => (plugins, None),
            Err(reason) => (Vec::new(), Some(reason)),
        };
        Self {
            format: candidate.format,
            path: candidate.path.clone(),
            mtime: candidate.mtime,
            size: candidate.size,
            plugins,
            skipped,
        }
    }
}

impl Cache {
    /// The cache at `path`. One that is missing or unreadable is empty: the
    /// next scan rebuilds it, and nothing in it is anything but a shortcut.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|cache| cache.version == VERSION)
            .unwrap_or_else(|| Self { version: VERSION, files: Vec::new() })
    }

    /// Write the cache to `path`, whole or not at all: to a `.part` beside
    /// it, renamed over the old one once it is complete.
    ///
    /// # Errors
    ///
    /// The file system's, if the folder cannot be made or written.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("json.part");
        let json = serde_json::to_string_pretty(&Self { version: VERSION, files: self.files.clone() })
            .map_err(io::Error::other)?;
        std::fs::write(&part, json)?;
        std::fs::rename(&part, path)
    }

    /// What this cache says about `candidate`, if it is unchanged since.
    #[must_use]
    pub fn get(&self, candidate: &Candidate) -> Option<&Scanned> {
        self.files.iter().find(|f| f.matches(candidate))
    }

    /// Every plugin found, in file order.
    pub fn plugins(&self) -> impl Iterator<Item = &Found> {
        self.files.iter().flat_map(|f| &f.plugins)
    }

    /// Every file on the skip list.
    pub fn skipped(&self) -> impl Iterator<Item = &Scanned> {
        self.files.iter().filter(|f| f.skipped.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cache_round_trips_and_an_unreadable_one_is_empty() {
        let dir = std::env::temp_dir().join(format!("phosphor-cache-{}", std::process::id()));
        let path = dir.join("plugins.json");
        let candidate = Candidate { format: Format::Clap, path: "/a.clap".into(), mtime: 5, size: 9 };
        let cache = Cache { version: VERSION, files: vec![Scanned::of(&candidate, Err("crashed while scanning".into()))] };
        cache.save(&path).unwrap();
        assert!(!path.with_extension("json.part").exists(), "the part file was left behind");
        let back = Cache::load(&path);
        assert_eq!(back, cache);
        assert_eq!(back.skipped().count(), 1);
        assert!(back.get(&candidate).is_some());
        assert!(back.get(&Candidate { mtime: 6, ..candidate }).is_none(), "a changed file is not the file scanned");

        std::fs::write(&path, "{ garbage").unwrap();
        assert!(Cache::load(&path).files.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
