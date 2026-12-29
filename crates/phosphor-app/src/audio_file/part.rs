//! Writing a file that is either whole or not there at all.
//!
//! A file is written to `<name>.part` beside the file it is making, and the
//! name only becomes the real one when the last byte is down and on the
//! disk: a cancel, a full disk or a crash leaves the old file exactly as it
//! was and no half of a new one under its name. And the disk can be asked
//! first, so a long render does not end in "no space left" ten minutes
//! later.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// A file being written under a `.part` name until it is committed.
///
/// Dropped without [`PartFile::commit`] — a cancel, an error, a panic — it
/// takes the `.part` with it.
#[derive(Debug)]
pub struct PartFile {
    part: PathBuf,
    target: PathBuf,
    committed: bool,
}

impl PartFile {
    /// Start writing what will become `target`. The folder is made if it is
    /// missing.
    pub fn create(target: &Path) -> io::Result<(Self, File)> {
        if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let part = part_path(target);
        let file = File::create(&part)?;
        Ok((Self { part, target: target.to_path_buf(), committed: false }, file))
    }

    /// The name the file will have once committed.
    #[must_use]
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Put the written bytes on the disk. Every writer does this as it
    /// closes, so that when several files are committed together the
    /// commits are renames and nothing else: a rename the system records
    /// before the data would, after a power cut, be a whole-looking file of
    /// nothing.
    pub fn sync(&self) -> io::Result<()> {
        File::options().write(true).open(&self.part)?.sync_all()
    }

    /// Give the finished — and synced — file its real name, replacing
    /// whatever had it.
    pub fn commit(mut self) -> io::Result<PathBuf> {
        std::fs::rename(&self.part, &self.target)?;
        self.committed = true;
        Ok(self.target.clone())
    }

    /// Give it its real name, or — the rename refused — leave it under
    /// its `.part` name rather than take it away: for a recording, which
    /// cannot be made again, where a commit is the whole of a take. The
    /// error answers where the file stayed.
    pub fn commit_or_keep(mut self) -> Result<PathBuf, (PathBuf, io::Error)> {
        self.committed = true;
        match std::fs::rename(&self.part, &self.target) {
            Ok(()) => Ok(self.target.clone()),
            Err(e) => Err((self.part.clone(), e)),
        }
    }
}

impl Drop for PartFile {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_file(&self.part);
        }
    }
}

/// Copy the file at `from` to `to`, whole or not there, a megabyte at a
/// time. `keep_going` hears the fraction copied after each; answering
/// `false` abandons the copy and nothing is left of it. Answers whether it
/// was copied.
pub fn copy_whole(from: &Path, to: &Path, keep_going: &mut dyn FnMut(f32) -> bool) -> io::Result<bool> {
    use std::io::{Read, Write};
    let mut source = File::open(from)?;
    let len = source.metadata()?.len().max(1);
    let (part, mut file) = PartFile::create(to)?;
    let mut piece = vec![0u8; 1 << 20];
    let mut copied = 0u64;
    loop {
        let read = source.read(&mut piece)?;
        if read == 0 {
            break;
        }
        file.write_all(&piece[..read])?;
        copied += read as u64;
        if !keep_going(copied as f32 / len as f32) {
            return Ok(false);
        }
    }
    file.sync_all()?;
    drop(file);
    part.commit()?;
    Ok(true)
}

/// Claim the name `target` will be written under before it is: its `.part`
/// made, empty — refused when one is there already, so two writers that
/// chose the same free name at once cannot both have it. The writer that
/// follows ([`PartFile::create`]) takes the `.part` over, and its commit or
/// its drop removes it. The folder is made if it is missing.
pub fn reserve(target: &Path) -> io::Result<()> {
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    File::options().write(true).create_new(true).open(part_path(target)).map(drop)
}

/// A folder of files written whole or not there at all: every file is
/// written into `<name>.part` — each one under its own `.part` until it is
/// whole — and the folder only takes its real name once all of them are.
/// Dropped without [`PartDir::commit`] it takes the `.part` folder and all
/// it holds with it: a cancelled stems export leaves nothing.
#[derive(Debug)]
pub struct PartDir {
    part: PathBuf,
    target: PathBuf,
    committed: bool,
}

impl PartDir {
    /// Start a folder that will become `target`, which must not be there
    /// yet, nor its `.part`: a folder is never replaced, and one that
    /// happens to wear the `.part` name is not this one's to remove.
    pub fn create(target: &Path) -> io::Result<Self> {
        let part = part_path(target);
        if target.exists() || part.exists() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the folder is there already"));
        }
        std::fs::create_dir_all(&part)?;
        Ok(Self { part, target: target.to_path_buf(), committed: false })
    }

    /// Where the files go while they are being written.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.part
    }

    /// Give the folder, every file in it committed, its real name.
    pub fn commit(mut self) -> io::Result<PathBuf> {
        std::fs::rename(&self.part, &self.target)?;
        self.committed = true;
        Ok(self.target.clone())
    }
}

impl Drop for PartDir {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_dir_all(&self.part);
        }
    }
}

/// `song.wav` → `song.wav.part`.
#[must_use]
pub fn part_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

/// Bytes free for this user on the disk `path` is on (or would be on —
/// the nearest folder that exists is asked), or `None` where this platform
/// cannot say. Then the write errors are the check.
#[must_use]
pub fn free_space(path: &Path) -> Option<u64> {
    let existing = path.ancestors().find(|p| p.is_dir())?;
    free_space_of(existing)
}

#[cfg(unix)]
fn free_space_of(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statvfs` writes into the zeroed struct it is handed and reads
    // only the NUL-terminated path, which outlives the call.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(name.as_ptr(), &mut stats) } != 0 {
        return None;
    }
    // Both fields' types differ between platforms; widened, not narrowed.
    #[allow(clippy::unnecessary_cast)]
    Some(stats.f_bavail as u64 * stats.f_frsize as u64)
}

#[cfg(not(unix))]
fn free_space_of(_dir: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-part-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Committed, the file has its name and no `.part` is left; abandoned,
    /// the file that had the name before is untouched and the `.part` is
    /// gone.
    #[test]
    fn a_part_file_is_whole_or_not_there() {
        let dir = scratch("whole");
        let target = dir.join("song.wav");
        std::fs::write(&target, b"the old take").unwrap();

        let (part, mut file) = PartFile::create(&target).unwrap();
        file.write_all(b"half of a new one").unwrap();
        drop(file);
        drop(part);
        assert_eq!(std::fs::read(&target).unwrap(), b"the old take");
        assert!(!part_path(&target).exists(), "a cancelled write left its .part");

        let (part, mut file) = PartFile::create(&target).unwrap();
        file.write_all(b"the new one").unwrap();
        drop(file);
        part.sync().unwrap();
        assert_eq!(part.commit().unwrap(), target);
        assert_eq!(std::fs::read(&target).unwrap(), b"the new one");
        assert!(!part_path(&target).exists());
    }

    /// A recording's commit that cannot rename leaves the `.part`, and
    /// says where; the plain commit still takes it away.
    #[test]
    fn a_kept_part_survives_a_refused_name() {
        let dir = scratch("kept");
        // A folder with something in it where the file should go: no
        // file can be renamed onto it.
        let target = dir.join("set.wav");
        std::fs::create_dir_all(target.join("in the way")).unwrap();
        let (part, mut file) = PartFile::create(&target).unwrap();
        file.write_all(b"the set").unwrap();
        drop(file);
        let (left, _) = part.commit_or_keep().unwrap_err();
        assert_eq!(left, part_path(&target));
        assert_eq!(std::fs::read(&left).unwrap(), b"the set");

        let (part, file) = PartFile::create(&dir.join("other.wav")).unwrap();
        drop(file);
        std::fs::create_dir_all(dir.join("other.wav/in the way")).unwrap();
        assert!(part.commit().is_err());
        assert!(!part_path(&dir.join("other.wav")).exists());
    }

    #[test]
    fn the_disk_says_how_much_room_there_is() {
        let dir = scratch("room");
        if cfg!(unix) {
            assert!(free_space(&dir.join("not/yet/made.wav")).is_some_and(|b| b > 0));
        }
    }
}
