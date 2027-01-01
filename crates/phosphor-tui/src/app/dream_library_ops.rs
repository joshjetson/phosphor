//! App methods: the Dream Synth's banks and patches — made, named,
//! deleted, copied, pasted and put in order — and its layers deleted,
//! muted, copied and reordered. Each is one step of undo (see
//! `dream_ops`).

use super::dream_ops::Tell;
use super::*;
use phosphor_app::dream::library::{self, Bank, Place};
use phosphor_app::dream::snapshot::DreamTrack;
use phosphor_app::dream::Patch;
use phosphor_app::state::dream_panel::{Pending, Row};
use phosphor_app::state::elide_right;
use phosphor_app::state::InputModalKind;

impl App {
    /// `a` on the bank row: a new bank after this one, then its name asked
    /// (Enter keeps the one offered).
    pub(crate) fn new_dream_bank(&mut self, idx: usize) {
        let at = self.nav.dream.bank + usize::from(!self.nav.dream.library.is_empty());
        let mut made = String::new();
        self.change_library(idx, "new dream bank", |banks, _| {
            made = library::free_name("bank", |n| banks.iter().any(|b| b.name == n));
            banks.insert(at.min(banks.len()), Bank::new(&made));
            false
        });
        self.nav.dream.bank = at;
        self.flash(format!("bank '{made}' made \u{b7} a adds a patch"));
        self.nav.input_modal.open_named(InputModalKind::DreamName { bank: true }, &made);
    }

    /// `a` on the patch row: a new empty patch after the one playing, on
    /// the track, then its name asked. With no bank yet, one is made too.
    pub(crate) fn new_dream_patch(&mut self, idx: usize) {
        let here = self.dream_place(idx);
        let bank = self.nav.dream.bank;
        let mut made = Patch::new("");
        let mut bank_name = String::new();
        let mut place = Place { bank, patch: 0 };
        self.change_library(idx, "new dream patch", |banks, copy| {
            if banks.is_empty() {
                banks.push(Bank::new("bank 1"));
            }
            let b = bank.min(banks.len() - 1);
            let name = library::free_name("patch", |n| banks[b].patches.iter().any(|p| p.name == n));
            made.name = name;
            let at = here.filter(|h| h.bank == b).map_or(banks[b].patches.len(), |h| h.patch + 1);
            banks[b].patches.insert(at, made.clone());
            bank_name.clone_from(&banks[b].name);
            place = Place { bank: b, patch: at };
            *copy = Some(Box::new(DreamTrack::on(&bank_name, made.clone())));
            true
        });
        self.nav.dream.bank = place.bank;
        self.nav.dream.row = Row::Patch;
        self.flash(format!("patch '{}' made \u{b7} a on a layer row adds a sound", made.name));
        self.nav.input_modal.open_named(InputModalKind::DreamName { bank: false }, &made.name);
    }

    /// `n`: ask a name for the bank or the patch.
    pub(crate) fn ask_dream_name(&mut self, bank: bool, _new: bool) {
        let current = if bank {
            self.nav.dream.bank().map(|b| b.name.clone())
        } else {
            self.dream_here().and_then(|i| self.dream_patch(i)).map(|p| p.name.clone())
        };
        match current {
            Some(name) => self.nav.input_modal.open_named(InputModalKind::DreamName { bank }, &name),
            None => self.flash(if bank { "no banks yet \u{b7} a makes one" } else { "no patch here \u{b7} a makes one" }),
        }
    }

    /// The name typed for a bank or a patch.
    pub(crate) fn dream_named(&mut self, bank: bool, typed: &str) {
        let name = typed.trim().to_string();
        let Some(idx) = self.dream_here() else { return };
        if name.is_empty() {
            return;
        }
        if bank {
            let at = self.nav.dream.bank;
            self.change_library(idx, "name dream bank", |banks, copy| {
                let Some(b) = banks.get_mut(at) else { return false };
                // The track's copy remembers its bank by name, for `W`.
                if let Some(d) = copy.as_mut().filter(|d| d.bank == b.name) {
                    d.bank.clone_from(&name);
                }
                b.name.clone_from(&name);
                false
            });
        } else {
            self.edit_dream(idx, "name dream patch", None, Tell::Controls, |patch| {
                let changed = patch.name != name;
                patch.name.clone_from(&name);
                changed
            });
        }
    }

    /// `d`: ask, then delete the bank, the patch or the layer.
    pub(crate) fn ask_dream_delete(&mut self, idx: usize) {
        let layers = self.dream_layers(idx);
        let (pending, question) = match self.nav.dream.row {
            Row::Bank => {
                let Some(bank) = self.nav.dream.bank() else { return self.flash("no banks yet \u{b7} a makes one") };
                let q = format!("Delete bank '{}' and its {} patches?  y/n", elide_right(&bank.name, 16), bank.patches.len());
                (Pending::Bank(bank.id.clone()), q)
            }
            Row::Patch => {
                let Some(patch) = self.dream_of(idx).and_then(|d| d.patch.clone()) else { return self.flash("no patch here") };
                (Pending::Patch(patch.id), format!("Delete patch '{}'?  y/n", elide_right(&patch.name, 24)))
            }
            Row::Layer(_) => {
                let Some(layer) = self.nav.dream.layer(layers) else { return self.flash("d deletes a layer \u{b7} move onto one") };
                let label = self.dream_patch(idx).map(|p| p.layers[layer].label()).unwrap_or_default();
                (Pending::Layer(layer), format!("Delete layer {} ({})?  y/n", layer + 1, elide_right(&label, 24)))
            }
        };
        self.nav.dream.pending = Some(pending);
        self.nav.confirm_modal.show(ConfirmKind::DreamAsk, &question);
    }

    /// The yes to a Dream question.
    pub(crate) fn dream_yes(&mut self) {
        let Some(pending) = self.nav.dream.pending.take() else { return };
        let Some(idx) = self.dream_here() else { return };
        match pending {
            Pending::SaveOver => self.save_to_library(idx, true),
            Pending::Layer(layer) => {
                self.edit_dream(idx, "delete dream layer", None, Tell::Build, |patch| {
                    (layer < patch.layers.len()).then(|| patch.layers.remove(layer)).is_some()
                });
                self.flash("layer deleted \u{b7} u undoes");
            }
            Pending::Bank(id) => {
                self.change_library(idx, "delete dream bank", |banks, copy| {
                    let Some(at) = library::bank_index(banks, &id) else { return false };
                    let gone = banks.remove(at);
                    let playing = copy.as_ref().and_then(|d| d.patch.as_ref()).is_some_and(|p| gone.patches.iter().any(|g| g.id == p.id));
                    if playing {
                        *copy = Some(Box::new(first_of(banks, at)));
                    }
                    playing
                });
                self.flash("bank deleted \u{b7} u undoes");
            }
            Pending::Patch(id) => {
                self.change_library(idx, "delete dream patch", |banks, copy| {
                    let Some((at, _)) = library::remove(banks, &id) else { return false };
                    let next = banks[at.bank].patches.get(at.patch.min(banks[at.bank].patches.len().saturating_sub(1))).cloned();
                    let name = banks[at.bank].name.clone();
                    *copy = Some(Box::new(next.map_or_else(DreamTrack::default, |p| DreamTrack::on(&name, p))));
                    true
                });
                self.flash("patch deleted \u{b7} u undoes");
            }
        }
    }

    /// `y`: copy the bank, the patch or the layer under the cursor.
    pub(crate) fn copy_dream_item(&mut self, idx: usize) {
        let patch = self.dream_of(idx).and_then(|d| d.patch.clone());
        let layers = patch.as_ref().map_or(0, |p| p.layers.len());
        let words = match self.nav.dream.row {
            Row::Bank => match self.nav.dream.bank().cloned() {
                Some(bank) => {
                    let words = format!("copied bank '{}' \u{b7} p pastes", bank.name);
                    self.nav.dream.copied_bank = Some(bank);
                    words
                }
                None => "no bank to copy".to_string(),
            },
            Row::Patch => match patch {
                Some(p) => {
                    let words = format!("copied '{}' \u{b7} p pastes it after", p.name);
                    self.nav.dream.copied_patch = Some(p);
                    words
                }
                None => "no patch to copy".to_string(),
            },
            Row::Layer(_) => match (self.nav.dream.layer(layers), patch) {
                (Some(layer), Some(p)) => {
                    let words = format!("copied layer {} \u{b7} p pastes it", layer + 1);
                    self.nav.dream.copied_layer = Some(p.layers[layer].clone());
                    words
                }
                _ => "y copies a layer \u{b7} move onto one".to_string(),
            },
        };
        self.flash(elide_right(&words, 60));
    }

    /// `p`: paste a copy after the cursor's bank, patch or layer.
    pub(crate) fn paste_dream_item(&mut self, idx: usize) {
        match self.nav.dream.row {
            Row::Bank => {
                let Some(bank) = self.nav.dream.copied_bank.clone() else { return self.flash("y on a bank copies it") };
                let at = (self.nav.dream.bank + 1).min(self.nav.dream.library.banks().len());
                self.change_library(idx, "paste dream bank", |banks, _| {
                    let patches = bank.patches.iter().map(|p| p.copied(&p.name)).collect();
                    banks.insert(at.min(banks.len()), Bank { patches, ..Bank::new(&format!("{} copy", bank.name)) });
                    false
                });
                self.nav.dream.bank = at;
                self.flash("bank pasted \u{b7} u undoes");
            }
            Row::Patch => {
                let Some(patch) = self.nav.dream.copied_patch.clone() else { return self.flash("y on a patch copies it") };
                let here = self.dream_place(idx);
                let bank = self.nav.dream.bank;
                self.change_library(idx, "paste dream patch", |banks, copy| {
                    if banks.is_empty() {
                        banks.push(Bank::new("bank 1"));
                    }
                    let b = bank.min(banks.len() - 1);
                    let pasted = patch.copied(&format!("{} copy", patch.name));
                    let at = here.filter(|h| h.bank == b).map_or(banks[b].patches.len(), |h| h.patch + 1);
                    banks[b].patches.insert(at, pasted.clone());
                    *copy = Some(Box::new(DreamTrack::on(&banks[b].name, pasted)));
                    true
                });
                self.flash("patch pasted \u{b7} u undoes");
            }
            Row::Layer(n) => {
                let Some(layer) = self.nav.dream.copied_layer.clone() else { return self.flash("y on a layer copies it") };
                let pasted = self.edit_dream(idx, "paste dream layer", None, Tell::Build, |patch| {
                    if !patch.has_room() {
                        return false;
                    }
                    patch.layers.insert((n + 1).min(patch.layers.len()), layer);
                    true
                });
                self.flash(if pasted { "layer pasted \u{b7} u undoes" } else { "4 layers is the most \u{b7} d one first" });
            }
        }
    }

    /// `J`/`K`: the bank, patch or layer one place later or earlier.
    pub(crate) fn move_dream_item(&mut self, idx: usize, later: bool) {
        let step = |at: usize, len: usize| if later { (at + 1 < len).then_some(at + 1) } else { at.checked_sub(1) };
        match self.nav.dream.row {
            Row::Bank => {
                let at = self.nav.dream.bank;
                let Some(to) = step(at, self.nav.dream.library.banks().len()) else { return self.flash("already at the end") };
                self.change_library(idx, "move dream bank", |banks, _| {
                    banks.swap(at, to);
                    false
                });
                self.nav.dream.bank = to;
            }
            Row::Patch => {
                let Some(here) = self.dream_place(idx) else { return self.flash("this song's patch isn't in the library") };
                let len = self.nav.dream.library.banks()[here.bank].patches.len();
                let Some(to) = step(here.patch, len) else { return self.flash("already at the end") };
                self.change_library(idx, "move dream patch", |banks, _| {
                    banks[here.bank].patches.swap(here.patch, to);
                    false
                });
                self.flash(format!("now patch {} of {len}", to + 1));
            }
            Row::Layer(n) => {
                let moved = self.edit_dream(idx, "move dream layer", None, Tell::Build, |patch| {
                    let Some(to) = step(n, patch.layers.len()) else { return false };
                    patch.layers.swap(n, to);
                    true
                });
                if moved {
                    self.nav.dream.row = Row::Layer(if later { n + 1 } else { n - 1 });
                }
            }
        }
    }

    /// `m`: mute or sound layer `layer`.
    pub(crate) fn mute_dream_layer(&mut self, idx: usize, layer: usize) {
        let mut muted = false;
        self.edit_dream(idx, "mute dream layer", None, Tell::Controls, |patch| {
            let Some(l) = patch.layers.get_mut(layer) else { return false };
            l.mix.muted = !l.mix.muted;
            muted = l.mix.muted;
            true
        });
        self.flash(format!("layer {} {}", layer + 1, if muted { "muted \u{b7} m sounds it" } else { "sounds" }));
    }

    /// Enter on the `hld` cell, or a learned button: layer `layer` holds
    /// its notes after the keys let go, or stops — and lets them go.
    pub(crate) fn toggle_dream_hold(&mut self, idx: usize, layer: usize) {
        let mut on = false;
        let changed = self.edit_dream(idx, "dream layer hold", None, Tell::Controls, |patch| {
            let Some(l) = patch.layers.get_mut(layer) else { return false };
            l.mix.hold = !l.mix.hold;
            on = l.mix.hold;
            true
        });
        if !changed {
            return self.flash("no layer there to hold");
        }
        self.flash(if on {
            format!("layer {} hold on \u{b7} a chord rings till the next", layer + 1)
        } else {
            format!("layer {} hold off \u{b7} its notes let go", layer + 1)
        });
    }
}

/// The first patch of the bank now at `at` (or the one before it), or an
/// empty track when the library has none left there.
fn first_of(banks: &[Bank], at: usize) -> DreamTrack {
    let bank = banks.get(at).or_else(|| banks.last());
    match bank.and_then(|b| b.patches.first().map(|p| (b, p))) {
        Some((b, p)) => DreamTrack::on(&b.name, p.clone()),
        None => DreamTrack::default(),
    }
}
