//! Where a recorded take lives on disk: `<session>.samples/` beside the
//! session file.
//!
//! A wav layer is a reference to a file the player already owns, and the
//! session only has to remember its name. A take exists nowhere but in
//! memory until something writes it down, so a save that skipped this
//! would lose a performance — which is not a deferral, it is data loss.
//!
//! # The rules, and why each one
//!
//! * **Samples before the session.** A session naming a wav that is not
//!   there is a red pad and a puzzled player; an orphan wav beside a
//!   session that does not mention it is a file nobody notices. Write the
//!   audio first and the worst crash leaves the harmless one.
//! * **Relative paths.** The stored path is relative to the session's own
//!   directory, so a project folder copied to another machine — or to
//!   another disk — opens with its takes intact.
//! * **Written once.** A take already sitting in the sidecar keeps its
//!   file: saving a session with forty takes in it must not rewrite forty
//!   WAVs every time. And once per *recording*, not per layer: the slices
//!   of a chopped take share one buffer and so share one file. "Already there" is checked against the file the path
//!   names, so a *Save As* to a new name writes fresh copies into the new
//!   sidecar rather than pointing at the old one.
//! * **32-bit float.** The take was rendered in float and is going back
//!   into a float engine; anything else is a conversion nobody asked for.
//!   An audio track's recording is the exception: it came in through a
//!   converter at 24 bits or fewer, and 24 bits keeps all of it.
//! * **One sidecar, one sweep.** A sampler's takes and an audio track's
//!   recordings share the folder, so the sweep is told about both — a
//!   sweep that only knew the pads would delete every recording.
//! * **Swept after, never during.** A save deletes the files in *this*
//!   session's sidecar that no layer names any more, and only the ones whose
//!   names this module could have written. A wav the player put in the
//!   folder themselves is not ours to delete, and neither is anything
//!   outside it. See [`prune_takes`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_plugin::sample::SamplePcm;

use super::{LayerAddr, SamplerState, NUM_PADS};

/// The directory a session's takes live in: the session file's name
/// without its extension, plus `.samples`, in the same directory. Beside
/// the session rather than inside a shared folder so that deleting a
/// project takes its recordings with it.
#[must_use]
pub fn sidecar_dir(session: &Path) -> PathBuf {
    let stem = session.file_stem().unwrap_or(session.as_os_str());
    let mut name = stem.to_os_string();
    name.push(".samples");
    match session.parent() {
        Some(parent) => parent.join(name),
        None => PathBuf::from(name),
    }
}

/// A session's sidecar, as the paths it stores name it.
struct Home {
    /// The folder on the disk.
    dir: PathBuf,
    /// The session's own folder, which stored paths are relative to.
    base: PathBuf,
    /// What a stored path in the sidecar starts with: the sidecar's name,
    /// relative to the session.
    home: PathBuf,
}

impl Home {
    fn of(session: &Path) -> Self {
        Self {
            dir: sidecar_dir(session),
            base: session.parent().unwrap_or_else(|| Path::new("")).to_path_buf(),
            home: sidecar_dir(Path::new(session.file_name().unwrap_or_default())),
        }
    }

    /// Whether `path` already names a file written *for this session*. A
    /// project carries its own recordings: a session saved under a new
    /// name gets its own copies rather than a reference into the old
    /// session's folder, which would break the moment either one was
    /// deleted.
    fn holds(&self, path: &Path) -> bool {
        path.parent() == Some(self.home.as_path()) && self.base.join(path).exists()
    }

    /// The stored path of `file` in the sidecar.
    fn stored(&self, file: &Path) -> PathBuf {
        self.home.join(file)
    }
}

/// The path to store for a recording at `path`, written beside the session
/// at `session` (if there is one): relative to the session when it is in
/// the session's sidecar, the path itself otherwise.
#[must_use]
pub fn stored_path(session: Option<&Path>, path: &Path) -> PathBuf {
    let Some(session) = session else { return path.to_path_buf() };
    let home = Home::of(session);
    match (path.parent(), path.file_name()) {
        (Some(dir), Some(file)) if dir == home.dir => home.stored(Path::new(file)),
        _ => path.to_path_buf(),
    }
}

/// Put every audio track recording in this session's sidecar, and give
/// each take the path that names it. Returns how many files were added;
/// `Err` is a status-bar sentence.
///
/// A take is known by its sound, not its name (see
/// [`crate::audio_track::files`]): a file in the sidecar that holds another
/// recording under this take's name is not this take's, and a take whose
/// name lost its file is found wherever its sound already is. One that is
/// not in the sidecar yet is *moved* there from `scratch` — where
/// recordings wait for a song's first save — copied from anywhere else (a
/// song saved under a new name keeps the old one whole), and encoded only
/// when it is on no disk at all: a take the disk refused while it was
/// being recorded. Once per recording, however many takes share it.
///
/// `left` is the song a Save As is leaving, when it is one: a recording or
/// an import made into that song's sidecar since it was last saved is
/// named by nothing there — not its file, not a version — and is moved
/// along rather than copied, so the old song's folder is left as its file
/// knows it. Anything the old song names is copied, and stays.
pub fn write_recordings<'a>(
    session: &Path,
    scratch: &Path,
    left: Option<&Path>,
    clips: impl IntoIterator<Item = &'a mut crate::state::AudioClip>,
) -> Result<usize, String> {
    use crate::audio_track::files;
    let home = Home::of(session);
    let unclaimed = left.filter(|song| *song != session).map(crate::versions::audio::unclaimed_beside);
    let movable = |at: &Path| at.starts_with(scratch) || unclaimed.as_ref().is_some_and(|free| free(at));
    let mut file_of: HashMap<*const SamplePcm, PathBuf> = HashMap::new();
    let mut written = 0usize;
    for take in clips.into_iter().flat_map(|c| c.takes.iter_mut()) {
        let Some(pcm) = take.pcm.clone() else { continue };
        let key = Arc::as_ptr(&pcm);
        if let Some(path) = file_of.get(&key) {
            take.path = path.clone();
            continue;
        }
        let named = Some(home.base.join(&take.path))
            .filter(|at| !take.path.as_os_str().is_empty() && at.is_file() && files::may_hold(at, &pcm));
        let mut found = named.into_iter().chain(files::of(&pcm));
        let home_copy = found.clone().find(|at| at.parent() == Some(home.dir.as_path()));
        let target = if let Some(at) = home_copy {
            at
        } else {
            std::fs::create_dir_all(&home.dir).map_err(|e| format!("{}: {e}", home.dir.display()))?;
            let target = crate::audio_track::recorder::free_name(&home.dir);
            match found.next() {
                Some(at) if movable(&at) => move_file(&at, &target)?,
                Some(at) => copy_file(&at, &target)?,
                None => write_wav(&target, &pcm, crate::audio_file::Depth::Int24)?,
            }
            files::note(&target, &pcm);
            written += 1;
            target
        };
        take.path = stored_path(Some(session), &target);
        file_of.insert(key, take.path.clone());
    }
    Ok(written)
}

/// Move a finished file: a rename on the same disk, a copy and a delete
/// across two. The files registry follows it, so a recording is still
/// found by its sound where it went. Shared with an untitled song's first
/// save (`crate::versions::audio::adopt`).
pub(crate) fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_err() {
        copy_file(from, to)?;
        let _ = std::fs::remove_file(from);
    }
    crate::audio_track::files::moved(from, to);
    Ok(())
}

/// Copy a finished file, whole or not at all — through a `.part` like every
/// file written here.
fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    crate::audio_file::copy_whole(from, to, &mut |_| true).map(drop).map_err(|e| format!("{}: {e}", to.display()))
}

/// Write every take that has no file yet, and give each one its path.
///
/// Returns how many were written. `Err` is a status-bar sentence: the
/// caller must not go on to write the session, because the session would
/// name audio that is not there.
pub fn write_takes(session: &Path, state: &mut SamplerState) -> Result<usize, String> {
    let takes: Vec<LayerAddr> = state.takes().collect();
    if takes.is_empty() {
        return Ok(0);
    }
    let place = Home::of(session);
    // In the sidecar under this layer's name, and holding this layer's
    // sound: a file swept and its name given to a later take is not this
    // take's file, however it is named (see `crate::audio_track::files`).
    let already = |path: &Path, pcm: &Arc<SamplePcm>| {
        place.holds(path) && crate::audio_track::files::may_hold(&place.base.join(path), pcm)
    };
    let dir = &place.dir;

    // One file per recording, not per layer. A take chopped across thirty
    // keys is thirty layers holding one buffer, and writing each of them
    // out would put thirty copies on disk — and bring thirty back on the
    // next open, since each would name a different file. The files already
    // written are gathered first, so a new slice of a saved take is handed
    // the file its siblings name instead of a fresh one.
    let mut file_of: HashMap<*const SamplePcm, PathBuf> = HashMap::new();
    for &addr in &takes {
        if let Some(layer) = state.layer_at(addr) {
            if let Some(pcm) = layer.pcm.as_ref().filter(|pcm| already(&layer.path, pcm)) {
                file_of.entry(Arc::as_ptr(pcm)).or_insert_with(|| layer.path.clone());
            }
        }
    }

    let mut written = 0usize;
    let mut created = false;

    for addr in takes {
        let Some(layer) = state.layer_at(addr) else { continue };
        let Some(pcm) = layer.pcm.clone() else {
            // A take whose audio is gone is a take that was loaded from a
            // sidecar that has since been deleted. It keeps its seat and
            // its path; there is nothing to write.
            continue;
        };
        if already(&layer.path, &pcm) {
            continue;
        }
        let key = Arc::as_ptr(&pcm);
        if let Some(path) = file_of.get(&key).cloned() {
            if let Some(layer) = state.layer_at_mut(addr) {
                layer.path = path;
            }
            continue;
        }
        if !created {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?;
            created = true;
        }
        // A zone's take is named for the zone's first key, which is a key
        // a pad might also have recorded one on — so the collision counter
        // settles it, exactly as it does for two takes on one pad.
        let file = free_name(dir, &state.addr_label(addr), addr.layer() + 1);
        write_wav(&dir.join(&file), &pcm, crate::audio_file::Depth::Float32)?;
        crate::audio_track::files::note(&dir.join(&file), &pcm);
        // Relative to the session, which is the whole point: the project
        // is a directory that can be moved.
        let path = place.stored(&file);
        if let Some(layer) = state.layer_at_mut(addr) {
            layer.path = path.clone();
        }
        file_of.insert(key, path);
        written += 1;
    }
    Ok(written)
}

/// Delete the takes in this session's sidecar that no layer names any more.
///
/// Returns how many went. Call it *after* [`write_takes`], so the files that
/// were just written are already named by the kit.
///
/// Three conditions, all of them required, because this is the one place in
/// the sampler that removes a file a player might want:
///
/// 1. the file is inside **this** session's own sidecar directory;
/// 2. its name is one [`free_name`] could have produced — a key on the bed,
///    the take's place in the stack, and an optional collision number;
/// 3. no layer or zone in the kit points at it.
///
/// A wav the player dropped into the folder by hand fails the second, and
/// anything outside the folder fails the first. Failures to delete are
/// ignored: an orphan beside a session is a file nobody notices, and a save
/// that refused because a file was locked would be much worse.
///
/// Undo is safe across this. A take removed from a pad and then saved has
/// its file swept, but the undo step still holds the audio — so `u` brings
/// the layer back sounding, and the next save writes the file again because
/// the path it names is no longer there.
/// `kits` is **every** sampler in the session, not one of them: one sidecar
/// serves the whole project, so pruning against a single track would sweep
/// away the takes belonging to the track beside it. `recordings` is every
/// audio track take's path, for the same reason. A recording no clip names
/// but something still holds — an undo step, a clipboard — keeps its file
/// too: undo would otherwise bring back a take whose name the next
/// recording had been given. And so does a file any of the song's saved
/// versions names.
pub fn prune_takes<'a>(
    session: &Path,
    kits: impl IntoIterator<Item = &'a SamplerState>,
    recordings: impl IntoIterator<Item = &'a Path>,
) -> usize {
    let Home { dir, home, .. } = Home::of(session);
    // A kept version of the song shares its audio rather than copying it,
    // so what any of them names is kept as surely as what the song names.
    let versions = crate::versions::audio::named_by(session);
    // What the project still names inside this sidecar, by file name.
    // Compared by name rather than by path because the stored path is
    // relative to the session and this walk is absolute.
    let named = |path: &Path| {
        (path.parent() == Some(home.as_path())).then(|| path.file_name().map(std::ffi::OsStr::to_os_string)).flatten()
    };
    let mut kept: Vec<std::ffi::OsString> = kits
        .into_iter()
        .flat_map(SamplerState::all_layers)
        .map(|l| l.path.as_path())
        .chain(recordings)
        .filter_map(named)
        .collect();
    kept.extend(versions.iter().filter_map(|path| named(path)));
    sweep(&dir, &kept, is_take_name, true)
}

/// Delete every take in the sidecar of `owner` — a kit being deleted, whose
/// sounds go with it even while a track still holds them: the track keeps
/// its own copy in memory, and its song writes its own file. Answers how
/// many went.
pub fn delete_takes(owner: &Path) -> usize {
    sweep(&sidecar_dir(owner), &[], is_take_name, false)
}

/// The files in `dir` that `ours` says this module could have written and
/// `kept` does not name, deleted. Never a directory, never a file named
/// otherwise: what the player put there is not ours to touch. With
/// `spare_held`, never a file whose sound is still held in memory either.
/// Shared by the takes and the frozen tracks' audio (`crate::freeze`).
pub(crate) fn sweep(dir: &Path, kept: &[std::ffi::OsString], ours: impl Fn(&str) -> bool, spare_held: bool) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if kept.contains(&name) {
            continue;
        }
        let Some(name) = name.to_str() else { continue };
        if !ours(name) {
            continue;
        }
        // A directory that happens to be named like one of ours is not, and
        // a recording still held somewhere — an undo step, a clipboard —
        // keeps its file.
        let path = entry.path();
        if !path.is_file() || (spare_held && crate::audio_track::files::in_use(&path)) {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            crate::audio_track::files::forget(&path);
            removed += 1;
        }
    }
    removed
}

/// Whether a file name is one [`free_name`] could have written.
///
/// Matched from the front against every label the bed has, rather than
/// parsed from the back: the key's name is the one part of the file name
/// this module does not choose, so it is compared whole rather than guessed
/// at. Eighty-eight string comparisons, once per save.
fn is_take_name(name: &str) -> bool {
    let numbered = |stem: &str, word: &str| {
        stem.strip_prefix(word)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    };
    // The song's copy of an imported file, `import-<n>.wav` — and the
    // `.part` of one whose import stopped with the program: a copy of a
    // file the player still has, never the only one, so a half of it
    // left by a crash is ours to clear. A recording's `.part` is not
    // matched: a take a crash cut short may be the only one there is.
    let import = crate::audio_track::import::NAME;
    if let Some(stem) = name.strip_suffix(".wav.part").or_else(|| name.strip_suffix(".wav")) {
        if numbered(stem, import) {
            return true;
        }
    }
    let Some(stem) = name.strip_suffix(".wav") else { return false };
    // An audio track's recording: `audio-<n>`.
    let recording = numbered(stem, crate::audio_track::recorder::NAME);
    recording || (0..NUM_PADS).any(|pad| {
        let label = SamplerState::pad_label(pad).replace('#', "s");
        stem.strip_prefix(&label)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|numbers| {
                let parts: Vec<&str> = numbers.split('-').collect();
                // `<take>` or `<take>-<collision>`, and nothing else.
                (1..=2).contains(&parts.len())
                    && parts
                        .iter()
                        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
            })
    })
}

/// A name inside `dir` that is not taken. The pad and the take's place in
/// its stack name the file, so a sidecar is readable from the outside; a
/// numeric suffix settles the collision when a pad is recorded, cleared
/// and recorded again into a directory that kept the first file.
fn free_name(dir: &Path, pad: &str, take: usize) -> PathBuf {
    // '#' is legal everywhere this runs, but a sharp in a filename reads
    // badly in a shell and in a URL; the keyboard's own 's' is what a
    // sample library would call it.
    free_file(dir, &format!("{}-{take}", pad.replace('#', "s")))
}

/// `<stem>.wav` in `dir`, or `<stem>-2.wav` and on when that is taken.
/// Shared with the frozen tracks' audio (`crate::freeze`).
pub(crate) fn free_file(dir: &Path, stem: &str) -> PathBuf {
    let mut name = format!("{stem}.wav");
    let mut n = 2;
    // Nor a name a sound still held in memory names: undo would bring it
    // back pointing at this one's. Nor one a saved version names.
    let versions = crate::versions::audio::named_beside(dir);
    let taken = |at: &Path| at.exists() || crate::audio_track::files::in_use(at) || versions.iter().any(|v| v == at);
    while taken(&dir.join(&name)) {
        name = format!("{stem}-{n}.wav");
        n += 1;
        if n > 999 {
            break;
        }
    }
    PathBuf::from(name)
}

/// Write PCM as a WAV of `depth`, whole or not there. Shared with the
/// frozen tracks' audio (`crate::freeze`).
pub(crate) fn write_wav(path: &Path, pcm: &SamplePcm, depth: crate::audio_file::Depth) -> Result<(), String> {
    // Whole or not there, so a save that fails half way leaves no truncated
    // take behind for the next open to trip on.
    crate::audio_file::write_pcm(path, pcm, depth, &mut |_| true).map(drop).map_err(|e| format!("{}: {e}", path.display()))
}

/// Where to look for a layer's audio when a session is opened.
///
/// The session's own directory first — that is where a take lives and
/// where a project's own samples folder would be — and then the usual
/// chain, so a bare `kick` still finds `<app dir>/samples/kick.wav`.
#[must_use]
pub fn find_layer_file(session_dir: &Path, stored: &Path) -> PathBuf {
    if !stored.is_absolute() {
        let beside = session_dir.join(stored);
        if beside.exists() {
            return beside;
        }
    }
    crate::paths::find_sample(stored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::render::RenderedTake;
    use std::sync::Arc;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("phosphor-sidecar-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn take(frames: usize) -> RenderedTake {
        let pcm = Arc::new(SamplePcm {
            data: (0..frames * 2).map(|i| (i % 7) as f32 * 0.1 - 0.3).collect(),
            channels: 2,
            sample_rate: 44_100.0,
        });
        RenderedTake {
            start_frame: 0,
            end_frame: pcm.frames(),
            peak: 0.3,
            root: None,
            pcm,
        }
    }

    #[test]
    fn the_sidecar_sits_beside_the_session_under_its_own_name() {
        assert_eq!(
            sidecar_dir(Path::new("/songs/neon.phos")),
            PathBuf::from("/songs/neon.samples"),
        );
        assert_eq!(sidecar_dir(Path::new("neon.phos")), PathBuf::from("neon.samples"));
    }

    /// A pad's take, cleared and swept by a save, then a new take on the
    /// same pad, then undo twice and a save: the first take keeps its own
    /// file and sound — the new one was not given its name, and the save
    /// does not take the new one's file for it.
    #[test]
    fn a_take_brought_back_by_undo_keeps_its_own_file() {
        let dir = scratch("undo-take");
        let session = dir.join("kit.phos");
        let pad = SamplerState::pad_of_note(60).unwrap();
        let mut state = SamplerState::new();
        state.add_take_layer(pad, &take(100)).unwrap();
        write_takes(&session, &mut state).unwrap();
        // The undo history keeps the pad as it was; the pad is cleared and
        // the song saved, which sweeps what no layer names.
        let before_clear = state.clone();
        state.pads[pad].layers.clear();
        write_takes(&session, &mut state).unwrap();
        prune_takes(&session, [&state], std::iter::empty());
        // A new take on the same pad, saved.
        state.add_take_layer(pad, &take(300)).unwrap();
        write_takes(&session, &mut state).unwrap();
        let second = state.pads[pad].layers[0].path.clone();
        // Undo twice: the first take is back, and saved.
        let mut state = before_clear;
        write_takes(&session, &mut state).unwrap();
        let first = state.pads[pad].layers[0].path.clone();
        assert_ne!(first, second, "two takes share one file");
        let back = crate::sampler::wav::load_wav(&dir.join(&first)).unwrap();
        assert_eq!(back.frames(), 100, "the first take's file holds another sound");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_take_is_written_once_and_named_relatively() {
        let dir = scratch("write");
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        let pad = SamplerState::pad_of_note(60).unwrap();
        state.add_take_layer(pad, &take(100)).unwrap();

        assert_eq!(write_takes(&session, &mut state).unwrap(), 1);
        let stored = state.pads[pad].layers[0].path.clone();
        assert_eq!(stored, PathBuf::from("kit.samples/C4-1.wav"));
        assert!(dir.join(&stored).exists(), "the sidecar wav was not written");
        assert!(!stored.is_absolute(), "the session would name a machine, not a project");

        // A second save writes nothing and keeps the path.
        assert_eq!(write_takes(&session, &mut state).unwrap(), 0);
        assert_eq!(state.pads[pad].layers[0].path, stored);

        // ...but a save under another name writes the take into its own
        // sidecar rather than pointing at the first session's.
        let other = dir.join("kit2.phos");
        assert_eq!(write_takes(&other, &mut state).unwrap(), 1);
        assert_eq!(
            state.pads[pad].layers[0].path,
            PathBuf::from("kit2.samples/C4-1.wav"),
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

/// A chopped take: one buffer on many layers is one file on disk, and a
    /// slice added after the save joins the file its siblings name.
    #[test]
    fn slices_of_one_take_share_one_file() {
        let dir = scratch("slices");
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        let recorded = take(300);
        for pad in 0..3 {
            state.add_take_layer(pad, &recorded).unwrap();
        }
        assert_eq!(write_takes(&session, &mut state).unwrap(), 1, "each slice wrote its own copy");
        let first = state.pads[0].layers[0].path.clone();
        assert!((0..3).all(|p| state.pads[p].layers[0].path == first));
        assert_eq!(std::fs::read_dir(sidecar_dir(&session)).unwrap().count(), 1);

        // One more slice, cut after the save: no new file.
        state.add_take_layer(3, &recorded).unwrap();
        assert_eq!(write_takes(&session, &mut state).unwrap(), 0);
        assert_eq!(state.pads[3].layers[0].path, first);

        // A different recording is still its own file.
        state.add_take_layer(4, &take(50)).unwrap();
        assert_eq!(write_takes(&session, &mut state).unwrap(), 1);
        assert_ne!(state.pads[4].layers[0].path, first);

        // Save As: the whole set moves as one file too.
        let other = dir.join("kit2.phos");
        assert_eq!(write_takes(&other, &mut state).unwrap(), 2);
        let moved = state.pads[0].layers[0].path.clone();
        assert!(moved.starts_with("kit2.samples"));
        assert!((0..4).all(|p| state.pads[p].layers[0].path == moved));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_written_take_reads_back_as_the_same_audio() {
        let dir = scratch("roundtrip");
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        let pad = 0;
        let source = take(64);
        state.add_take_layer(pad, &source).unwrap();
        write_takes(&session, &mut state).unwrap();

        let path = find_layer_file(&dir, &state.pads[pad].layers[0].path);
        let back = super::super::wav::load_wav(&path).unwrap();
        assert_eq!(back.channels, 2);
        assert_eq!(back.sample_rate, 44_100.0);
        assert_eq!(back.data, source.pcm.data, "the take changed on the way to disk");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_collision_takes_the_next_number() {
        let dir = scratch("collide");
        std::fs::create_dir_all(dir.join("kit.samples")).unwrap();
        std::fs::write(dir.join("kit.samples/C4-1.wav"), b"not mine").unwrap();
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        let pad = SamplerState::pad_of_note(60).unwrap();
        state.add_take_layer(pad, &take(10)).unwrap();
        write_takes(&session, &mut state).unwrap();
        assert_eq!(
            state.pads[pad].layers[0].path,
            PathBuf::from("kit.samples/C4-1-2.wav"),
            "the take overwrote a file that was already there",
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sharp_in_a_pad_name_does_not_reach_the_filesystem() {
        let dir = scratch("sharp");
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        let pad = SamplerState::pad_of_note(61).unwrap(); // C#4
        state.add_take_layer(pad, &take(10)).unwrap();
        write_takes(&session, &mut state).unwrap();
        assert_eq!(
            state.pads[pad].layers[0].path,
            PathBuf::from("kit.samples/Cs4-1.wav"),
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A take recorded into a zone is a performance that exists nowhere
    /// else either: it is written out like any other, named for the zone's
    /// first key, and a pad's take on that same key does not overwrite it.
    #[test]
    fn a_zones_take_is_written_out_too() {
        let dir = scratch("zone-take");
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        state.mode = crate::sampler::MapMode::Keys;
        let lo = SamplerState::pad_of_note(60).unwrap();
        let mut pad = crate::sampler::PadState::empty(60);
        pad.add_take(&take(50), "zone").unwrap();
        state.zones.push(crate::sampler::Zone::new(lo, lo + 11, pad));
        // ...and one on the pad under the same key, in the mode that is off.
        state.add_take_layer(lo, &take(50)).unwrap();

        assert_eq!(write_takes(&session, &mut state).unwrap(), 2);
        let zone_path = state.zones[0].pad.layers[0].path.clone();
        let pad_path = state.pads[lo].layers[0].path.clone();
        assert_ne!(zone_path, pad_path, "the two takes share one file");
        assert!(dir.join(&zone_path).exists(), "the zone's take was not written");
        assert!(dir.join(&pad_path).exists(), "the pad's take was not written");

        // A second save writes neither of them again.
        assert_eq!(write_takes(&session, &mut state).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A save sweeps the takes the kit no longer names — and nothing else.
    ///
    /// The three things it must not touch are all in one test, because the
    /// whole risk of this feature is deleting a file somebody wanted: a wav
    /// the player put in the folder themselves, a take another kit in the
    /// same project still names, and anything at all outside the folder.
    #[test]
    fn a_save_sweeps_only_the_takes_nothing_names_any_more() {
        let dir = scratch("prune");
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        let pad = SamplerState::pad_of_note(60).unwrap();
        state.add_take_layer(pad, &take(50)).unwrap();
        state.add_take_layer(pad, &take(50)).unwrap();
        write_takes(&session, &mut state).unwrap();
        let kept = state.pads[pad].layers[0].path.clone();
        let doomed = state.pads[pad].layers[1].path.clone();
        assert!(dir.join(&kept).exists() && dir.join(&doomed).exists());

        // Things this must never touch: the player's own wav in the folder,
        // a wav outside it, and a take a second kit still names.
        let home = dir.join("kit.samples");
        std::fs::write(home.join("my-loop.wav"), b"mine").unwrap();
        std::fs::write(home.join("notes.txt"), b"mine").unwrap();
        std::fs::write(dir.join("C3-1.wav"), b"outside").unwrap();
        let mut other = SamplerState::new();
        other.add_take_layer(0, &take(20)).unwrap();
        write_takes(&session, &mut other).unwrap();
        let others = other.pads[0].layers[0].path.clone();

        // The second take comes off the pad, and the save sweeps its file.
        state.pads[pad].layers.remove(1);
        let swept = prune_takes(&session, [&state, &other], std::iter::empty());
        assert_eq!(swept, 1, "the sweep took more than the one orphan");
        assert!(!dir.join(&doomed).exists(), "the orphan survived");
        assert!(dir.join(&kept).exists(), "a take the kit names was swept");
        assert!(dir.join(&others).exists(), "another kit's take was swept");
        assert!(home.join("my-loop.wav").exists(), "the player's own wav was deleted");
        assert!(home.join("notes.txt").exists(), "a file that is not a wav was deleted");
        assert!(dir.join("C3-1.wav").exists(), "a file outside the sidecar was deleted");

        // And a second sweep with nothing to do does nothing.
        assert_eq!(prune_takes(&session, [&state, &other], std::iter::empty()), 0);
        // A session with no sidecar at all is not an error either.
        assert_eq!(prune_takes(&dir.join("never-saved.phos"), [&state], std::iter::empty()), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only the names this module writes are ours to delete — the bottom
    /// key of the bed and the top included.
    #[test]
    fn a_take_name_is_recognised_and_nothing_else_is() {
        for ours in ["C4-1.wav", "Cs4-2.wav", "C4-1-2.wav", "A0-1.wav", "A0-1-7.wav", "C8-3.wav", "audio-1.wav", "audio-12.wav"] {
            assert!(is_take_name(ours), "{ours} is a name this module writes");
        }
        for theirs in [
            "kick.wav",
            "C3.wav",
            "C4-.wav",
            "C4-1",
            "C4-x.wav",
            "H3-1.wav",
            "C4-1-2-3.wav",
            "G9-1.wav", // a MIDI note, but no key on the bed
            "my-loop.wav",
            "notes.txt",
            "audio.wav",
            "audio-.wav",
            "audio-x.wav",
            "",
        ] {
            assert!(!is_take_name(theirs), "{theirs} is not ours to delete");
        }
    }

    /// A kit of nothing but wav layers writes no sidecar at all — the
    /// directory is only made when there is something to put in it.
    #[test]
    fn a_kit_with_no_takes_makes_no_directory() {
        let dir = scratch("nothing");
        let session = dir.join("kit.phos");
        let mut state = SamplerState::new();
        state
            .add_wav_layer(
                0,
                PathBuf::from("kick.wav"),
                Arc::new(SamplePcm { data: vec![0.0; 8], channels: 1, sample_rate: 44_100.0 }),
            )
            .unwrap();
        assert_eq!(write_takes(&session, &mut state).unwrap(), 0);
        assert!(!sidecar_dir(&session).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn recording(path: PathBuf, value: f32) -> crate::state::AudioClip {
        crate::state::AudioClip::of_take(crate::state::AudioTake {
            path,
            pcm: Some(Arc::new(SamplePcm { data: vec![value; 64], channels: 1, sample_rate: 48_000.0 })),
            skip: 0,
        })
    }

    /// Recordings made before the first save are copied in once, 24-bit,
    /// and named relative to the session; and the one sweep for the whole
    /// sidecar keeps every recording the song names — a sweep told only
    /// about the pads would have deleted them all.
    #[test]
    fn recordings_are_written_once_and_the_sweep_keeps_the_ones_the_song_names() {
        let dir = scratch("recordings");
        let session = dir.join("song.phos");
        let scratch_dir = dir.join("scratch");
        let mut kept = recording(scratch_dir.join("audio-1.wav"), 0.25);
        let mut dropped = recording(scratch_dir.join("audio-2.wav"), -0.25);
        // The first is on disk in the scratch folder, the way the recorder
        // leaves it; the second never reached a disk.
        std::fs::create_dir_all(&scratch_dir).unwrap();
        write_wav(&kept.takes[0].path, kept.takes[0].pcm.as_ref().unwrap(), crate::audio_file::Depth::Int24).unwrap();
        crate::audio_track::files::note(&kept.takes[0].path, kept.takes[0].pcm.as_ref().unwrap());
        assert_eq!(write_recordings(&session, &scratch_dir, None, [&mut kept, &mut dropped]).unwrap(), 2);
        assert_eq!(kept.takes[0].path, PathBuf::from("song.samples/audio-1.wav"));
        assert_eq!(dropped.takes[0].path, PathBuf::from("song.samples/audio-2.wav"));
        assert!(!scratch_dir.join("audio-1.wav").exists(), "the scratch recording was copied, not moved");
        let spec = hound::WavReader::open(dir.join(&kept.takes[0].path)).unwrap().spec();
        assert_eq!(spec.bits_per_sample, 24);
        let again = write_recordings(&session, &scratch_dir, None, [&mut kept, &mut dropped]).unwrap();
        assert_eq!(again, 0, "a second save wrote again");

        // A sampler's own take in the same sidecar, and the pads' sweep.
        let mut kit = SamplerState::new();
        kit.add_take_layer(0, &take(20)).unwrap();
        write_takes(&session, &mut kit).unwrap();

        // The second recording is gone from the song, but something — an
        // undo step, say — still holds it: the sweep leaves its file.
        let orphan = dir.join(&dropped.takes[0].path);
        assert_eq!(prune_takes(&session, [&kit], [kept.takes[0].path.as_path()]), 0);
        assert!(orphan.exists(), "a recording still held was swept");
        // Let go of it everywhere, and the sweep takes its file and nothing
        // else.
        drop(dropped);
        let swept = prune_takes(&session, [&kit], [kept.takes[0].path.as_path()]);
        assert_eq!(swept, 1);
        assert!(dir.join(&kept.takes[0].path).exists(), "a recording the song names was swept");
        assert!(!orphan.exists(), "the orphan recording survived");
        assert!(dir.join(&kit.pads[0].layers[0].path).exists(), "the pad's take was swept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A save sweeps the half-written copy an import a crash stopped left
    /// behind — the player still has the file it came from — but never a
    /// recording's `.part`, which a crash may have left as the only take,
    /// and never the `.part` of a copy being written now.
    #[test]
    fn a_stale_import_part_is_swept_and_a_recordings_is_kept() {
        let dir = scratch("parts");
        let session = dir.join("song.phos");
        let home = sidecar_dir(&session);
        std::fs::create_dir_all(&home).unwrap();
        for name in ["import-2.wav.part", "audio-3.wav.part", "import-4.wav.part", "import-5.wav"] {
            std::fs::write(home.join(name), b"half").unwrap();
        }
        let writing = Arc::new(SamplePcm { data: Vec::new(), channels: 1, sample_rate: 1.0 });
        crate::audio_track::files::note(&home.join("import-4.wav.part"), &writing);
        let swept = prune_takes(&session, std::iter::empty(), [Path::new("song.samples/import-5.wav")]);
        assert_eq!(swept, 1);
        assert!(!home.join("import-2.wav.part").exists(), "a stale import's part stayed");
        assert!(home.join("audio-3.wav.part").exists(), "a recording's part was swept");
        assert!(home.join("import-4.wav.part").exists(), "a copy being written was swept");
        assert!(home.join("import-5.wav").exists(), "a copy the song names was swept");
        drop(writing);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
