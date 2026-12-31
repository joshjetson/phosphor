//! An undo or a redo of the library: only what the step changed, made to
//! what is on the disk now.
//!
//! A step holds the banks as they were on both sides of it. What it
//! changed is the difference between the two — the banks made, renamed,
//! moved or deleted, the patches made, edited, moved or deleted, by id —
//! and only that is put back, read fresh from the file, so a bank another
//! Phosphor on this computer made meanwhile is never touched. Where the
//! file no longer holds what the step left (another Phosphor changed that
//! very patch since), it is kept as it is and named, for the screen to
//! say: the player's newer work is never written over by an undo.

use super::library::Bank;
use super::Patch;

/// Where a patch is: its bank's id, its place there, the patch.
type Found<'a> = (&'a str, usize, &'a Patch);

fn find<'a>(banks: &'a [Bank], id: &str) -> Option<Found<'a>> {
    banks.iter().find_map(|b| b.patches.iter().position(|p| p.id == id).map(|i| (b.id.as_str(), i, &b.patches[i])))
}

fn patch_ids(banks: &[Bank]) -> impl Iterator<Item = &str> {
    banks.iter().flat_map(|b| b.patches.iter().map(|p| p.id.as_str()))
}

/// Bring `file` from `was` to `target` for what differs between the two,
/// and nothing else. Answers the names of what was kept because the file
/// had moved on from `was`.
pub fn revert(file: &mut Vec<Bank>, target: &[Bank], was: &[Bank]) -> Vec<String> {
    let mut kept = Vec::new();
    let bank_of = |banks: &[Bank], id: &str| banks.iter().position(|b| b.id == id);
    // Banks the step's target has and its other side did not: made again,
    // empty, at their place; their patches follow below.
    for (at, bank) in target.iter().enumerate() {
        if bank_of(was, &bank.id).is_none() && bank_of(file, &bank.id).is_none() {
            file.insert(at.min(file.len()), Bank { patches: Vec::new(), ..bank.clone() });
        }
    }
    // Banks in both: a name or a place that changed.
    for (at, bank) in target.iter().enumerate() {
        let (Some(old), Some(now)) = (bank_of(was, &bank.id), bank_of(file, &bank.id)) else { continue };
        if was[old].name != bank.name {
            if file[now].name == was[old].name {
                file[now].name.clone_from(&bank.name);
            } else {
                kept.push(file[now].name.clone());
            }
        }
        if old != at {
            let moved = file.remove(now);
            file.insert(at.min(file.len()), moved);
        }
    }
    // Patches: every id on either side whose content or place differs.
    let mut seen = std::collections::HashSet::new();
    for id in patch_ids(target).chain(patch_ids(was)) {
        if !seen.insert(id) {
            continue;
        }
        let (want, had) = (find(target, id), find(was, id));
        if want == had {
            continue;
        }
        let now = find(file, id).map(|(_, _, p)| p.clone());
        if now.as_ref() != had.map(|(_, _, p)| p) {
            kept.push(now.map_or_else(|| want.map(|w| w.2.name.clone()).unwrap_or_default(), |p| p.name));
            continue;
        }
        if now.is_some() {
            super::library::remove(file, id);
        }
        if let Some((bank, at, patch)) = want {
            match bank_of(file, bank) {
                Some(b) => {
                    let at = at.min(file[b].patches.len());
                    file[b].patches.insert(at, patch.clone());
                }
                None => kept.push(patch.name.clone()),
            }
        }
    }
    // Banks the target no longer has: gone, unless another Phosphor has
    // put a patch in one meanwhile.
    for bank in was.iter().filter(|b| bank_of(target, &b.id).is_none()) {
        let Some(now) = bank_of(file, &bank.id) else { continue };
        if file[now].patches.is_empty() {
            file.remove(now);
        } else {
            kept.push(file[now].name.clone());
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank(name: &str, patches: &[&str]) -> Bank {
        Bank { patches: patches.iter().map(|p| Patch::new(p)).collect(), ..Bank::new(name) }
    }

    /// The auditor's case: one Phosphor made bank 1 and a patch; another
    /// made bank 2; the first undoes its bank. Bank 2 stays.
    #[test]
    fn an_undo_keeps_what_another_phosphor_made() {
        let one = bank("bank 1", &["patch 1"]);
        let two = bank("bank 2", &["other"]);
        let mut file = vec![one.clone(), two.clone()];
        let kept = revert(&mut file, &[], &[one]);
        assert!(kept.is_empty());
        assert_eq!(file, vec![two]);
    }

    /// A patch edited elsewhere since the step is kept, and named.
    #[test]
    fn a_patch_changed_elsewhere_is_kept_and_named() {
        let mut ours = bank("b", &["pad"]);
        let before = ours.clone();
        ours.patches[0].layers.push(crate::dream::tests::factory_layer(crate::state::InstrumentType::Rhodes, 0));
        let mut theirs = ours.clone();
        theirs.patches[0].name = "pad (theirs)".into();
        let mut file = vec![theirs.clone()];
        let kept = revert(&mut file, std::slice::from_ref(&before), std::slice::from_ref(&ours));
        assert_eq!(kept, vec!["pad (theirs)".to_string()]);
        assert_eq!(file, vec![theirs]);
    }

    /// Undo then redo of a patch edit, a rename and a delete come back to
    /// where they were.
    #[test]
    fn undo_and_redo_round_trip() {
        let before = vec![bank("b", &["one", "two"])];
        let mut after = before.clone();
        after[0].name = "renamed".into();
        after[0].patches.remove(0);
        after[0].patches[0].layers.push(crate::dream::tests::factory_layer(crate::state::InstrumentType::Juno60, 1));
        let mut file = after.clone();
        assert!(revert(&mut file, &before, &after).is_empty());
        assert_eq!(file, before);
        assert!(revert(&mut file, &after, &before).is_empty());
        assert_eq!(file, after);
    }
}
