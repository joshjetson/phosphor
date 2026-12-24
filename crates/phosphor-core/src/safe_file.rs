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
//! It lives in this crate because it is the lowest one that both the plugin
//! host and the application depend on, so there is one way of doing it.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(folder) = folder {
        std::fs::create_dir_all(folder)?;
    }
    let temp = temp_path(path);
    let written = (|| {
        // `create_new`, so a temporary file is never shared: two writers
        // each have their own, and the last rename wins whole.
        let mut file = File::options().write(true).create_new(true).open(&temp)?;
        fill(&mut file)?;
        // On the disk before the rename: otherwise a power cut could keep
        // the new name and lose the bytes, a whole-looking empty file.
        file.sync_all()?;
        drop(file);
        // Replaces the target on every platform: on Windows the standard
        // library asks for the replace explicitly.
        std::fs::rename(&temp, path)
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

/// `config.json` → `config.json.<process>-<n>.part`: unique to this write,
/// in the target's own folder, so the rename never crosses disks.
fn temp_path(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{}-{n}.part", std::process::id()));
    PathBuf::from(name)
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
