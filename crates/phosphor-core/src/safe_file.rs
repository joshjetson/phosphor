//! Writing a small file whole or not at all.
//!
//! Every file Phosphor keeps for the player — preferences, practice
//! progress, presets, MIDI maps, songs, the plugin scan — is written here.
//! The bytes go to a temporary file beside the target, are put on the disk,
//! and only then take the target's name with one rename. A crash, a power
//! cut or a full disk at any moment leaves either the old file or the new
//! one, never half of either. A plain `fs::write` truncates the old file
//! first, and one bad moment there used to cost the player every setting.
//!
//! The new file keeps the old one's permissions, and a target that is a
//! link is written where the link points, so the link stays a link.
//!
//! It lives in this crate because it is the lowest one that both the plugin
//! host and the application depend on, so there is one way of doing it.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// Write `bytes` to `path`, replacing what was there only once all of them
/// are on the disk. The folder is made if it is missing. On an error the
/// old file is untouched and no temporary file is left behind.
///
/// # Errors
///
/// The file system's: the folder cannot be made or written, the disk is
/// full, or the rename was refused.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_with(path, |file| file.write_all(bytes))
}

/// [`write`], with the bytes put down by `fill`: the seam the tests use to
/// fail halfway through.
fn write_with(path: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let path = &real_target(path);
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(folder) = folder {
        std::fs::create_dir_all(folder)?;
    }
    let old = std::fs::metadata(path).ok();
    // A file made read-only is not replaced, as a plain write would not
    // replace it: the rename would, quietly.
    if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{} is read-only", path.display())));
    }
    if let Some(folder) = folder {
        sweep_once(folder);
    }
    let (temp, mut file) = create_temp(path)?;
    let written = (|| {
        fill(&mut file)?;
        // On the disk before the rename: otherwise a power cut could keep
        // the new name and lose the bytes, a whole-looking empty file.
        file.sync_all()?;
        drop(file);
        // The old file's permissions, not the umask's: a file the player
        // made private stays private.
        if let Some(old) = &old {
            std::fs::set_permissions(&temp, old.permissions())?;
        }
        rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
        return written;
    }
    if let Some(folder) = folder {
        sync_folder(folder);
    }
    Ok(())
}

/// Where a write to `path` should land: the file a link points at, so the
/// rename replaces that file and leaves the link in place.
fn real_target(path: &Path) -> PathBuf {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    if !is_link {
        return path.to_path_buf();
    }
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        // A link to a file not made yet: where it would be.
        match std::fs::read_link(path) {
            Ok(to) => path.parent().map_or(to.clone(), |folder| folder.join(to)),
            Err(_) => path.to_path_buf(),
        }
    })
}

/// A temporary file of this write's own, made fresh: `create_new`, so two
/// writers never share one and a leftover from a crash is never written
/// into — its name is passed over for the next.
fn create_temp(path: &Path) -> io::Result<(PathBuf, File)> {
    let mut tries = 0;
    loop {
        let temp = temp_name(path, std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        match File::options().write(true).create_new(true).open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 64 => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

/// The `<n>` of this process's next temporary file.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// `config.json` → `config.json.<process>-<n>.part`, in the target's own
/// folder, so the rename never crosses disks.
fn temp_name(path: &Path, process: u32, n: u64) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{process}-{n}.part"));
    PathBuf::from(name)
}

/// Whether `name` is one [`temp_name`] makes: `<file>.<digits>-<digits>.part`.
fn is_temp(name: &str) -> bool {
    let Some(rest) = name.strip_suffix(".part") else { return false };
    let Some((file, tail)) = rest.rsplit_once('.') else { return false };
    let Some((process, n)) = tail.split_once('-') else { return false };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    !file.is_empty() && digits(process) && digits(n)
}

/// How old a temporary file must be before it is taken for a crash's
/// leftover rather than another writer's work in progress.
const STALE: Duration = Duration::from_secs(60 * 60);

/// Take away temporary files a crashed run left in `folder` — only ones
/// named as [`temp_name`] names them, and only old ones. Once a run for
/// each folder, so a write costs no folder listing after the first.
fn sweep_once(folder: &Path) {
    static SWEPT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    {
        let mut swept = SWEPT.lock().unwrap_or_else(PoisonError::into_inner);
        if swept.iter().any(|p| p == folder) {
            return;
        }
        swept.push(folder.to_path_buf());
    }
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let named = entry.file_name().to_str().is_some_and(is_temp);
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > STALE));
        if named && old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The rename over the target. On Windows a virus scanner or the indexer
/// can hold the file for a moment, so a refusal is tried again a few times
/// over about a tenth of a second before it is the answer.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied && tries < 5 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

/// Put a folder's new names on the disk after renames into it. Where the
/// platform has no such thing, nothing to do.
pub fn sync_folder(dir: &Path) {
    #[cfg(unix)]
    if let Ok(folder) = File::open(dir) {
        let _ = folder.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Hold `<path>.lock` for as long as the answer lives: an advisory lock,
/// so two Phosphors that read a file, change it and write it back take
/// turns instead of one writing over what the other wrote in between.
/// The lock file is empty and never the player's data; it stays beside
/// the file, and the lock goes with the answer (or the process).
///
/// # Errors
///
/// The file system's: the folder cannot be made, or the lock file cannot
/// be opened or locked.
pub fn lock_beside(path: &Path) -> io::Result<File> {
    let mut name = path.as_os_str().to_os_string();
    name.push(".lock");
    let lock = PathBuf::from(name);
    if let Some(folder) = lock.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder)?;
    }
    let file = File::options().create(true).truncate(false).write(true).open(&lock)?;
    file.lock()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two holders take turns: the second waits until the first is let go.
    #[test]
    fn a_lock_beside_waits_for_the_one_before() {
        let dir = scratch("lock");
        let path = dir.join("dream.json");
        let first = lock_beside(&path).unwrap();
        let waited = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = waited.clone();
        let path2 = path.clone();
        let other = std::thread::spawn(move || {
            let _held = lock_beside(&path2).unwrap();
            flag.load(Ordering::SeqCst)
        });
        std::thread::sleep(Duration::from_millis(100));
        waited.store(true, Ordering::SeqCst);
        drop(first);
        assert!(other.join().unwrap(), "the second holder did not wait for the first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-safe-file-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".part"))
            .collect()
    }

    #[test]
    fn a_write_replaces_the_file_and_leaves_nothing_beside_it() {
        let dir = scratch("replace");
        let path = dir.join("deeper").join("config.json");
        write(&path, b"first").unwrap();
        write(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert!(leftovers(&dir.join("deeper")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_write_that_fails_halfway_leaves_the_old_file_whole() {
        let dir = scratch("halfway");
        let path = dir.join("config.json");
        write(&path, b"{\"theme\": 3}").unwrap();
        let failed = write_with(&path, |file| {
            file.write_all(b"{\"the")?;
            Err(io::Error::other("the disk is full"))
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"theme\": 3}");
        assert!(leftovers(&dir).is_empty(), "the temporary file was left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_written_leaves_the_old_file_whole() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("locked");
        let path = dir.join("config.json");
        write(&path, b"kept").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root writes anyway; there is nothing to show then.
        let refused = std::fs::write(dir.join("probe"), b"x").is_err();
        let result = write(&path, b"lost");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        if refused {
            assert!(result.is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"kept");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_threads_writing_at_once_leave_one_whole_file() {
        let dir = scratch("threads");
        let path = dir.join("config.json");
        let a = vec![b'a'; 64 * 1024];
        let b = vec![b'b'; 64 * 1024];
        std::thread::scope(|s| {
            for bytes in [&a, &b] {
                let path = &path;
                s.spawn(move || {
                    for _ in 0..50 {
                        write(path, bytes).unwrap();
                    }
                });
            }
        });
        let got = std::fs::read(&path).unwrap();
        assert!(got == a || got == b, "the file is a mix of two writes");
        assert!(leftovers(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link_and_the_mode_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("link");
        let real = dir.join("real.json");
        let link = dir.join("config.json");
        std::fs::write(&real, b"old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write(&link, b"new").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link became a file");
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_leftover_temporary_file_is_passed_over_and_an_old_one_swept() {
        let dir = scratch("leftover");
        let path = dir.join("config.json");
        // What this process will try next, there already: passed over.
        let first = NEXT.load(Ordering::Relaxed);
        let next = temp_name(&path, std::process::id(), first);
        for n in first..first + 8 {
            std::fs::write(temp_name(&path, std::process::id(), n), b"a crash's").unwrap();
        }
        let old = temp_name(&path, 1, 7);
        std::fs::write(&old, b"stale").unwrap();
        let hour_ago = SystemTime::now() - STALE - Duration::from_secs(60);
        File::options().write(true).open(&old).unwrap().set_modified(hour_ago).unwrap();
        let not_ours = dir.join("config.json.mine.part");
        std::fs::write(&not_ours, b"the player's").unwrap();

        write(&path, b"whole").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"whole");
        assert!(!old.exists(), "an old leftover was not swept");
        assert!(not_ours.exists(), "a file not of our naming was taken");
        // A fresh one may be another writer's: left alone.
        assert_eq!(std::fs::read(&next).unwrap(), b"a crash's");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_our_names_are_temporary_files() {
        assert!(is_temp("config.json.123-4.part"));
        assert!(!is_temp("config.json.part"), "a streamed take's name");
        assert!(!is_temp("config.json.a-4.part"));
        assert!(!is_temp(".1-2.part"));
    }

    #[test]
    fn a_read_only_file_is_not_replaced() {
        let dir = scratch("readonly");
        let path = dir.join("config.json");
        write(&path, b"kept").unwrap();
        let mut locked = std::fs::metadata(&path).unwrap().permissions();
        locked.set_readonly(true);
        std::fs::set_permissions(&path, locked.clone()).unwrap();
        assert!(write(&path, b"lost").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"kept");
        assert!(leftovers(&dir).is_empty());
        #[allow(clippy::permissions_set_readonly_false)]
        locked.set_readonly(false);
        std::fs::set_permissions(&path, locked).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
