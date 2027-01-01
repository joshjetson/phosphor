//! App methods: an effect's presets — `w` on an effect opens its preset
//! window, `W` saves the slot as one, `*` stars the preset it was loaded
//! from: the keys and the window an instrument's panel has, on a built-in
//! effect.
//!
//! The window, its save, rename and delete are the instrument's own
//! ([`super::presets`]), aimed at the effect's bank. What is the effect's
//! is here: what a preset of it keeps, and laying one — the player's or a
//! factory sound — onto a slot, which the window, the library and the
//! favourites all do through [`App::lay_fx_sound`].
//!
//! A plugin effect keeps its sounds in its own preset system, and says so.

use crossterm::event::{KeyCode, KeyEvent};

use super::*;
use crate::state::undo::UndoScope;
use crate::state::{FxType, PresetRow};
use phosphor_app::preset::PresetExtra;
use phosphor_app::sound_ref::{Resolved, SoundRef};
use phosphor_app::sound_search::effects;

/// What a plugin effect's `w` says.
const PLUGIN_PRESETS: &str = "plugin effects keep their own presets \u{00b7} open the plugin's window";

impl App {
    /// `w`, `W` and `*` on audio effect `slot` of the cursor track — its
    /// panel, its face, its row in the rack. Answers whether the key was
    /// one of them.
    pub(crate) fn fx_sound_keys(&mut self, key: KeyEvent, slot: usize) -> bool {
        if !matches!(key.code, KeyCode::Char('w' | 'W' | '*')) {
            return false;
        }
        let Some(fx) = self.nav.fx_chain_here().get(slot).map(|i| i.fx_type) else { return false };
        if self.nav.loop_fx().is_some() {
            self.flash("presets are for a track's effects \u{00b7} y/p copies this one");
        } else if fx.plugin().is_some() {
            self.flash(PLUGIN_PRESETS);
        } else if key.code == KeyCode::Char('*') {
            self.star_fx_slot(slot);
        } else if !self.ask_unfreeze_to_edit(self.nav.track_cursor) {
            match key.code {
                KeyCode::Char('w') => self.open_fx_presets(fx, slot),
                _ => self.quick_save_fx_preset(fx, slot),
            }
        }
        true
    }

    /// Aim the preset window at effect `fx` in slot `slot` of the cursor
    /// track, standing on the preset the slot was loaded from.
    fn aim_fx_presets(&mut self, fx: FxType, slot: usize) -> bool {
        let Some(dir) = self.preset_dir.clone() else {
            self.flash("presets: no home directory, nowhere to keep them");
            return false;
        };
        let factory = effects::of(fx).map_or_else(Vec::new, |s| (0..s.count).map(|i| (s.name)(i).0.to_string()).collect());
        let track_idx = self.nav.track_cursor;
        let (entries, error) = super::presets::bank_names(&dir, fx.into());
        let modal = &mut self.nav.preset_modal;
        modal.show_effect((fx, slot), track_idx, entries, factory);
        modal.error = error;
        let playing = self.nav.tracks.get(track_idx).and_then(|t| t.fx_chain.get(slot)?.preset.as_ref()?.resolve());
        let modal = &mut self.nav.preset_modal;
        let row = match playing {
            Some(Resolved::EffectPreset(_, name)) => modal.preset_row(&name),
            Some(Resolved::EffectFactory(_, index)) => modal.factory_row(index),
            _ => None,
        };
        if let Some(row) = row {
            modal.cursor = row;
        }
        true
    }

    /// `w`: the effect's preset window.
    fn open_fx_presets(&mut self, fx: FxType, slot: usize) {
        if self.aim_fx_presets(fx, slot) {
            crate::debug_log::user(&format!("preset browser: {fx:?} slot {}", slot + 1));
        }
    }

    /// `W`: save the slot over the player's preset it was loaded from,
    /// after asking, or under a new name.
    fn quick_save_fx_preset(&mut self, fx: FxType, slot: usize) {
        if !self.aim_fx_presets(fx, slot) {
            return;
        }
        self.nav.preset_modal.open = false;
        let own = self.fx_slot(self.nav.track_cursor, slot).and_then(|i| match i.preset.as_ref()?.resolve()? {
            Resolved::EffectPreset(_, name) => Some(name),
            _ => None,
        });
        match own {
            Some(name) if self.nav.preset_modal.error.is_none() => {
                let msg = format!("Save over preset '{name}'?  y/n");
                self.nav.preset_modal.pending_name = name;
                self.nav.confirm_modal.show(ConfirmKind::OverwritePreset, &msg);
            }
            _ => self.request_preset_name(),
        }
    }

    /// `*` on an effect: star the preset the slot was loaded from.
    fn star_fx_slot(&mut self, slot: usize) {
        match self.fx_slot(self.nav.track_cursor, slot).and_then(|i| i.preset.clone()) {
            Some(sound) => self.toggle_star(sound),
            None => self.flash("nothing to star yet \u{00b7} w picks a preset, W saves one"),
        }
    }

    /// `n` or `d` on a factory row — read-only, so refused, with the way to
    /// a copy of one's own. Answers whether it refused.
    pub(crate) fn refuse_factory_row(&mut self, done: &str) -> bool {
        if !matches!(self.nav.preset_modal.row(), PresetRow::Factory(_)) {
            return false;
        }
        self.flash(format!("factory presets can't be {done} \u{00b7} load one, then save your own"));
        true
    }

    fn fx_slot(&self, track_idx: usize, slot: usize) -> Option<&crate::state::FxInstance> {
        self.nav.tracks.get(track_idx)?.fx_chain.get(slot)
    }

    /// What a preset of effect `slot` on track `track_idx` keeps: every
    /// control, and on a return that its wet/dry is the return's.
    pub(crate) fn fx_preset_block(&self, track_idx: usize, slot: usize) -> Option<(Vec<f32>, Option<PresetExtra>)> {
        let track = self.nav.tracks.get(track_idx)?;
        let params = track.fx_chain.get(slot)?.params.clone();
        let on_return = track.return_slot().is_some();
        Some((params, on_return.then(|| PresetExtra { mix_is_the_returns: true, ..PresetExtra::default() })))
    }

    /// Enter on an effect's preset or factory row: lay it on the slot the
    /// window was opened on, as one undo step.
    pub(crate) fn load_fx_preset_row(&mut self) {
        let modal = &self.nav.preset_modal;
        let Some((fx, slot)) = modal.effect else { return };
        let sound = match modal.row() {
            PresetRow::Preset(i) => Resolved::EffectPreset(fx, modal.entries[i].clone()),
            PresetRow::Factory(i) => Resolved::EffectFactory(fx, i),
            _ => return,
        };
        let track_idx = modal.track_idx;
        let before = self.nav.undo_checkpoint(UndoScope::TrackFx { track_idx });
        let laid = self.lay_fx_sound(track_idx, slot, &sound);
        self.nav.commit_undo(before, "load effect preset");
        if let Some(said) = laid {
            self.flash(said);
        }
    }

    /// `sound` — a factory sound or the player's preset of the slot's
    /// effect — onto effect `slot` of track `track_idx`: every control it
    /// sets, written the way a recall writes, and the slot named for it.
    /// No undo step of its own: the caller takes one for the whole load.
    /// A return keeps its slot's wet/dry all wet, and a preset saved on a
    /// return leaves the wet/dry it lands on alone. Answers what to say,
    /// `None` when nothing was laid and the bar has said why.
    pub(crate) fn lay_fx_sound(&mut self, track_idx: usize, slot: usize, sound: &Resolved) -> Option<String> {
        let (fx, was) = self.fx_slot(track_idx, slot).map(|i| (i.fx_type, i.params.clone()))?;
        let mut params = was.clone();
        let (name, keeps_mix) = match sound {
            Resolved::EffectFactory(_, index) => {
                let sounds = effects::of(fx)?;
                (sounds.recall)(*index, &mut params);
                ((sounds.name)(*index).0.to_string(), false)
            }
            Resolved::EffectPreset(_, name) => {
                let loaded = self.read_preset(fx, name, was.len())?;
                params = loaded.params;
                (name.clone(), loaded.extra.is_some_and(|e| e.mix_is_the_returns))
            }
            _ => return None,
        };
        let on_return = self.nav.tracks.get(track_idx).is_some_and(|t| t.return_slot().is_some());
        // Said only when the sound would have moved it.
        let mix = phosphor_app::fx::wet_dry_index(fx).filter(|&m| (on_return || keeps_mix) && params[m] != was[m]);
        if let Some(mix) = mix {
            params[mix] = was[mix];
        }
        let writes = super::inserts::changes(&was, &params);
        self.recall_fx_writes(writes, |app, control, value| app.write_fx_param(track_idx, slot, control, value));
        if let Some(instance) = self.nav.tracks.get_mut(track_idx).and_then(|t| t.fx_chain.get_mut(slot)) {
            instance.preset = SoundRef::of(sound);
        }
        let shown = phosphor_app::state::elide_right(&name, 20);
        let on = phosphor_app::state::elide_right(&fx.label(), 16);
        let said = match mix {
            Some(_) if on_return => "mix kept all wet (return)",
            Some(_) => "mix kept (saved on a return)",
            None => "u undoes",
        };
        Some(format!("{shown} on {on}, slot {} \u{00b7} {said}", slot + 1))
    }

    /// An effect's sound from the library or the favourites onto the
    /// cursor track: onto the effect the player is on when it is that kind,
    /// else onto a new one put where the effect menu puts it, as one undo
    /// step; the bar names the slot either way. `add` makes a new one
    /// whatever is there.
    pub(crate) fn load_effect_sound(&mut self, sound: &Resolved, add: bool) -> super::favourites::Opened {
        use super::favourites::Opened;
        let Some(fx) = sound.effect() else { return Opened::Nothing };
        let track_idx = self.nav.track_cursor;
        let Some(chain) = self.nav.tracks.get(track_idx).map(|t| &t.fx_chain) else {
            self.flash("no track here for an effect \u{00b7} Space a adds one");
            return Opened::Nothing;
        };
        // Only the effect the player is on — its panel open, or its row
        // under the rack's cursor — is loaded over: any other is a slot
        // they are not looking at, so a new one is added, as the browser
        // adds one.
        let focused = self.nav.clip_view.fx.slot.or_else(|| match self.nav.rack_slot_at(self.nav.clip_view.fx_cursor) {
            Some(crate::state::RackSlot::Audio(slot)) if self.nav.clip_view.focus == ClipViewFocus::FxPanel => Some(slot),
            _ => None,
        });
        let existing = focused.filter(|&s| !add && chain.get(s).is_some_and(|i| i.fx_type == fx));
        // A frozen track's inserts rest under its frozen audio: an effect
        // put on now would not be heard, so it asks to be unfrozen first.
        if self.ask_unfreeze_to_edit(track_idx) {
            return Opened::Nothing;
        }
        let before = self.nav.undo_checkpoint(UndoScope::TrackFx { track_idx });
        let (slot, added) = match existing {
            Some(slot) => (slot, false),
            None => {
                let outcome = self.nav.add_fx(fx);
                let slot = match &outcome {
                    phosphor_app::state::FxAdd::Added { slot, .. } => Some(*slot),
                    _ => None,
                };
                // Says where it went, or why it could not.
                self.apply_fx_add(outcome);
                let Some(slot) = slot else {
                    self.nav.commit_undo(before, "add effect");
                    return Opened::Nothing;
                };
                (slot, true)
            }
        };
        let laid = self.lay_fx_sound(track_idx, slot, sound);
        self.nav.commit_undo(before, "load effect sound");
        let Some(said) = laid else { return Opened::Nothing };
        self.flash(said);
        if added {
            self.close_sound_lists();
            // A vocoder on a synth asks for its voice, as the menu's does.
            if fx == FxType::Vocoder {
                self.offer_voice_track(slot);
            }
            return Opened::Added;
        }
        Opened::Here
    }
}
