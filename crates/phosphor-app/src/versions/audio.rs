//! The audio a version names, which it shares with the song and never
//! copies — and so which the song's own housekeeping has to leave alone.
//!
//! Three places would otherwise delete a file a version still names: the
//! save's sweep of the song's sidecar ([`named_by`], read by
//! `sampler::sidecar::prune_takes` and `freeze::write_and_sweep`), the
//! removal of an untitled song's waiting recordings at exit and at the next
//! launch ([`named_by_untitled`], read by `audio_track::scratch`), and the
//! first save of an untitled song, which moves those recordings into the
//! song's sidecar and so has to tell its versions where they went
//! ([`adopt`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::session::SessionFile;

/// Every audio path a session file names, to read or to rewrite: each
/// sampler's and each user kit's sounds, each audio clip's takes, and each
/// frozen track's audio.
pub fn paths_mut(file: &mut SessionFile) -> Vec<&mut String> {
    let mut paths = Vec::new();
    for track in &mut file.tracks {
        let samplers = track.sampler.iter_mut().chain(track.kit.iter_mut().map(|kit| &mut kit.sampler));
        for sampler in samplers {
            let pads = sampler.pads.iter_mut().chain(sampler.zones.iter_mut().map(|zone| &mut zone.pad));
            for pad in pads {
                paths.extend(pad.layers.iter_mut().map(|layer| &mut layer.path));
            }
        }
        let takes = track.clips.iter_mut().filter_map(|clip| clip.audio.as_mut()).flat_map(|audio| audio.takes.iter_mut());
        paths.extend(takes.map(|take| &mut take.path));
        paths.extend(track.frozen.as_mut());
    }
    paths
}

/// What each version file names, read once a run. A version is never
/// written twice under one name, so its path and size are enough to know
/// it by — and a save, which asks about every kept version twice (the
/// sidecar's sweep and the frozen audio's), reads only the new ones.
static NAMED: Mutex<Option<Named>> = Mutex::new(None);

/// A version file, by path and size, to the paths it names.
type Named = HashMap<(PathBuf, u64), Vec<PathBuf>>;

/// Every path the versions in `folder` name, as they name them. A version
/// that will not read names nothing — and keeps its file.
fn named_in(folder: &Path) -> Vec<PathBuf> {
    super::list(folder).iter().flat_map(names_of).collect()
}

fn names_of(version: &super::Version) -> Vec<PathBuf> {
    let key = (version.path.clone(), version.bytes);
    if let Some(known) = NAMED.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).get(&key) {
        return known.clone();
    }
    let names: Vec<PathBuf> = crate::session::load(&version.path)
        .map(|mut file| paths_mut(&mut file).into_iter().map(|p| PathBuf::from(p.as_str())).collect())
        .unwrap_or_default();
    let names: Vec<PathBuf> = names.into_iter().filter(|path| !path.as_os_str().is_empty()).collect();
    NAMED.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(key, names.clone());
    names
}

/// Every file the kept versions of the song at `song` name, the way the
/// song stores its own paths — relative to its folder. Paths a version
/// took while a recording was waiting for a save are full ones, and are
/// made relative here, so the sweep can compare them by the same rule.
#[must_use]
pub fn named_by(song: &Path) -> Vec<PathBuf> {
    let base = crate::session_load::session_dir(song);
    named_in(&super::folder_of(song))
        .into_iter()
        .map(|path| match path.strip_prefix(&base) {
            Ok(inside) if path.is_absolute() => inside.to_path_buf(),
            _ => path,
        })
        .collect()
}

/// Whether a file is in the sidecar of the song at `song` and named by
/// nothing on disk there — not the song's own file, not one of its
/// versions: a recording or an import made since the song was last saved,
/// which a Save As to a new name may take along rather than copy. A song
/// whose file will not read claims everything, and nothing is taken.
#[must_use]
pub fn unclaimed_beside(song: &Path) -> impl Fn(&Path) -> bool {
    let sidecar = crate::sampler::sidecar::sidecar_dir(song);
    let base = crate::session_load::session_dir(song);
    let mut named: Option<Vec<PathBuf>> = crate::session::load(song)
        .ok()
        .map(|mut file| paths_mut(&mut file).into_iter().map(|p| base.join(p.as_str())).collect());
    if let Some(named) = named.as_mut() {
        named.extend(named_by(song).into_iter().map(|path| base.join(path)));
    }
    move |at: &Path| at.parent() == Some(sidecar.as_path()) && named.as_ref().is_some_and(|named| !named.iter().any(|n| n == at))
}

/// Every file the kept versions name of the song whose sidecar holds
/// `dir`, as whole paths: names a new recording, take or freeze must not
/// be given, or a version whose file went would come back playing another
/// sound. Nothing for a folder that is not in a song's sidecar.
#[must_use]
pub fn named_beside(dir: &Path) -> Vec<PathBuf> {
    let Some(samples) = dir.ancestors().find(|a| a.extension().is_some_and(|x| x == "samples")) else {
        return Vec::new();
    };
    let song = samples.with_extension("phos");
    let base = crate::session_load::session_dir(&song);
    named_by(&song).into_iter().map(|path| base.join(path)).collect()
}

/// Every file named by the versions of every untitled song in `root`, the
/// autosave folder: the recordings waiting for a first save that must not
/// be removed while a version can still be opened.
#[must_use]
pub fn named_by_untitled(root: &Path) -> Vec<PathBuf> {
    untitled_folders(root).iter().flat_map(|folder| named_in(folder)).filter(|p| p.is_absolute()).collect()
}

/// Every untitled song's folder in `root`.
pub(crate) fn untitled_folders(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(super::UNTITLED)))
        .collect()
}

/// An untitled song's first save, as `song`: its versions move from
/// `untitled` into the song's versions folder, which is answered. Every
/// recording they name that is still waiting in a run's scratch folder —
/// this run's, or a crashed one's a recovered version names — moves into
/// the song's sidecar first, and the versions are rewritten to name it
/// there, relative, as the song names its own. Run before the save writes
/// its own recordings, which then find the ones moved here by their sound
/// (`audio_track::files`).
///
/// A version that will not read moves as it is.
pub fn adopt(untitled: &Path, song: &Path) -> Result<PathBuf, String> {
    use crate::sampler::sidecar::move_file;
    let shown = |e: std::io::Error| format!("{}: {e}", untitled.display());
    let target = super::folder_of(song);
    std::fs::create_dir_all(&target).map_err(shown)?;
    let sidecar = crate::sampler::sidecar::sidecar_dir(song);
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for version in super::list(untitled) {
        let to = target.join(version.path.file_name().unwrap_or_default());
        let Ok(mut file) = crate::session::load(&version.path) else {
            move_file(&version.path, &to)?;
            continue;
        };
        let mut changed = false;
        for path in paths_mut(&mut file) {
            let from = PathBuf::from(path.as_str());
            if !crate::audio_track::scratch::holds(&from) {
                continue;
            }
            let at = if let Some((_, at)) = moved.iter().find(|(f, _)| *f == from) {
                at.clone()
            } else if from.is_file() {
                std::fs::create_dir_all(&sidecar).map_err(shown)?;
                let at = crate::audio_track::recorder::free_name(&sidecar);
                move_file(&from, &at)?;
                moved.push((from, at.clone()));
                at
            } else {
                continue;
            };
            let stored = crate::sampler::sidecar::stored_path(Some(song), &at);
            *path = crate::sampler::session::portable_path(&stored);
            changed = true;
        }
        if changed {
            crate::session::write(&to, &file).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&version.path);
        } else {
            move_file(&version.path, &to)?;
        }
    }
    let _ = std::fs::remove_dir(untitled);
    Ok(target)
}
