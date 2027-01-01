//! Effect presets, driven as a player drives them: `w` on an effect in the
//! rack, the save row, a typed name, Enter on a preset — in one song and in
//! the next — the factory rows, a return, the effects browser's open rows,
//! the library and the stars, and the smallest screen.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::paths::ScratchDir;
    use phosphor_app::sound_ref::{Resolved, SoundRef};
    use phosphor_app::sound_search::Kind;
    use phosphor_app::state::fx_browser::Entry;
    use phosphor_dsp::fx::reverb::{PARAM_ALGORITHM, PARAM_DECAY_S, PARAM_MIX};

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{pick_fx, press, press_shift, screen, type_line};

    /// A song with one synth track, its presets kept in `dir`.
    fn song(dir: &ScratchDir) -> App {
        let mut app = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.preset_dir = Some(dir.join("presets"));
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_cursor = 0;
        let _ = app.drain_mixer_commands();
        app
    }

    /// `fx` added to the cursor track through the browser, the rack's
    /// cursor left on it. Answers its slot.
    fn add(app: &mut App, fx: FxType) -> usize {
        app.nav.open_rack_here();
        if !app.nav.fx_menu.open {
            press(app, KeyCode::Char('a'));
        }
        pick_fx(app, Entry::Fx(fx));
        press(app, KeyCode::Enter);
        let track = &app.nav.tracks[app.nav.track_cursor];
        let slot = track.fx_chain.iter().position(|i| i.fx_type == fx).expect("the effect was not added");
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_cursor = track.midi_fx.len() + slot;
        slot
    }

    fn slot_params(app: &App, slot: usize) -> Vec<f32> {
        app.nav.tracks[app.nav.track_cursor].fx_chain[slot].params.clone()
    }

    fn flash(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    /// The window's cursor onto the row called `name`.
    fn row_onto(app: &mut App, name: &str) {
        let modal = &app.nav.preset_modal;
        let at = (0..modal.item_count()).find(|&r| match modal.row_at(r) {
            PresetRow::Preset(i) => modal.entries[i] == name,
            PresetRow::Factory(i) => modal.factory[i] == name,
            _ => false,
        });
        let at = at.unwrap_or_else(|| panic!("no row called {name}"));
        while app.nav.preset_modal.cursor < at {
            press(app, KeyCode::Char('j'));
        }
    }

    /// `w` in the rack, the save row, a name: the reverb's settings are in
    /// its own bank. A second song loads them onto its own reverb as one
    /// undo step, and the slot reads as the preset.
    #[test]
    fn saved_in_one_song_loaded_in_the_next() {
        let dir = ScratchDir::new("phosphor-fx-presets-two-songs");
        let mut first = song(&dir);
        let slot = add(&mut first, FxType::Reverb);
        first.set_fx_param(0, slot, PARAM_DECAY_S, 4.5);
        first.set_fx_param(0, slot, PARAM_ALGORITHM, 2.0);
        press(&mut first, KeyCode::Char('w'));
        assert!(first.nav.preset_modal.open, "w in the rack opened no window: {}", flash(&first));
        assert_eq!(first.nav.preset_modal.effect, Some((FxType::Reverb, slot)));
        press(&mut first, KeyCode::Enter);
        type_line(&mut first, "long hall");
        press(&mut first, KeyCode::Enter);
        assert!(dir.join("presets").join("fx-reverb.json").exists(), "{}", flash(&first));
        let saved = slot_params(&first, slot);
        assert_eq!(first.nav.tracks[0].fx_chain[slot].preset, Some(SoundRef::effect_preset(FxType::Reverb, "long hall")));

        let mut second = song(&dir);
        let slot = add(&mut second, FxType::Reverb);
        let fresh = slot_params(&second, slot);
        assert_ne!(fresh, saved);
        press(&mut second, KeyCode::Char('w'));
        row_onto(&mut second, "long hall");
        let steps = second.nav.undo_stack.done().len();
        press(&mut second, KeyCode::Enter);
        assert_eq!(slot_params(&second, slot), saved, "{}", flash(&second));
        assert_eq!(second.nav.undo_stack.done().len(), steps + 1, "a load took more than one step");
        press(&mut second, KeyCode::Esc);
        second.perform_undo();
        assert_eq!(slot_params(&second, slot), fresh, "undo did not take the preset back");
    }

    /// The factory rows load every control and stay as they are: `d` and
    /// `n` on one say so and change nothing.
    #[test]
    fn a_factory_preset_loads_and_is_read_only() {
        let dir = ScratchDir::new("phosphor-fx-presets-factory");
        let mut app = song(&dir);
        let slot = add(&mut app, FxType::Reverb);
        press(&mut app, KeyCode::Char('w'));
        row_onto(&mut app, "big hall");
        press(&mut app, KeyCode::Enter);
        let params = slot_params(&app, slot);
        assert_eq!(params[PARAM_ALGORITHM], 2.0);
        assert_eq!(params[PARAM_DECAY_S], 3.2);
        assert_eq!(app.nav.tracks[0].fx_chain[slot].preset, SoundRef::effect_factory(FxType::Reverb, 1));
        press(&mut app, KeyCode::Char('d'));
        assert!(!app.nav.confirm_modal.open, "d asked to delete a factory preset");
        assert!(flash(&app).contains("can't be deleted"), "{}", flash(&app));
        press(&mut app, KeyCode::Char('n'));
        assert!(flash(&app).contains("can't be renamed"), "{}", flash(&app));
        // Starred from the window, and the star is the favourites' own.
        press(&mut app, KeyCode::Char('*'));
        assert!(app.nav.favourites().contains(&SoundRef::effect_factory(FxType::Reverb, 1).unwrap()));
    }

    /// On a return the wet/dry stays all wet; a preset saved there keeps
    /// the wet/dry of the insert it is later loaded onto.
    #[test]
    fn a_return_keeps_its_reverb_all_wet() {
        let dir = ScratchDir::new("phosphor-fx-presets-return");
        let mut app = song(&dir);
        let ret = app.nav.tracks.iter().position(|t| t.return_slot().is_some()).expect("a return");
        app.nav.track_cursor = ret;
        app.nav.open_rack_here();
        let slot = app.nav.tracks[ret].fx_chain.iter().position(|i| i.fx_type == FxType::Reverb).expect("return A's reverb");
        app.nav.clip_view.fx_cursor = slot;
        assert_eq!(slot_params(&app, slot)[PARAM_MIX], 100.0);
        press(&mut app, KeyCode::Char('w'));
        row_onto(&mut app, "small room");
        press(&mut app, KeyCode::Enter);
        assert_eq!(slot_params(&app, slot)[PARAM_MIX], 100.0, "the return's mix moved");
        assert_eq!(slot_params(&app, slot)[PARAM_ALGORITHM], 1.0, "the room did not load");
        assert!(flash(&app).contains("all wet"), "{}", flash(&app));
        // Saved there with `W`, which asks a name when the slot plays a
        // factory preset.
        press(&mut app, KeyCode::Esc);
        press_shift(&mut app, 'W');
        type_line(&mut app, "ret room");
        press(&mut app, KeyCode::Enter);
        // Onto a track's insert: its own mix stays.
        app.nav.track_cursor = 0;
        let insert = add(&mut app, FxType::Reverb);
        let mix = slot_params(&app, insert)[PARAM_MIX];
        press(&mut app, KeyCode::Char('w'));
        row_onto(&mut app, "ret room");
        press(&mut app, KeyCode::Enter);
        assert_eq!(slot_params(&app, insert)[PARAM_MIX], mix, "a return's mix drowned the insert");
        assert_eq!(slot_params(&app, insert)[PARAM_ALGORITHM], 1.0);
    }

    /// `W` on an effect loaded from the player's preset saves over it,
    /// after asking.
    #[test]
    fn w_saves_over_after_asking() {
        let dir = ScratchDir::new("phosphor-fx-presets-save-over");
        let mut app = song(&dir);
        let slot = add(&mut app, FxType::Delay);
        press_shift(&mut app, 'W');
        type_line(&mut app, "tight");
        press(&mut app, KeyCode::Enter);
        app.set_fx_param(0, slot, phosphor_dsp::fx::delay::PARAM_MIX, 40.0);
        press_shift(&mut app, 'W');
        assert!(app.nav.confirm_modal.open, "W did not ask before saving over");
        press(&mut app, KeyCode::Char('y'));
        let bank = phosphor_app::preset::load_bank(&dir.join("presets"), FxType::Delay).unwrap();
        let loaded = bank.params_named("tight", FxType::Delay, slot_params(&app, slot).len()).unwrap().unwrap();
        assert_eq!(loaded.params[phosphor_dsp::fx::delay::PARAM_MIX], 40.0);
        assert_eq!(bank.presets.len(), 1);
    }

    /// `w` on the reverb in the effects browser opens its presets under it;
    /// Enter on one adds the reverb already set to it, as one undo step.
    #[test]
    fn the_browser_adds_an_effect_with_a_preset() {
        let dir = ScratchDir::new("phosphor-fx-presets-browser");
        let mut app = song(&dir);
        app.nav.open_rack_here();
        if !app.nav.fx_menu.open {
            press(&mut app, KeyCode::Char('a'));
        }
        pick_fx(&mut app, Entry::Fx(FxType::Reverb));
        // `l` keeps its meaning: the column, never the presets.
        press(&mut app, KeyCode::Char('l'));
        assert!(app.nav.fx_menu.unfolded.is_none(), "l opened the presets");
        press(&mut app, KeyCode::Char('w'));
        assert!(app.nav.fx_menu.unfolded.is_some(), "w opened no presets");
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.fx_menu.preset().map(|p| p.0.clone()).as_deref(), Some("big hall"));
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("big hall") && shown.contains("factory preset"), "{shown}");
        let steps = app.nav.undo_stack.done().len();
        press(&mut app, KeyCode::Enter);
        let reverb = app.nav.tracks[0].fx_chain.iter().find(|i| i.fx_type == FxType::Reverb).expect("no reverb added");
        assert_eq!(reverb.params[PARAM_ALGORITHM], 2.0, "added without its preset");
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "not one undo step");
        app.perform_undo();
        assert!(app.nav.tracks[0].fx_chain.is_empty());
        // w again folds them, the cursor back on the reverb.
        press(&mut app, KeyCode::Char('a'));
        pick_fx(&mut app, Entry::Fx(FxType::Reverb));
        press(&mut app, KeyCode::Char('w'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('w'));
        assert!(app.nav.fx_menu.unfolded.is_none());
        assert_eq!(app.nav.fx_menu.entry(), Entry::Fx(FxType::Reverb));
    }

    /// The player's effect presets are in the library, star, and Enter
    /// puts one on that effect on the track.
    #[test]
    fn the_library_finds_and_stars_them() {
        let dir = ScratchDir::new("phosphor-fx-presets-library");
        let mut app = song(&dir);
        let slot = add(&mut app, FxType::Delay);
        app.set_fx_param(0, slot, phosphor_dsp::fx::delay::PARAM_MIX, 55.0);
        press_shift(&mut app, 'W');
        type_line(&mut app, "wet echo");
        press(&mut app, KeyCode::Enter);
        app.set_fx_param(0, slot, phosphor_dsp::fx::delay::PARAM_MIX, 10.0);
        press(&mut app, KeyCode::Char(' '));
        press_shift(&mut app, 'L');
        type_line(&mut app, "wet echo");
        let entry = app.nav.library.selected().cloned().expect("nothing found");
        assert_eq!(entry.kind, Kind::EffectPreset);
        assert_eq!(entry.target, Resolved::EffectPreset(FxType::Delay, "wet echo".into()));
        press(&mut app, KeyCode::Char('*'));
        assert!(app.nav.favourites().contains(&SoundRef::effect_preset(FxType::Delay, "wet echo")));
        press(&mut app, KeyCode::Enter);
        assert_eq!(slot_params(&app, slot)[phosphor_dsp::fx::delay::PARAM_MIX], 55.0, "{}", flash(&app));
        assert_eq!(app.nav.tracks[0].fx_chain.len(), 1, "a second delay was added");
        // A factory one the library finds too, by name.
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char(' '));
        press_shift(&mut app, 'L');
        type_line(&mut app, "slapback");
        let entry = app.nav.library.selected().cloned().expect("nothing found");
        assert_eq!(entry.target, Resolved::EffectFactory(FxType::Delay, 0));
    }

    /// The window on an effect at 60×16: its title, a factory row, the
    /// keys — and nothing falls off the screen.
    #[test]
    fn the_window_fits_the_smallest_screen() {
        let dir = ScratchDir::new("phosphor-fx-presets-small");
        let mut app = song(&dir);
        add(&mut app, FxType::Eq);
        press(&mut app, KeyCode::Char('w'));
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("presets \u{2014} eq"), "{shown}");
        assert!(shown.contains("low cut") && shown.contains("factory"), "{shown}");
    }

    /// A slot's preset is kept with the song, and a slot with none writes
    /// nothing new — old songs stay as they were.
    #[test]
    fn the_song_keeps_the_preset_name() {
        let mut slot = FxInstance::new(FxType::Reverb, phosphor_app::fx::default_params(FxType::Reverb));
        let plain = serde_json::to_string(&phosphor_app::session::chain_to_session(std::slice::from_ref(&slot))).unwrap();
        assert!(!plain.contains("preset"), "{plain}");
        slot.preset = SoundRef::effect_factory(FxType::Reverb, 1);
        let stored = phosphor_app::session::chain_to_session(std::slice::from_ref(&slot));
        let (back, _) = phosphor_app::session::chain_from_session(&stored);
        assert_eq!(back[0].preset, slot.preset);
    }
}
