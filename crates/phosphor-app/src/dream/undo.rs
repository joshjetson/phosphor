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
//!
//! A patch coming back into a bank that is no longer there — deleted in
//! another Phosphor, or later by this one — brings its bank back with it,
//! under the name and at the place the step knew: an undo never loses the
//! patch it was asked for, and the screen says where it went.

use super::library::Bank;
use super::Patch;

/// What an undo or a redo could not do as it was asked, for the screen to
/// say.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reverted {
    /// What was kept as the file has it, because another Phosphor changed
    /// it since the step: by name.
    pub kept: Vec<String>,
    /// Patches the step would change that another Phosphor has deleted
    /// since: left deleted, by name.
    pub gone: Vec<String>,
    /// Banks made again for a patch coming back to them: the bank's name,
    /// then the patch's.
    pub remade: Vec<(String, String)>,
}

impl Reverted {
    /// Whether everything went as asked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.gone.is_empty() && self.remade.is_empty()
    }

    /// What the bottom bar says about it, when there is anything to say.
    #[must_use]
    pub fn words(&self) -> Option<String> {
        // Names cut so the line keeps to the narrowest screen.
        let short = |name: &str| crate::state::elide_right(name, 14);
        if let Some((bank, patch)) = self.remade.first() {
            return Some(format!("'{}' back in '{}' \u{b7} bank made again", short(patch), short(bank)));
        }
        if let Some(name) = self.gone.first() {
            return Some(format!("'{}' deleted elsewhere \u{b7} W saves this copy", short(name)));
        }
        self.kept.first().map(|name| format!("'{}' changed in another Phosphor \u{b7} kept", short(name)))
    }
}

/// Where a patch is: its bank's id, its place there, the patch.
type Found<'a> = (&'a str, usize, &'a Patch);

fn find<'a>(banks: &'a [Bank], id: &str) -> Option<Found<'a>> {
    banks.iter().find_map(|b| b.patches.iter().position(|p| p.id == id).map(|i| (b.id.as_str(), i, &b.patches[i])))
}

fn patch_ids(banks: &[Bank]) -> impl Iterator<Item = &str> {
    banks.iter().flat_map(|b| b.patches.iter().map(|p| p.id.as_str()))
}

/// Bring `file` from `was` to `target` for what differs between the two,
/// and nothing else. Answers what was kept because the file had moved on
/// from `was`, and the banks made again for the patches coming back.
pub fn revert(file: &mut Vec<Bank>, target: &[Bank], was: &[Bank]) -> Reverted {
    let (mut kept, mut gone, mut remade) = (Vec::new(), Vec::new(), Vec::new());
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
            match (now, want) {
                (Some(p), _) => kept.push(p.name),
                // Deleted in another Phosphor since: left deleted there,
                // and said — the song keeps its own copy either way.
                // — when the step changes the patch itself, not only its
                // place beside one it took out or put in.
                (None, Some(w)) if had.is_none_or(|h| h.2 != w.2) => gone.push(w.2.name.clone()),
                // Gone, which is where the step was taking it, or moved
                // along by a neighbour and gone since: nothing to say.
                (None, _) => {}
            }
            continue;
        }
        if now.is_some() {
            super::library::remove(file, id);
        }
        if let Some((bank, at, patch)) = want {
            let name = target.iter().find(|b| b.id == bank).map(|b| b.name.as_str());
            let b = match bank_of(file, bank) {
                Some(b) => b,
                // Made again elsewhere under its old name: that one.
                None if file.iter().any(|b| Some(b.name.as_str()) == name) => {
                    file.iter().position(|b| Some(b.name.as_str()) == name).unwrap_or_default()
                }
                // Its bank is gone from the file: made again, empty, where
                // the step had it, so the patch has somewhere to go. `want`
                // was found in `target`, so the bank is there to copy.
                None => {
                    let place = bank_of(target, bank).unwrap_or_default();
                    let made = Bank { patches: Vec::new(), ..target[place].clone() };
                    remade.push((made.name.clone(), patch.name.clone()));
                    let place = place.min(file.len());
                    file.insert(place, made);
                    place
                }
            };
            let at = at.min(file[b].patches.len());
            file[b].patches.insert(at, patch.clone());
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
    Reverted { kept, gone, remade }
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
        assert_eq!(kept.kept, vec!["pad (theirs)".to_string()]);
        assert_eq!(file, vec![theirs]);
    }

    /// The case the owner found: a patch deleted here, then its whole bank
    /// deleted in another Phosphor. The undo brings the bank back, under
    /// its name and at its place, with the patch in it — and says so.
    #[test]
    fn a_patch_whose_bank_is_gone_brings_the_bank_back() {
        let first = bank("first", &["a"]);
        let live = bank("Live set", &["intro", "verse", "outro"]);
        let before = vec![first.clone(), live.clone()];
        let mut after = before.clone();
        after[1].patches.remove(1);
        // Elsewhere: the bank, with the two patches left in it, deleted.
        let mut file = vec![first.clone()];
        let report = revert(&mut file, &before, &after);
        assert_eq!(report.remade, vec![("Live set".to_string(), "verse".to_string())]);
        // The patches beside it, deleted with the bank elsewhere, stay
        // deleted, as the other Phosphor left them.
        assert!(report.kept.is_empty() && report.gone.is_empty(), "{report:?}");
        assert_eq!(file.len(), 2);
        assert_eq!(file[1].id, live.id, "the bank came back under another id");
        assert_eq!(file[1].name, "Live set");
        assert_eq!(file[1].patches, vec![live.patches[1].clone()], "the patch is not back");
        let words = report.words().unwrap();
        assert!(words.contains("Live set") && words.contains("verse"), "{words}");
        // And the redo takes the patch out again, the bank it made left.
        let report = revert(&mut file, &after, &before);
        assert!(report.is_empty(), "{report:?}");
        assert!(file[1].patches.is_empty());
        // A bank of its old name made meanwhile takes it, not a second one.
        let mut file = vec![first, bank("Live set", &[])];
        let report = revert(&mut file, &before, &after);
        assert!(report.remade.is_empty(), "{report:?}");
        assert_eq!(file.len(), 2);
        assert_eq!(file[1].patches, vec![live.patches[1].clone()]);
    }

    /// A patch edited here and then deleted in another Phosphor: the undo
    /// leaves it deleted there and says so, the song keeping its copy.
    #[test]
    fn a_patch_deleted_elsewhere_is_said() {
        let before = vec![bank("b", &["pad"])];
        let mut after = before.clone();
        after[0].patches[0].layers.push(crate::dream::tests::factory_layer(crate::state::InstrumentType::Rhodes, 0));
        let mut file = vec![bank("b", &[])];
        file[0].id.clone_from(&before[0].id);
        let report = revert(&mut file, &before, &after);
        assert_eq!(report.gone, vec!["pad".to_string()]);
        assert!(file[0].patches.is_empty());
        assert!(report.words().unwrap().contains("deleted elsewhere"));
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
