//! Which recording each file on disk holds — every file a sidecar holds:
//! an audio track's takes, a sampler's takes and a frozen track's audio.
//!
//! A take names its file by path, and a path can come to hold another
//! recording: a save sweeps a file nothing on the timeline names, the next
//! take is given the free name, and an undo brings the first take back
//! still naming it. So for every recording file this run wrote or read,
//! this keeps the buffer that went into it. With that a save tells a file
//! that is a take's own from one that only has its name; a sweep leaves
//! the file of a take still held somewhere — the undo history, a
//! clipboard — and a new take is never given a name a held take uses.
//!
//! Held by weak reference: a buffer nothing holds any more frees its name.
//! Touched on a landing, a save and a load — never on the audio thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use phosphor_plugin::sample::SamplePcm;

static FILES: Mutex<Option<HashMap<PathBuf, Weak<SamplePcm>>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<PathBuf, Weak<SamplePcm>>) -> R) -> R {
    let mut files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
    f(files.get_or_insert_with(HashMap::new))
}

/// `path` now holds `pcm`: it was just written from it, or read into it.
pub fn note(path: &Path, pcm: &Arc<SamplePcm>) {
    with(|files| files.insert(path.to_path_buf(), Arc::downgrade(pcm)));
}

/// The file at `from` is at `to` now.
pub fn moved(from: &Path, to: &Path) {
    with(|files| {
        if let Some(pcm) = files.remove(from) {
            files.insert(to.to_path_buf(), pcm);
        }
    });
}

/// The file at `path` is gone.
pub fn forget(path: &Path) {
    with(|files| files.remove(path));
}

/// Whether the file at `path` may be `pcm`'s: false only when it is known
/// to hold another recording. A file this run never wrote or read is
/// taken at its word.
#[must_use]
pub fn may_hold(path: &Path, pcm: &Arc<SamplePcm>) -> bool {
    with(|files| files.get(path).is_none_or(|held| Weak::ptr_eq(held, &Arc::downgrade(pcm))))
}

/// Every file known to hold `pcm` that is still there — a take whose own
/// path lost its file (moved by a save, say) is found by its sound.
#[must_use]
pub fn of(pcm: &Arc<SamplePcm>) -> Vec<PathBuf> {
    let mine = Arc::downgrade(pcm);
    with(|files| {
        files.iter().filter(|(_, held)| Weak::ptr_eq(held, &mine)).map(|(path, _)| path.clone()).collect::<Vec<_>>()
    })
    .into_iter()
    .filter(|path| path.is_file())
    .collect()
}

/// Whether a recording still held anywhere in memory names the file at
/// `path` — one a sweep must leave and a new take must not be given.
#[must_use]
pub fn in_use(path: &Path) -> bool {
    with(|files| files.get(path).is_some_and(|held| held.strong_count() > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm() -> Arc<SamplePcm> {
        Arc::new(SamplePcm { data: vec![0.0; 4], channels: 1, sample_rate: 48_000.0 })
    }

    #[test]
    fn a_file_knows_its_recording_while_it_is_held() {
        let path = std::env::temp_dir().join(format!("phosphor-files-{}/audio-1.wav", std::process::id()));
        let (a, b) = (pcm(), pcm());
        assert!(may_hold(&path, &a), "a file never seen was doubted");
        note(&path, &a);
        assert!(may_hold(&path, &a) && !may_hold(&path, &b));
        assert!(in_use(&path));
        let moved_to = path.with_file_name("audio-2.wav");
        moved(&path, &moved_to);
        assert!(!in_use(&path) && in_use(&moved_to));
        drop(a);
        assert!(!in_use(&moved_to), "a recording nothing holds kept its name");
        assert!(!may_hold(&moved_to, &b), "a freed recording's file passed for another's");
        forget(&moved_to);
        assert!(may_hold(&moved_to, &b));
    }
}
