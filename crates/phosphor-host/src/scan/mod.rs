//! What is in each plugin file, found without trusting it.
//!
//! Loading a plugin runs its code, and a plugin that crashes takes the
//! process with it. So the scan never loads one in Phosphor itself: each
//! file is opened by a child process — `phosphor --scan-plugin <path>
//! --format clap` — which prints what it found and exits ([`child`]). The
//! parent runs a few at once with a time limit each ([`runner`]); one that
//! crashes, hangs or talks nonsense goes on the skip list with the reason,
//! and the rest of the scan carries on. What was found is remembered by file
//! fingerprint ([`cache`]), so a plugin is only ever loaded to be scanned
//! once per install or update.
//!
//! A VST3 that ships a `moduleinfo.json` describes itself in that file, and
//! is read without loading anything at all ([`vst3`]).

pub mod cache;
pub mod child;
mod clap;
pub mod runner;
pub mod vst3;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Format;

/// One plugin, as a scan describes it. A file can hold several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub format: Format,
    /// The plugin's own identity: a CLAP's id, a VST3's class id in hex.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vendor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    pub path: PathBuf,
    /// Makes sound from notes, rather than rewriting audio.
    pub instrument: bool,
}

/// Why a plugin file is on the skip list — in words a player reads.
pub type Reason = String;

/// Everything in the file at `path`, read in this process.
///
/// This is the child's job: it loads the plugin. Called anywhere else, a
/// plugin that crashes takes the caller with it.
///
/// # Errors
///
/// What went wrong, in a sentence: the file is not a plugin, or it would
/// not load.
pub fn scan_here(format: Format, path: &Path) -> Result<Vec<Found>, Reason> {
    match format {
        Format::Clap => clap::scan(path),
        Format::Vst3 => vst3::scan_binary(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_plugin_lists_its_three_plugins() {
        let dir = std::env::temp_dir().join(format!("phosphor-scan-{}", std::process::id()));
        let path = phosphor_test_plugin::install_into(&dir);
        let found = scan_here(Format::Clap, &path).expect("the fixture loads");
        let ids: Vec<_> = found.iter().map(|f| (f.id.as_str(), f.instrument)).collect();
        assert_eq!(
            ids,
            [
                (phosphor_test_plugin::SINE_ID, true),
                (phosphor_test_plugin::GAIN_ID, false),
                (phosphor_test_plugin::DELAY_ID, false)
            ]
        );
        assert_eq!(found[0].name, "Test Sine");
        assert_eq!(found[0].vendor, "Phosphor");
        assert!(scan_here(Format::Clap, &dir.join("nothing.clap")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
