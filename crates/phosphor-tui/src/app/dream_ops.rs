//! App methods: the Dream Synth — choosing a patch, editing it, and the
//! library on this computer it lives in.
//!
//! Every change is one step of undo that holds the track's copy of its
//! patch and the library together ([`UndoScope::Dream`]): an edit made
//! while the two are in step writes both, a bank or patch made or deleted
//! is the library's, and `u` puts back whichever it was. The library is
//! read again before each change, so another Phosphor's banks are never
//! written over by a stale copy.

use super::*;
use phosphor_app::dream::library::{self, Bank, Place};
use phosphor_app::dream::snapshot::{DreamTrack, Link};
use phosphor_app::dream::Patch;
use phosphor_app::state::undo::{StateSlice, UndoGesture, UndoScope};

/// What the engine is told of a change to a Dream patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tell {
    /// The patch built again: a layer's sound or an effect came or went.
    Build,
    /// The controls told again: a zone, a level, a hold or a send moved.
    Controls,
    /// Nothing: the caller tells the one thing that moved itself — a knob
    /// of a layer's effect.
    Nothing,
}

impl App {
    /// The track under the cursor, when it is a Dream Synth.
    pub(crate) fn dream_here(&self) -> Option<usize> {
        let idx = self.nav.track_cursor;
        self.nav.tracks.get(idx).and_then(|t| t.dream_track()).map(|_| idx)
    }

    /// The song's copy on track `idx`.
    pub(crate) fn dream_of(&self, idx: usize) -> Option<&DreamTrack> {
        self.nav.tracks.get(idx).and_then(|t| t.dream_track())
    }

    /// The patch track `idx` plays, when it has one.
    pub(crate) fn dream_patch(&self, idx: usize) -> Option<&Patch> {
        self.dream_of(idx)?.patch.as_ref()
    }

    /// How many layers that patch has.
    pub(crate) fn dream_layers(&self, idx: usize) -> usize {
        self.dream_patch(idx).map_or(0, |p| p.layers.len())
    }

    /// Layer `layer` of that patch.
    pub(crate) fn dream_layer(&self, idx: usize, layer: usize) -> Option<&phosphor_app::dream::Layer> {
        self.dream_patch(idx)?.layers.get(layer)
    }

    /// The status line's words for one cell of layer `layer`.
    pub(crate) fn dream_cell_words(&self, idx: usize, layer: usize, column: phosphor_app::dream::column::Column) -> String {
        self.dream_layer(idx, layer).map(|l| column.words(layer + 1, l)).unwrap_or_default()
    }

    /// How track `idx`'s patch stands against the library.
    pub(crate) fn dream_link(&self, idx: usize) -> Link {
        self.dream_of(idx).map_or(Link::Empty, |d| d.link(&self.nav.dream.library))
    }

    /// A checkpoint of the track's copy and the library, the library read
    /// fresh first so the step holds what is on the disk.
    fn dream_checkpoint(&mut self, idx: usize) -> StateSlice {
        self.nav.dream.library.reload();
        self.nav.undo_checkpoint(UndoScope::Dream { track_idx: idx })
    }

    /// Track `idx`'s patch into its host, whole, and the controls worked
    /// out from it: the road a new patch, a layer added or taken away, and
    /// an undo all take. Built here, off the audio thread; held notes ring
    /// on in the patch before (see `phosphor_core::dream`).
    pub(crate) fn install_dream(&mut self, idx: usize) {
        let returns = phosphor_app::state::returns::slots_of(&self.nav.tracks);
        let Some(track) = self.nav.tracks.get_mut(idx) else { return };
        let Some(dream) = track.dream.as_deref() else { return };
        track.synth_params = dream.params(&returns);
        let (Some(track_id), dream) = (track.mixer_id, dream.clone()) else { return };
        let routes = self.dream_routes();
        let built = phosphor_app::dream::hardware::routes(dream.patch.as_ref(), &*routes);
        let (command, meters) = phosphor_app::dream::build::command(track_id, &dream, &*routes);
        self.send_built(|out| out.push(command));
        drop(routes);
        // The layers' compressors draw the gain reduction of the ones that
        // play.
        if let Some(copy) = self.nav.tracks.get_mut(idx).and_then(|t| t.dream.as_deref_mut()) {
            phosphor_app::dream::build::watch(copy, meters);
        }
        self.push_params_to_audio(idx);
        self.dream_built(idx, built);
    }

    /// The controls worked out again and told to the host: a zone, a level,
    /// a hold or a send moved, nothing built, nothing cut.
    pub(crate) fn retell_dream(&mut self, idx: usize) {
        let returns = phosphor_app::state::returns::slots_of(&self.nav.tracks);
        let Some(track) = self.nav.tracks.get_mut(idx) else { return };
        let Some(params) = track.dream.as_deref().map(|d| d.params(&returns)) else { return };
        track.synth_params = params;
        self.push_params_to_audio(idx);
    }

    /// Every Dream track told its controls again: a return came or went,
    /// and the letters its layers send by moved with it.
    pub(crate) fn retell_dreams(&mut self) {
        for idx in 0..self.nav.tracks.len() {
            if self.nav.tracks[idx].dream_track().is_some() {
                self.retell_dream(idx);
            }
        }
    }

    /// Change track `idx`'s patch with `change`, as one step of undo — one
    /// that a run of presses on the same cell folds into, when `gesture`
    /// names it. Written to the library too while the two are in step.
    /// `tell` says what the engine is told of it. Answers whether anything
    /// changed.
    pub(crate) fn edit_dream(
        &mut self,
        idx: usize,
        label: &'static str,
        gesture: Option<UndoGesture>,
        tell: Tell,
        change: impl FnOnce(&mut Patch) -> bool,
    ) -> bool {
        let before = self.dream_checkpoint(idx);
        let in_step = self.dream_link(idx) == Link::InStep;
        let Some(patch) = self.nav.tracks.get_mut(idx).and_then(|t| t.dream.as_mut()).and_then(|d| d.patch.as_mut()) else {
            return false;
        };
        if !change(patch) {
            return false;
        }
        let patch = patch.clone();
        if in_step {
            self.nav.dream.library.edit(|banks| library::replace(banks, &patch));
        }
        match tell {
            Tell::Build => self.install_dream(idx),
            Tell::Controls => self.retell_dream(idx),
            Tell::Nothing => {}
        }
        match gesture {
            Some(gesture) => self.nav.commit_undo_coalesced(before, label, gesture),
            None => self.nav.commit_undo(before, label),
        }
        self.nav.dream.clamp(patch.layers.len());
        self.say_dream_error();
        true
    }

    /// Put the library's patch at `at` on track `idx`, as one step of undo.
    pub(crate) fn load_dream_patch(&mut self, idx: usize, at: Place) {
        let Some((bank, patch)) = self.library_patch(at) else { return };
        let before = self.dream_checkpoint(idx);
        let name = patch.name.clone();
        let layers = patch.layers.len();
        if let Some(track) = self.nav.tracks.get_mut(idx) {
            track.dream = Some(Box::new(DreamTrack::on(&bank, patch)));
        }
        self.install_dream(idx);
        self.nav.commit_undo(before, "dream patch");
        self.nav.dream.bank = at.bank;
        self.nav.dream.clamp(layers);
        let count = self.nav.dream.bank().map_or(0, |b| b.patches.len());
        self.flash(phosphor_app::state::elide_right(&format!("{} of {count} \u{b7} {name}", at.patch + 1), 60));
    }

    /// The bank's name and a copy of the patch at `at`.
    fn library_patch(&self, at: Place) -> Option<(String, Patch)> {
        let bank = self.nav.dream.library.banks().get(at.bank)?;
        Some((bank.name.clone(), bank.patches.get(at.patch)?.clone()))
    }

    /// Where track `idx`'s patch is in the library, when it is there.
    pub(crate) fn dream_place(&self, idx: usize) -> Option<Place> {
        let id = &self.dream_of(idx)?.patch.as_ref()?.id;
        self.nav.dream.library.find(id)
    }

    /// `h`/`l` on the patch row, or `[`/`]` anywhere on the panel: the
    /// patch before or after in the bank the bank row stands on.
    pub(crate) fn step_dream_patch(&mut self, idx: usize, up: bool) {
        self.nav.dream.library.reload();
        let bank = self.nav.dream.bank;
        let count = self.nav.dream.bank().map_or(0, |b| b.patches.len());
        if count == 0 {
            return self.flash(if self.nav.dream.library.is_empty() { "no banks yet \u{b7} a makes one" } else { "this bank is empty \u{b7} a makes a patch" });
        }
        let here = self.dream_place(idx).filter(|p| p.bank == bank).map(|p| p.patch);
        let to = match (here, up) {
            (Some(p), true) if p + 1 < count => p + 1,
            (Some(p), false) if p > 0 => p - 1,
            (Some(_), _) => return self.flash(if up { "the last patch in the bank" } else { "the first patch in the bank" }),
            (None, _) => 0,
        };
        self.load_dream_patch(idx, Place { bank, patch: to });
    }

    /// `h`/`l` on the bank row: the bank before or after, on its first
    /// patch.
    pub(crate) fn step_dream_bank(&mut self, idx: usize, up: bool) {
        self.nav.dream.library.reload();
        let count = self.nav.dream.library.banks().len();
        if count == 0 {
            return self.flash("no banks yet \u{b7} a makes one");
        }
        let bank = self.nav.dream.bank;
        let to = if up { (bank + 1).min(count - 1) } else { bank.saturating_sub(1) };
        if to == bank {
            return self.flash(if up { "the last bank" } else { "the first bank" });
        }
        self.nav.dream.bank = to;
        if self.nav.dream.bank().is_some_and(|b| !b.patches.is_empty()) {
            self.load_dream_patch(idx, Place { bank: to, patch: 0 });
        } else {
            let name = self.nav.dream.bank().map(|b| b.name.clone()).unwrap_or_default();
            self.flash(phosphor_app::state::elide_right(&format!("{name} is empty \u{b7} a makes a patch"), 60));
        }
    }

    /// A library change made as one step of undo with the track's copy:
    /// `change` gets the banks (read fresh) and the track's copy, and
    /// answers whether the patch the track plays changed and so must be
    /// built again.
    pub(crate) fn change_library(
        &mut self,
        idx: usize,
        label: &'static str,
        change: impl FnOnce(&mut Vec<Bank>, &mut Option<Box<DreamTrack>>) -> bool,
    ) {
        let before = self.dream_checkpoint(idx);
        let mut copy = self.nav.tracks.get(idx).and_then(|t| t.dream.clone());
        let rebuild = self.nav.dream.library.edit(|banks| change(banks, &mut copy));
        if let Some(track) = self.nav.tracks.get_mut(idx) {
            track.dream = copy;
        }
        if rebuild {
            self.install_dream(idx);
        }
        self.nav.commit_undo(before, label);
        self.nav.dream.clamp(self.dream_layers(idx));
        self.say_dream_error();
    }

    /// An undo or a redo of a Dream step: the song's copy, and what the
    /// step changed in the library — only that, made to the file as it is
    /// now (`was` is the step's other side; see `phosphor_app::dream::undo`).
    /// What another Phosphor changed since is kept, and said.
    pub(crate) fn restore_dream(&mut self, idx: usize, dream: Option<Box<DreamTrack>>, banks: &[Bank], was: Option<&[Bank]>) {
        let report = match was {
            Some(was) if was != banks => {
                self.nav.dream.library.edit(|file| phosphor_app::dream::undo::revert(file, banks, was))
            }
            _ => phosphor_app::dream::undo::Reverted::default(),
        };
        if let Some(track) = self.nav.tracks.get_mut(idx) {
            track.dream = dream;
        }
        self.install_dream(idx);
        // The bank row follows the song's patch to wherever it now is — a
        // bank made again for it included.
        if let Some(at) = self.dream_place(idx) {
            self.nav.dream.bank = at.bank;
        }
        self.nav.dream.clamp(self.dream_layers(idx));
        // A layer's rack open through the step holds to what it left.
        self.nav.follow_layer_rack();
        // Said by the undo in place of the step's name.
        if let Some(words) = report.words() {
            self.nav.dream.note = Some(words);
        }
        self.say_dream_error();
    }

    /// `U`: take the library's newer version into this song.
    pub(crate) fn take_library_version(&mut self, idx: usize) {
        self.nav.dream.library.reload();
        match self.dream_link(idx) {
            Link::Newer => {}
            Link::InStep => return self.flash("already the library's version"),
            Link::Gone => return self.flash("not in the library \u{b7} W puts it back"),
            Link::Empty => return self.flash("no patch here yet"),
        }
        if let Some(at) = self.dream_place(idx) {
            self.load_dream_patch(idx, at);
            self.flash("took the library's version \u{b7} u undoes");
        }
    }

    /// `W`: the song's copy into the library — over the library's version,
    /// which asks first, or back into a bank of its old name when the
    /// library does not have it.
    pub(crate) fn save_to_library(&mut self, idx: usize, asked: bool) {
        self.nav.dream.library.reload();
        let Some(dream) = self.dream_of(idx).cloned() else { return };
        let Some(patch) = dream.patch else { return self.flash("no patch here yet") };
        match self.dream_link(idx) {
            Link::InStep => return self.flash("the library already has this version"),
            Link::Newer if !asked => {
                let name = phosphor_app::state::elide_right(&patch.name, 24);
                self.nav.dream.pending = Some(phosphor_app::state::dream_panel::Pending::SaveOver);
                return self.nav.confirm_modal.show(ConfirmKind::DreamAsk, &format!("Save over '{name}' in the library?  y/n"));
            }
            _ => {}
        }
        let bank = dream.bank.clone();
        let mut place = None;
        self.change_library(idx, "save dream patch", |banks, _| {
            place = Some(library::restore(banks, &bank, &patch));
            false
        });
        if let Some(at) = place {
            self.nav.dream.bank = at.bank;
        }
        self.flash(phosphor_app::state::elide_right(&format!("{} saved in the library", patch.name), 60));
    }

    /// A Dream track just made: on the patch at `at`, or the first of the
    /// bank the panel stands on, when the library has one. Part of the
    /// add's own step.
    pub(crate) fn dream_track_added(&mut self, idx: usize, at: Option<Place>) {
        self.nav.dream.library.reload();
        let bank = self.nav.dream.bank.min(self.nav.dream.library.banks().len().saturating_sub(1));
        let at = at.unwrap_or(Place { bank, patch: 0 });
        let first = self.library_patch(at);
        if let (Some(track), Some((name, patch))) = (self.nav.tracks.get_mut(idx), first) {
            track.dream = Some(Box::new(DreamTrack::on(&name, patch)));
            self.nav.dream.bank = at.bank;
        }
        self.nav.dream.row = phosphor_app::state::dream_panel::Row::Patch;
        self.install_dream(idx);
    }

    /// Say why the library could not be saved, when it could not.
    pub(crate) fn say_dream_error(&mut self) {
        if let Some(why) = self.nav.dream.library.take_error() {
            self.flash(phosphor_app::state::elide_right(&why, 60));
        }
    }

    /// One cell's press on layer `layer`, folded with the presses before
    /// it on the same cell.
    pub(crate) fn press_dream_cell(&mut self, idx: usize, layer: usize, up: bool, big: bool) {
        let column = self.nav.dream.column;
        let mut moved = None;
        let changed = self.edit_dream(idx, "dream layer", Some(UndoGesture::Dream { track_idx: idx, layer, field: column as u8 }), Tell::Controls, |patch| {
            moved = patch.layers.get_mut(layer).and_then(|l| column.press(l, up, big));
            moved.is_some()
        });
        let words = self.dream_cell_words(idx, layer, column);
        self.flash(if changed { words } else { format!("{words} \u{b7} at the end") });
    }
}
