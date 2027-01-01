//! A change to a bank — a save, a rename, a delete — made as one turn: the
//! file read again, changed and written back while no other Phosphor on
//! this computer is between its own read and write, as the Dream library's
//! changes are. Two sessions saving a preset at the same moment each keep
//! theirs; without the turn the second write would carry a bank read
//! before the first, and the first preset would be lost.

use std::path::Path;

use super::{load_bank, save_bank, Owner, PresetFile};

/// Why a bank change did not happen.
#[derive(Debug)]
pub enum BankEdit<E> {
    /// The bank is there and would not read: left alone.
    Read(anyhow::Error),
    /// The change itself said no — a name taken, a preset gone.
    Refused(E),
    /// The bank would not write; the file is as it was.
    Write(anyhow::Error),
}

/// Read `owner`'s bank in `dir`, let `change` change it, and write it
/// back, all in one turn. Answers what `change` answered and the bank as
/// written.
///
/// # Errors
///
/// The bank would not read or write, or `change` refused.
pub fn edit_bank<R, E>(
    dir: &Path,
    owner: impl Into<Owner>,
    change: impl FnOnce(&mut PresetFile) -> Result<R, E>,
) -> Result<(R, PresetFile), BankEdit<E>> {
    let owner = owner.into();
    // One that cannot take the lock still changes the file, as before
    // there was one.
    let _turn = crate::safe_file::lock_beside(&super::bank_path(dir, owner)).ok();
    let mut bank = load_bank(dir, owner).map_err(BankEdit::Read)?;
    let answer = change(&mut bank).map_err(BankEdit::Refused)?;
    save_bank(dir, owner, &bank).map_err(BankEdit::Write)?;
    Ok((answer, bank))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FxType;
    use std::sync::mpsc;

    /// Two sessions saving at once: the second waits for the first's turn
    /// and reads what it wrote, so both presets are in the bank.
    #[test]
    fn two_saves_at_once_both_keep_theirs() {
        let dir = crate::paths::ScratchDir::new("phosphor-preset-turns");
        let params = crate::fx::default_params(FxType::Reverb);
        let (read, wait) = mpsc::channel();
        let first = {
            let (dir, params) = (dir.to_path_buf(), params.clone());
            std::thread::spawn(move || {
                edit_bank(&dir, FxType::Reverb, |bank| {
                    // The other session starts while this one holds what
                    // it read, and is slower to write than to read.
                    read.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    bank.store("first", FxType::Reverb, &params)
                })
                .unwrap();
            })
        };
        wait.recv().unwrap();
        edit_bank(&dir, FxType::Reverb, |bank| bank.store("second", FxType::Reverb, &params)).unwrap();
        first.join().unwrap();
        let mut names = load_bank(&dir, FxType::Reverb).unwrap().sorted_names();
        names.sort();
        assert_eq!(names, ["first", "second"], "one session's save was lost");
    }
}
