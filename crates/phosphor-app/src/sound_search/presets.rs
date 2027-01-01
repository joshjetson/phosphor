//! The player's preset names for the library, read from each bank file only
//! when the file has changed since it was last read.
//!
//! The library opens on every sound there is, the player's presets among
//! them, so a preset saved a minute ago must be in it. Reading and parsing
//! every instrument's bank on every open would do that, and would do it
//! again and again for banks nobody touched: a bank is a whole parameter
//! block per preset. So each bank's names are kept with the time its file
//! was last written, and a file is read again only when that time moves.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::preset::Owner;

/// Each bank's names, A to Z, and when its file was written.
#[derive(Debug, Default)]
pub struct PresetNames {
    banks: HashMap<PathBuf, (SystemTime, Vec<String>)>,
}

impl PresetNames {
    /// The preset names of `owner` — an instrument, or an effect — in
    /// `dir`, A to Z: kept, or read again when the bank file has been
    /// written since. Empty when there is no bank; `Err` when there is one
    /// that will not read — it is left alone, and the preset window says
    /// why when it is opened on it.
    ///
    /// # Errors
    ///
    /// The bank file is there and cannot be read or parsed.
    pub fn names(&mut self, dir: &std::path::Path, owner: impl Into<Owner>) -> anyhow::Result<&[String]> {
        let owner = owner.into();
        let path = crate::preset::bank_path(dir, owner);
        let Ok(written) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
            self.banks.remove(&path);
            return Ok(&[]);
        };
        let fresh = self.banks.get(&path).is_some_and(|(at, _)| *at == written);
        if !fresh {
            let names = crate::preset::load_bank(dir, owner)?.sorted_names();
            self.banks.insert(path.clone(), (written, names));
        }
        Ok(self.banks.get(&path).map_or(&[][..], |(_, names)| names.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InstrumentType;

    /// Read once, kept while the file is unchanged, read again once it is
    /// written — and a bank that goes is no longer listed.
    #[test]
    fn a_bank_is_read_again_only_when_written() {
        let dir = crate::paths::ScratchDir::new("phosphor-library-preset-names");
        let i = InstrumentType::Juno60;
        let mut names = PresetNames::default();
        assert!(names.names(&dir, i).unwrap().is_empty());
        let params = crate::preset::defaults(i);
        let mut bank = crate::preset::PresetFile::new(i);
        bank.store("one", i, &params).unwrap();
        crate::preset::save_bank(&dir, i, &bank).unwrap();
        assert_eq!(names.names(&dir, i).unwrap(), ["one"]);
        // The kept names are what is answered while the file stands: a
        // second read of the same file is never made.
        names.banks.values_mut().for_each(|(_, n)| n.push("kept".into()));
        assert_eq!(names.names(&dir, i).unwrap(), ["one", "kept"]);
        // Written again, later: read again.
        bank.store("two", i, &params).unwrap();
        crate::preset::save_bank(&dir, i, &bank).unwrap();
        let path = crate::preset::bank_path(&dir, i);
        let later = SystemTime::now() + std::time::Duration::from_secs(1);
        // Two writes inside one tick of a coarse clock would look like
        // one: the second is dated a second on, as a later save would be.
        // Opened for writing: Windows sets a file's date only through a
        // handle that may write.
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        assert_eq!(names.names(&dir, i).unwrap(), ["one", "two"]);
        std::fs::remove_file(&path).unwrap();
        assert!(names.names(&dir, i).unwrap().is_empty());
    }
}
