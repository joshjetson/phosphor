//! App methods: user presets.
//!
//! The browser is opened with Space+W, or `w` on an instrument's panel. It
//! reads and writes `<app dir>/presets/<instrument>.json` from the UI
//! thread; the audio thread never sees a file. Applying a preset goes out
//! as one `SetParameter` per control down the same command channel a knob
//! turn uses — or, for a plugin whose preset keeps the plugin's own state,
//! as the plugin rebuilt from that state, the way an undo brings one back.
//!
//! A preset is found by its name, never by a row: the window lists A to Z
//! and narrows as `/` is typed, and the file is in the order presets were
//! saved, so a row is a place in neither.

use super::*;
use crate::state::undo::StateSlice;
use phosphor_app::preset::{self, LoadedPreset, PresetError, StoreOutcome};
use phosphor_app::sound_ref::SoundRef;

impl App {
    /// Where preset banks live. `None` when the environment names no home
    /// directory at all, in which case presets are unavailable rather than
    /// written somewhere arbitrary.
    fn preset_dir(&self) -> Option<&std::path::Path> {
        self.preset_dir.as_deref()
    }

    /// Open the preset browser for the track under the cursor.
    pub(crate) fn open_preset_browser(&mut self) {
        use crate::debug_log as dbg;

        let track_idx = self.nav.track_cursor;
        let Some(instrument) = self.presets_for(track_idx) else { return };
        // `presets_for` read the bank; open on it, standing on the preset
        // the track plays when it plays one.
        self.nav.preset_modal.open = true;
        let playing = self.nav.tracks.get(track_idx).and_then(|t| t.preset.clone());
        if let Some(row) = playing.and_then(|name| self.nav.preset_modal.preset_row(&name)) {
            self.nav.preset_modal.cursor = row;
        }
        dbg::user(&format!(
            "preset browser: {:?}, {} saved",
            instrument,
            self.nav.preset_modal.entries.len()
        ));
        self.show_kit_section();
    }

    /// Aim the preset browser's state at track `track_idx`'s bank, read A
    /// to Z, without opening it: the browser opens on it, and `W` saves
    /// through it. Says why and answers `None` where there is no bank.
    fn presets_for(&mut self, track_idx: usize) -> Option<InstrumentType> {
        let Some(instrument) = self.nav.tracks.get(track_idx).and_then(|t| t.instrument_type) else {
            self.flash("presets: select an instrument track first");
            return None;
        };
        if instrument == InstrumentType::External {
            self.flash("an external synth keeps its sounds on the synth");
            return None;
        }
        let Some(dir) = self.preset_dir().map(std::path::Path::to_path_buf) else {
            self.flash("presets: no home directory, nowhere to keep them");
            return None;
        };
        let (names, error) = bank_names(&dir, instrument.into());
        self.nav.preset_modal.show(instrument, track_idx, names);
        self.nav.preset_modal.error = error;
        self.nav.preset_modal.open = false;
        Some(instrument)
    }

    /// Enter on the save row: ask for a name.
    pub(crate) fn request_preset_name(&mut self) {
        if self.nav.preset_modal.error.is_some() {
            self.flash("presets: fix the bank file before saving over it");
            return;
        }
        self.nav.input_modal.open_preset_name();
    }

    /// `W` on an instrument's panel: save the sound as a preset without the
    /// window — over the preset the track plays, after asking, or under a
    /// new name.
    pub(crate) fn quick_save_preset(&mut self) {
        let track_idx = self.nav.track_cursor;
        if self.presets_for(track_idx).is_none() {
            return;
        }
        match self.nav.tracks.get(track_idx).and_then(|t| t.preset.clone()) {
            Some(name) if self.nav.preset_modal.error.is_none() => {
                let msg = format!("Save over preset '{name}'?  y/n");
                self.nav.preset_modal.pending_name = name;
                self.nav.confirm_modal.show(ConfirmKind::OverwritePreset, &msg);
            }
            _ => self.request_preset_name(),
        }
    }

    /// A name came back from the input modal. Confirm first if it is taken.
    pub(crate) fn request_preset_save(&mut self, name: &str) {
        let name = name.trim().to_string();
        if name.is_empty() {
            self.flash("presets: a preset needs a name");
            return;
        }

        let Some(owner) = self.nav.preset_modal.owner() else { return };
        let Some(dir) = self.preset_dir().map(std::path::Path::to_path_buf) else { return };

        let taken = preset::load_bank(&dir, owner)
            .map(|bank| bank.find(&name).is_some())
            .unwrap_or(false);

        if taken {
            // Overwriting is how a name behaves like a slot rather than a
            // label, but it destroys a sound the player kept, so it asks.
            let msg = format!("Overwrite preset '{name}'?  y/n");
            self.nav.preset_modal.pending_name = name;
            self.nav.confirm_modal.show(ConfirmKind::OverwritePreset, &msg);
        } else {
            self.do_save_preset(&name);
        }
    }

    /// Write the track's current panel — or the effect's, when the window
    /// is open on one — into the bank under `name`.
    pub(crate) fn do_save_preset(&mut self, name: &str) {
        use crate::debug_log as dbg;

        let Some(owner) = self.nav.preset_modal.owner() else { return };
        let Some(dir) = self.preset_dir().map(std::path::Path::to_path_buf) else { return };
        let track_idx = self.nav.preset_modal.track_idx;
        let effect = self.nav.preset_modal.effect;
        let block = match effect {
            Some((_, slot)) => self.fx_preset_block(track_idx, slot).ok_or_else(|| "that effect is gone".to_string()),
            None => self.nav.tracks.get(track_idx).ok_or_else(|| "that track is gone".to_string()).and_then(|track| {
                Ok((track.synth_params.clone(), preset_extra(track)?))
            }),
        };
        let (params, extra) = match block {
            Ok(block) => block,
            Err(e) => {
                self.flash(format!("preset not saved: {e}"));
                return;
            }
        };

        // Re-read rather than trusting the list the modal is showing: the
        // modal only kept names, and the bank is a file another instance of
        // the application could have written since it was opened.
        let mut bank = match preset::load_bank(&dir, owner) {
            Ok(b) => b,
            Err(e) => {
                self.flash(format!("preset save failed: {e}"));
                return;
            }
        };

        let outcome = match bank.store_with(name, owner, &params, extra) {
            Ok(o) => o,
            Err(e) => {
                self.flash(format!("preset not saved: {e}"));
                return;
            }
        };

        if let Err(e) = preset::save_bank(&dir, owner, &bank) {
            self.flash(format!("preset save failed: {e}"));
            return;
        }

        let name = name.trim();
        // The panel is that preset now: its name reads on the patch
        // control — or the effect's title — and `W` saves over it.
        let sound = self.nav.preset_modal.sound_of(name);
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            match effect {
                Some((_, slot)) => {
                    if let Some(instance) = track.fx_chain.get_mut(slot) {
                        instance.preset = sound;
                    }
                }
                None => track.preset = Some(name.to_string()),
            }
        }
        self.nav.preset_modal.set_entries(bank.sorted_names());
        self.nav.preset_modal.cursor = self.nav.preset_modal.preset_row(name).unwrap_or(0);
        self.nav.preset_modal.pending_name.clear();

        let verb = match outcome {
            StoreOutcome::Added => "saved",
            StoreOutcome::Replaced => "overwrote",
        };
        dbg::system(&format!("preset {verb}: '{name}' ({} controls)", params.len()));
        self.flash(format!("preset {verb}: {name}"));
    }

    /// Enter on a preset row: load it onto the track the browser was
    /// opened on.
    pub(crate) fn load_selected_preset(&mut self) {
        if self.nav.preset_modal.effect.is_some() {
            return self.load_fx_preset_row();
        }
        let Some(name) = self.nav.preset_modal.selected_name().map(str::to_string) else { return };
        let track_idx = self.nav.preset_modal.track_idx;
        self.load_preset_onto(track_idx, &name);
    }

    /// Load the preset called `name` from the bank of track `track_idx`'s
    /// instrument onto it, as one undo step. Answers whether it loaded;
    /// when it did not, the bottom bar has said why.
    pub(crate) fn load_preset_onto(&mut self, track_idx: usize, name: &str) -> bool {
        let Some(instrument) = self.nav.tracks.get(track_idx).and_then(|t| t.instrument_type) else { return false };
        let Some(want_count) = self.nav.tracks.get(track_idx).map(|t| t.synth_params.len()) else {
            return false;
        };
        let Some(loaded) = self.read_preset(instrument, name, want_count) else { return false };

        let plugin = loaded.extra.as_ref().and_then(|e| e.plugin.clone()).filter(|_| instrument.plugin().is_some());
        match plugin {
            Some(plugin) => {
                if !self.rebuild_plugin_preset(track_idx, name, &loaded, &plugin) {
                    return false;
                }
            }
            None => self.apply_preset(track_idx, name, &loaded),
        }
        self.say_preset_loaded(name, &loaded);
        // Last, so a row that could not follow the kit is what is said.
        self.send_kit_rows(track_idx);
        true
    }

    /// The preset called `name` from the bank of `owner` — an instrument,
    /// or an effect — checked against a panel of `want_count` controls, or
    /// `None`, the bottom bar having said why.
    pub(crate) fn read_preset(&mut self, owner: impl Into<preset::Owner>, name: &str, want_count: usize) -> Option<LoadedPreset> {
        let owner = owner.into();
        let dir = self.preset_dir()?.to_path_buf();
        let bank = match preset::load_bank(&dir, owner) {
            Ok(b) => b,
            Err(e) => {
                self.flash(format!("preset load failed: {e}"));
                return None;
            }
        };
        let Some(result) = bank.params_named(name, owner, want_count) else {
            let shown = phosphor_app::state::elide_right(name, 24);
            self.flash(format!("preset '{shown}' is gone \u{00b7} renamed or deleted"));
            return None;
        };
        match result {
            Ok(p) => Some(p),
            Err(e) => {
                // Same shape as a session whose parameter block does not fit
                // the instrument: say so and change nothing. Loading a block
                // of the wrong length or the wrong order produces a plausible
                // sound that is not the one that was saved, with nothing on
                // screen to say it happened.
                tracing::warn!("preset '{name}': {e} — not loaded");
                let detail = match &e {
                    PresetError::LayoutMismatch { .. } => {
                        "saved against an older panel layout".to_string()
                    }
                    other => other.to_string(),
                };
                // "not loaded" leads, because the bottom bar is narrow and a
                // message whose first half is a preset name reads, when it is
                // cut off, as though the preset loaded.
                self.flash(format!("not loaded: '{name}' \u{2014} {detail}"));
                None
            }
        }
    }

    /// The plugin, with the state preset `name` keeps of it, ready to build
    /// a track from — `None` when the preset keeps no state.
    pub(crate) fn preset_plugin_slot(&self, instrument: InstrumentType, name: &str) -> Option<phosphor_app::plugins::PluginSlot> {
        let bank = preset::load_bank(self.preset_dir()?, instrument).ok()?;
        let plugin = bank.presets.get(bank.find(name)?)?.extra.as_ref()?.plugin.as_ref()?;
        Some(plugin.slot())
    }

    /// A track just made, given preset `name` before its add step is taken:
    /// no step of its own — the add is the one. Answers whether it loaded.
    pub(crate) fn lay_preset_on_new(&mut self, track_idx: usize, name: &str) -> bool {
        let Some(track) = self.nav.tracks.get(track_idx) else { return false };
        let (Some(instrument), want_count) = (track.instrument_type, track.synth_params.len()) else { return false };
        let Some(loaded) = self.read_preset(instrument, name, want_count) else { return false };
        self.lay_preset(track_idx, name, &loaded);
        self.reconcile_wavetables();
        self.push_params_to_audio(track_idx);
        true
    }

    /// Lay a loaded preset over the track's panel: one undo step, sent the
    /// way a knob turn is.
    fn apply_preset(&mut self, track_idx: usize, name: &str, loaded: &LoadedPreset) {
        // A drum sequencer's rows follow the kit a preset names, and come
        // back with it on undo.
        let undo_before = self.nav.undo_checkpoint(self.nav.panel_undo_scope(track_idx, None));
        let kit = self.nav.rows_kit(track_idx);
        self.lay_preset(track_idx, name, loaded);
        self.reconcile_wavetables();
        self.nav.follow_kit_rows(track_idx, kit);
        // A whole panel in one keypress is one step — and never folded into
        // a knob sweep beside it.
        self.nav.commit_undo(undo_before, "load preset");
        self.push_params_to_audio(track_idx);
    }

    /// The preset on the track's state, nothing sent: what a load and a
    /// new track with a preset both do to the track.
    fn lay_preset(&mut self, track_idx: usize, name: &str, loaded: &LoadedPreset) {
        let Some(track) = self.nav.tracks.get_mut(track_idx) else { return };
        track.synth_params.copy_from_slice(&loaded.params);
        // A recalled sound is no turn of a knob: the lanes on its
        // controls stay in charge, as in Ableton.
        track.automation.forget_seen();
        // A preset is a sound, and a Drum Rack's preset names one of its
        // machines: loading it over a kit of the player's own plays the
        // machine it names. The kit is a knob step (or an undo) away.
        track.kit = None;
        track.preset = Some(name.to_string());
        // A wavetable preset's drawn curves and own tables come with
        // it; one without plays the defaults.
        phosphor_app::wavetable::saved::apply_preset_extra(track, loaded.extra.as_ref());
    }

    /// A plugin's preset that keeps the plugin's own state: a plugin takes
    /// its state when it is made, so the plugin is built again from it and
    /// swapped into the same track's slot — the track, its clips, its mixer
    /// id and the clip view all stay; only this track's notes end. One step,
    /// undone by the same swap back to the plugin as it was heard. Answers
    /// whether it loaded; when it did not, the bar has said why.
    fn rebuild_plugin_preset(
        &mut self,
        track_idx: usize,
        name: &str,
        loaded: &LoadedPreset,
        plugin: &phosphor_app::plugins::session::SessionPlugin,
    ) -> bool {
        let Some(old) = self.nav.tracks.get(track_idx).map(|t| t.with_plugins_read()) else { return false };
        // A take on this track is made by this plugin: swapping it would cut
        // the take off mid-note.
        if old.armed && self.recording_rolls() {
            self.flash("stop recording first \u{00b7} then load the preset");
            return false;
        }
        let before = StateSlice::PluginSound {
            track_idx,
            params: old.synth_params.clone(),
            preset: old.preset.clone(),
            plugin: old.plugin.clone().unwrap_or_default(),
        };
        if let Err(why) = self.swap_plugin_sound(track_idx, &loaded.params, Some(name.to_string()), &plugin.slot()) {
            self.flash(why);
            return false;
        }
        let Some(track) = self.nav.tracks.get(track_idx) else { return false };
        let after = StateSlice::PluginSound {
            track_idx,
            params: track.synth_params.clone(),
            preset: track.preset.clone(),
            plugin: track.plugin.clone().unwrap_or_default(),
        };
        self.nav.push_undo_step(before, after, "load preset");
        true
    }

    /// Build track `track_idx`'s plugin again from `slot`'s state and swap
    /// it into the track's own slot, built here and sent ready, the old one
    /// handed back to be let go off the audio thread. The panel is read back
    /// from the plugin, its state being the truth. Refused, with nothing
    /// changed, when the plugin will not load from that state: a working
    /// track is never turned into a silent red one by a sound.
    pub(crate) fn swap_plugin_sound(
        &mut self,
        track_idx: usize,
        params: &[f32],
        preset: Option<String>,
        slot: &phosphor_app::plugins::PluginSlot,
    ) -> Result<(), String> {
        use phosphor_app::plugins;
        let Some(track) = self.nav.tracks.get(track_idx) else { return Err("that track is gone".into()) };
        let (Some(instrument), Some(track_id)) = (track.instrument_type, track.mixer_id) else {
            return Err("that track plays no plugin".into());
        };
        let Some(id) = instrument.plugin() else { return Err("that track plays no plugin".into()) };
        let was = plugins::why_missing(id);
        let built = plugins::build::instrument(id, Some(slot));
        let Some(key) = built.key else {
            // The failed build marked the plugin missing; the track that
            // plays it still does.
            plugins::set_missing(id, was);
            let plugin = phosphor_app::state::elide_right(&instrument.label(), 20);
            return Err(format!("{plugin} would not take that sound \u{00b7} nothing changed"));
        };
        self.send_built(|out| out.push(MixerCommand::SetInstrument { track_id, instrument: built.engine }));
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.plugin = Some(plugins::PluginSlot { live: None, ..slot.clone() });
            track.synth_params = params.to_vec();
            track.preset = preset;
            track.automation.forget_seen();
            plugins::build::attach_instrument(track, Some(key), false);
        }
        let track = &self.nav.tracks[track_idx];
        self.send_built(|out| phosphor_app::lfo::after_instrument(track, instrument, out));
        // The engine let go of the lanes on the old plugin's controls.
        self.resend_automation(track_idx);
        Ok(())
    }

    /// The bottom bar after a load: the name, and whatever about the
    /// load the player would never otherwise find out.
    fn say_preset_loaded(&mut self, name: &str, loaded: &LoadedPreset) {
        use crate::debug_log as dbg;
        // Both notes are about the same thing — a patch that may not be the one
        // the preset named — and the bottom bar is the only place the player
        // would ever find that out. Same wording as a session load, because it
        // is the same defect: a selector stored as a fraction of a bank that
        // has since changed size.
        for (param, wanted, given) in &loaded.clamped {
            tracing::warn!(
                "preset '{name}': control {param} was at position {wanted}, which this \
                 build no longer has — loading {given}"
            );
        }
        let note = if loaded.retired_kit.is_some() {
            // Said on a line of its own, below.
            ""
        } else if loaded.legacy_selectors {
            " (older format: check the patch)"
        } else if !loaded.clamped.is_empty() {
            " (a patch it names is no longer in the bank)"
        } else {
            ""
        };

        dbg::system(&format!(
            "preset loaded: '{name}' ({} controls){note}",
            loaded.params.len()
        ));
        // A retired kit has the line to itself, as on a session load.
        let line = phosphor_app::discrete::retired_note(loaded.retired_kit.as_slice())
            .unwrap_or_else(|| format!("preset loaded: {name}{note}"));
        self.flash(line);
    }

    /// `d` on a preset row: confirm, then delete. A starred preset says so:
    /// its favourite will show red.
    pub(crate) fn request_preset_delete(&mut self) {
        if self.refuse_factory_row("deleted") {
            return;
        }
        let Some(name) = self.nav.preset_modal.selected_name().map(str::to_string) else { return };
        let starred = self.nav.preset_modal.sound_of(&name).is_some_and(|sound| self.nav.favourites().contains(&sound));
        let msg = if starred {
            let shown = phosphor_app::state::elide_right(&name, 26);
            format!("Delete starred preset '{shown}'?  y/n")
        } else {
            format!("Delete preset '{name}'?  y/n")
        };
        self.nav.preset_modal.pending_name = name;
        self.nav.confirm_modal.show(ConfirmKind::DeletePreset, &msg);
    }

    /// Remove the preset the confirmation was raised for.
    ///
    /// By name rather than by row: the row is a position in a list read when
    /// the modal opened, and the bank is a file. The name is what the player
    /// was asked about.
    pub(crate) fn do_delete_preset(&mut self) {
        use crate::debug_log as dbg;

        let name = std::mem::take(&mut self.nav.preset_modal.pending_name);
        let Some(owner) = self.nav.preset_modal.owner() else { return };
        let Some(dir) = self.preset_dir().map(std::path::Path::to_path_buf) else { return };

        let mut bank = match preset::load_bank(&dir, owner) {
            Ok(b) => b,
            Err(e) => {
                self.flash(format!("preset delete failed: {e}"));
                return;
            }
        };

        let Some(index) = bank.find(&name) else {
            self.flash(format!("preset '{name}' is already gone"));
            return;
        };
        bank.remove(index);

        if let Err(e) = preset::save_bank(&dir, owner, &bank) {
            self.flash(format!("preset delete failed: {e}"));
            return;
        }

        self.nav.preset_modal.set_entries(bank.sorted_names());
        dbg::system(&format!("preset deleted: '{name}'"));
        self.flash(format!("preset deleted: {name}"));
    }

    /// `n` on a preset row: ask for its new name.
    pub(crate) fn request_preset_rename(&mut self) {
        if self.nav.preset_modal.error.is_some() {
            self.flash("presets: fix the bank file before changing it");
            return;
        }
        if self.refuse_factory_row("renamed") {
            return;
        }
        let Some(name) = self.nav.preset_modal.selected_name().map(str::to_string) else {
            self.flash("n renames a preset \u{00b7} move onto one");
            return;
        };
        self.nav.preset_modal.pending_name.clone_from(&name);
        self.nav.input_modal.open_named(InputModalKind::PresetRename, &name);
    }

    /// The new name came back: rename the preset in its bank, and its star
    /// and every track reading as it follow.
    pub(crate) fn do_rename_preset(&mut self, to: &str) {
        let from = std::mem::take(&mut self.nav.preset_modal.pending_name);
        let Some(owner) = self.nav.preset_modal.owner() else { return };
        let Some(dir) = self.preset_dir().map(std::path::Path::to_path_buf) else { return };
        let mut bank = match preset::load_bank(&dir, owner) {
            Ok(b) => b,
            Err(e) => return self.flash(format!("preset rename failed: {e}")),
        };
        if let Err(e) = bank.rename(&from, to) {
            return self.flash(format!("not renamed: {e}"));
        }
        if let Err(e) = preset::save_bank(&dir, owner, &bank) {
            return self.flash(format!("preset rename failed: {e}"));
        }
        let to = to.trim();
        match owner {
            preset::Owner::Instrument(instrument) => {
                self.nav.favourites_mut().rename_preset(instrument, &from, to);
                for track in self.nav.tracks.iter_mut().filter(|t| t.instrument_type == Some(instrument)) {
                    if track.preset.as_deref() == Some(from.as_str()) {
                        track.preset = Some(to.to_string());
                    }
                }
            }
            // Its star, and every slot loaded from it on every track.
            preset::Owner::Effect(fx) => {
                let (old, new) = (SoundRef::effect_preset(fx, &from), SoundRef::effect_preset(fx, to));
                self.nav.favourites_mut().rename(&old, new.clone());
                for instance in self.nav.tracks.iter_mut().flat_map(|t| t.fx_chain.iter_mut()) {
                    if instance.preset.as_ref() == Some(&old) {
                        instance.preset = Some(new.clone());
                    }
                }
            }
        }
        self.nav.preset_modal.set_entries(bank.sorted_names());
        self.nav.preset_modal.cursor = self.nav.preset_modal.preset_row(to).unwrap_or(0);
        self.say_favourites_error();
        self.flash(format!("preset renamed: {to}"));
    }

    /// Push a track's whole parameter block to the audio thread.
    pub(crate) fn push_params_to_audio(&self, track_idx: usize) {
        let Some(params) = self.nav.tracks.get(track_idx).map(|t| t.synth_params.clone()) else {
            return;
        };
        self.send_params_to_slot(track_idx, &params);
    }

    /// Push a whole parameter block into a track's plugin slot.
    ///
    /// One `SetParameter` per control down the mixer command channel — the
    /// same path a knob turn and a session load take. Nothing here allocates
    /// or blocks on the audio side: the mixer drains the queue at the top of
    /// its callback and calls `set_parameter` on the plugin.
    ///
    /// The block is a parameter rather than the track's own because the slot
    /// does not always hold the track's instrument: source mode lends it to
    /// whatever a pad is being recorded from, and that instrument's panel
    /// lives on the mode. See [`App::commit_source_panel`].
    pub(crate) fn send_params_to_slot(&self, track_idx: usize, params: &[f32]) {
        let Some(mixer_id) = self.nav.tracks.get(track_idx).and_then(|t| t.mixer_id) else {
            return;
        };
        self.send_built(|out| engine_build::params(mixer_id, params, out));
    }
}

/// A bank's preset names A to Z — or, when its file is there and does not
/// parse, none and why. The window opens anyway so the player can see which
/// file is at fault, but with saving refused: writing would replace a file
/// that could not be read, which is the one way to lose a whole bank.
pub(crate) fn bank_names(dir: &std::path::Path, owner: preset::Owner) -> (Vec<String>, Option<String>) {
    match preset::load_bank(dir, owner) {
        Ok(bank) => (bank.sorted_names(), None),
        Err(e) => {
            let path = preset::bank_path(dir, owner);
            tracing::warn!("preset bank unreadable: {} — {e}", path.display());
            let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            (Vec::new(), Some(format!("{file} is unreadable")))
        }
    }
}

/// What a preset keeps of `track` beyond its knobs: a wavetable synth's
/// drawn curves and own tables, a plugin's own state read back from the
/// live plugin — or `None` with nothing to keep.
fn preset_extra(track: &crate::state::TrackState) -> Result<Option<preset::PresetExtra>, String> {
    let extra = phosphor_app::wavetable::saved::preset_extra(track)?;
    let Some(id) = track.instrument_type.and_then(InstrumentType::plugin) else { return Ok(extra) };
    let read = track.with_plugins_read();
    let plugin = phosphor_app::plugins::session::SessionPlugin::from_slot(id, read.plugin.as_ref());
    Ok(Some(preset::PresetExtra { plugin, ..extra.unwrap_or_default() }))
}
