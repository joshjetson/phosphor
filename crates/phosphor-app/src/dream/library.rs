//! The Dream Synth's banks, kept on this computer in
//! `<app dir>/dream.json` and the same in every song.
//!
//! Written through [`crate::player_file`]: whole or not at all, a last good
//! copy beside it, a file that will not read set aside rather than written
//! over. Every change reads the file again first and is made to what is on
//! the disk, so a bank made in one Phosphor is never lost to a save from
//! another left open beside it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::Patch;

/// What the bottom bar calls the file.
const LABEL: &str = "dream library";

/// The file's format version.
pub const VERSION: u32 = 1;

/// One bank: a set list the player names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bank {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patches: Vec<Patch>,
}

impl Bank {
    /// A new, empty bank under `name`.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self { id: super::new_id(), name: name.trim().to_string(), patches: Vec::new() }
    }
}

/// The file as it is written.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    version: u32,
    #[serde(default)]
    banks: Vec<Bank>,
}

/// Where a patch is in the library: its bank and its place there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub bank: usize,
    pub patch: usize,
}

/// The banks, as last read.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Library {
    /// Where it is kept; `None` keeps it in memory only — every test that
    /// does not name a scratch file.
    path: Option<PathBuf>,
    banks: Vec<Bank>,
    /// Why the last change could not be saved, until the screen says so.
    unsaved: Option<String>,
}

impl Library {
    /// Where the library is kept on this computer.
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        crate::paths::app_dir().map(|dir| dir.join("dream.json"))
    }

    /// The library at `path`, empty when there is none yet.
    #[must_use]
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut library = Self { path, ..Self::default() };
        library.reload();
        library
    }

    /// Read the file again: what another song or another Phosphor saved
    /// since. A file that cannot be read leaves the banks as they were.
    pub fn reload(&mut self) {
        let Some(path) = self.path.as_deref() else { return };
        match crate::player_file::load::<Stored>(path, LABEL) {
            Ok(Some(stored)) => self.banks = stored.banks,
            Ok(None) => self.banks.clear(),
            Err(_) => {}
        }
    }

    #[must_use]
    pub fn banks(&self) -> &[Bank] {
        &self.banks
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.banks.is_empty()
    }

    /// Where the patch with id `id` is, if the library has it.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<Place> {
        self.banks.iter().enumerate().find_map(|(bank, b)| {
            b.patches.iter().position(|p| p.id == id).map(|patch| Place { bank, patch })
        })
    }

    /// The patch with id `id`.
    #[must_use]
    pub fn patch(&self, id: &str) -> Option<&Patch> {
        self.find(id).map(|at| &self.banks[at.bank].patches[at.patch])
    }

    /// The patch at `at`.
    #[must_use]
    pub fn at(&self, at: Place) -> Option<&Patch> {
        self.banks.get(at.bank)?.patches.get(at.patch)
    }

    /// Make a change: read the file again, change what is there, save.
    /// Answers what `change` answered; the change stands in memory even when
    /// the save fails, and the reason waits in [`Library::take_error`].
    pub fn edit<R>(&mut self, change: impl FnOnce(&mut Vec<Bank>) -> R) -> R {
        // The read, the change and the write, while no other Phosphor on
        // this computer is between its own read and write: one that cannot
        // take the lock still changes the file, as before there was one.
        let _turn = self.path.as_deref().and_then(|p| crate::safe_file::lock_beside(p).ok());
        self.reload();
        let answer = change(&mut self.banks);
        self.save();
        answer
    }

    /// Why the last change was not saved, once.
    pub fn take_error(&mut self) -> Option<String> {
        self.unsaved.take()
    }

    fn save(&mut self) {
        let Some(path) = &self.path else { return };
        let stored = Stored { version: VERSION, banks: self.banks.clone() };
        if let Err(e) = crate::player_file::save(path, LABEL, &stored) {
            tracing::warn!("dream library not saved to {}: {e}", path.display());
            self.unsaved = Some(format!("dream library not saved: {e}"));
        }
    }
}

// ── Changes, made inside `Library::edit` ──

/// Put `patch` in place of the library's patch with the same id. Answers
/// whether there was one.
pub fn replace(banks: &mut [Bank], patch: &Patch) -> bool {
    for bank in banks {
        if let Some(found) = bank.patches.iter_mut().find(|p| p.id == patch.id) {
            *found = patch.clone();
            return true;
        }
    }
    false
}

/// Put `patch` back into the bank named `bank`, made at the end when there
/// is none — what saving a song's patch onto a computer that never had it
/// does. A patch already there by its id is replaced instead. Answers where
/// it went.
pub fn restore(banks: &mut Vec<Bank>, bank: &str, patch: &Patch) -> Place {
    for (b, found) in banks.iter_mut().enumerate() {
        if let Some(p) = found.patches.iter().position(|p| p.id == patch.id) {
            found.patches[p] = patch.clone();
            return Place { bank: b, patch: p };
        }
    }
    let name = if bank.trim().is_empty() { "from songs" } else { bank };
    let b = banks.iter().position(|x| x.name == name).unwrap_or_else(|| {
        banks.push(Bank::new(name));
        banks.len() - 1
    });
    banks[b].patches.push(patch.clone());
    Place { bank: b, patch: banks[b].patches.len() - 1 }
}

/// Take the patch with id `id` out. Answers it, and where it was.
pub fn remove(banks: &mut [Bank], id: &str) -> Option<(Place, Patch)> {
    for (b, bank) in banks.iter_mut().enumerate() {
        if let Some(p) = bank.patches.iter().position(|x| x.id == id) {
            return Some((Place { bank: b, patch: p }, bank.patches.remove(p)));
        }
    }
    None
}

/// Where bank `id` is.
#[must_use]
pub fn bank_index(banks: &[Bank], id: &str) -> Option<usize> {
    banks.iter().position(|b| b.id == id)
}

/// A name for a new thing that none of `taken` has: `stem 1`, `stem 2`…
#[must_use]
pub fn free_name(stem: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|n| format!("{stem} {n}")).find(|name| !taken(name)).unwrap_or_else(|| stem.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> crate::paths::ScratchDir {
        crate::paths::ScratchDir::new(&format!("phosphor-dream-{tag}"))
    }

    /// A bank and a patch made, read back after a restart.
    #[test]
    fn the_library_survives_a_restart() {
        let dir = scratch("restart");
        let path = dir.join("dream.json");
        let mut lib = Library::load(Some(path.clone()));
        assert!(lib.is_empty());
        let id = lib.edit(|banks| {
            banks.push(Bank::new("Live set"));
            let patch = Patch::new("Split");
            banks[0].patches.push(patch.clone());
            patch.id
        });
        assert_eq!(lib.take_error(), None);
        let back = Library::load(Some(path));
        assert_eq!(back.banks()[0].name, "Live set");
        assert_eq!(back.patch(&id).map(|p| p.name.as_str()), Some("Split"));
    }

    /// Two Phosphors open on one computer: a bank made in one is kept when
    /// the other, loaded before it, makes a change of its own.
    #[test]
    fn a_change_is_made_to_what_is_on_the_disk() {
        let dir = scratch("two");
        let path = dir.join("dream.json");
        let mut first = Library::load(Some(path.clone()));
        let mut second = Library::load(Some(path.clone()));
        first.edit(|banks| banks.push(Bank::new("one")));
        second.edit(|banks| banks.push(Bank::new("two")));
        let names: Vec<_> = Library::load(Some(path)).banks().iter().map(|b| b.name.clone()).collect();
        assert_eq!(names, ["one", "two"]);
    }

    /// A damaged file is set aside, never written over.
    #[test]
    fn a_damaged_library_is_set_aside() {
        let dir = scratch("damaged");
        let path = dir.join("dream.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let mut lib = Library::load(Some(path.clone()));
        assert!(lib.is_empty());
        lib.edit(|banks| banks.push(Bank::new("fresh")));
        let kept = std::fs::read_dir(&*dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("unreadable")).count();
        assert_eq!(kept, 1);
        assert_eq!(Library::load(Some(path)).banks().len(), 1);
    }

    /// A song's patch put back on a computer that never had it lands in a
    /// bank of its old name, made for it.
    #[test]
    fn a_patch_restored_finds_or_makes_its_bank() {
        let mut banks = vec![Bank::new("Other")];
        let patch = Patch::new("Pad");
        assert_eq!(restore(&mut banks, "Live set", &patch), Place { bank: 1, patch: 0 });
        assert_eq!(banks[1].name, "Live set");
        // Again, by id: replaced, not doubled.
        assert_eq!(restore(&mut banks, "Live set", &patch), Place { bank: 1, patch: 0 });
        assert_eq!(banks[1].patches.len(), 1);
        assert!(remove(&mut banks, &patch.id).is_some());
        assert!(!replace(&mut banks, &patch));
    }

    #[test]
    fn free_names_count_up() {
        assert_eq!(free_name("bank", |n| n == "bank 1"), "bank 2");
    }
}
