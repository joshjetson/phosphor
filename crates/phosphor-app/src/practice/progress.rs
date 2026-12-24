//! Saved practice progress: one JSON file, one record per exercise
//! variant, keyed by the exercise's stable id.
//!
//! The number that matters is `clean_bpm` — the fastest tempo the player
//! has passed the exercise at. It is the iReal insight made durable:
//! "keep going until you can no longer keep up; that tempo is your
//! current limit" — except here the limit is earned by clean reps, not
//! guessed at, and it is the progress bar.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExerciseRecord {
    /// The fastest BPM passed clean (3 reps in a row).
    pub clean_bpm: u32,
    /// Total clean reps ever, for the practice log's sense of history.
    pub clean_reps: u32,
    pub attempts: u32,
}

pub type Progress = HashMap<String, ExerciseRecord>;

fn path() -> Option<PathBuf> {
    crate::paths::app_dir().map(|d| d.join("practice.json"))
}

/// What the bottom bar calls this file.
const LABEL: &str = "practice";

/// Load. Missing file = fresh start; a damaged one is moved aside and its
/// backup brought back (see [`crate::player_file`]) — it used to be read as
/// a fresh start and then written over by the next save. One that cannot
/// be read is a fresh start too, and [`save`] then refuses to touch it.
#[must_use]
pub fn load() -> Progress {
    path().and_then(|path| crate::player_file::load(&path, LABEL).ok().flatten()).unwrap_or_default()
}

pub fn save(progress: &Progress) -> std::io::Result<()> {
    let Some(path) = path() else {
        return Err(std::io::Error::other("no home directory"));
    };
    crate::player_file::save(&path, LABEL, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip() {
        let mut p = Progress::new();
        p.insert(
            "maj_scale:C:rh".into(),
            ExerciseRecord { clean_bpm: 84, clean_reps: 12, attempts: 30 },
        );
        let json = serde_json::to_string(&p).unwrap();
        let back: Progress = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p);
    }

    /// A damaged practice file comes back from its backup, and a save after
    /// it never writes over the damaged one.
    #[test]
    fn damaged_progress_is_restored_and_never_written_over() {
        let dir = std::env::temp_dir().join(format!("phosphor-practice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("practice.json");
        let mut p = Progress::new();
        p.insert("maj_scale:C:rh".into(), ExerciseRecord { clean_bpm: 84, clean_reps: 12, attempts: 30 });
        crate::player_file::save(&path, LABEL, &p).unwrap();
        std::fs::write(&path, b"{\"maj_scale:C:rh\": {\"clean_bpm\": 8").unwrap();

        let back: Progress = crate::player_file::load(&path, LABEL).unwrap().unwrap_or_default();
        assert_eq!(back, p);
        crate::player_file::save(&path, LABEL, &back).unwrap();
        let kept = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("practice.json.unreadable-"))
            .count();
        assert_eq!(kept, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
