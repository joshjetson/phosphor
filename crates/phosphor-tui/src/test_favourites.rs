//! Presets on every instrument and favourites, driven as a player drives
//! them: `w`, `W` and `*` on an instrument's panel, the preset window,
//! the favourites view (Space then capital F) — and across two runs of the application
//! sharing one computer's folders, which is what both features are for.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::favourites::Favourites;
    use phosphor_app::paths::ScratchDir;
    use phosphor_app::sound_ref::SoundRef;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, screen, type_line};

    /// One computer: a presets folder and a favourites file of the test's
    /// own, never the player's.
    struct Computer {
        dir: ScratchDir,
    }

    impl Computer {
        fn new(tag: &str) -> Self {
            Self { dir: ScratchDir::new(&format!("phosphor-favourites-ui-{tag}")) }
        }

        /// A fresh run of the application on this computer: a new song.
        fn run(&self) -> App {
            let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
            app.preset_dir = Some(self.dir.join("presets"));
            app.nav.instrument_modal.prefs.favourites = Favourites::load(Some(self.dir.join("favourites.json")));
            app
        }
    }

    /// An instrument track with its `[inst]` panel holding the keys.
    fn on_panel(app: &mut App, instrument: InstrumentType) {
        app.create_instrument_track(instrument);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = 0;
        for device in phosphor_app::device::FaceDevice::ALL {
            app.nav.device_views.set_face(device, false);
        }
        let _ = app.drain_mixer_commands();
    }

    /// Space then capital F: the favourites, the one way in.
    fn faves(app: &mut App) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char('F'));
    }

    fn flash(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    fn params(app: &App) -> Vec<f32> {
        app.nav.tracks[app.nav.track_cursor].synth_params.clone()
    }

    /// Move a control off where the patch left it, so a saved sound is
    /// not the factory one.
    fn tweak(app: &mut App) {
        let track = app.nav.track_cursor;
        let at = (0..params(app).len())
            .find(|&i| !phosphor_app::discrete::is_discrete(app.nav.tracks[track].instrument_type.unwrap(), i))
            .expect("a panel with a knob");
        app.nav.tracks[track].synth_params[at] = 0.123;
    }

    /// `w` opens the preset window on every instrument's panel — the
    /// door the owner never found. And `W` saves from it without the
    /// window, on every one of them.
    #[test]
    fn w_opens_presets_on_every_instrument() {
        let computer = Computer::new("every");
        for &instrument in InstrumentType::ALL.iter().filter(|i| !i.is_sequencer()) {
            let mut app = computer.run();
            on_panel(&mut app, instrument);
            press(&mut app, KeyCode::Char('w'));
            assert!(app.nav.preset_modal.open, "{instrument:?}: w did not open the presets");
            assert_eq!(app.nav.preset_modal.instrument, Some(instrument));
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Char('W'));
            assert!(app.nav.input_modal.open, "{instrument:?}: W did not ask a name");
            type_line(&mut app, "mine");
            press(&mut app, KeyCode::Enter);
            assert_eq!(flash(&app), "preset saved: mine", "{instrument:?}");
            assert_eq!(app.nav.tracks[0].preset.as_deref(), Some("mine"));
        }
    }

    /// The owner's case: a sound made in one song, kept, and found again
    /// in a new song — the same panel, a word on the patch control saying
    /// whose it is, one undo away from what was there.
    #[test]
    fn a_preset_saved_in_one_song_loads_in_the_next() {
        let computer = Computer::new("across");
        let mut first = computer.run();
        on_panel(&mut first, InstrumentType::Juno106);
        tweak(&mut first);
        let made = params(&first);
        press(&mut first, KeyCode::Char('W'));
        type_line(&mut first, "glass pad");
        press(&mut first, KeyCode::Enter);
        // `W` again saves over it, after asking.
        press(&mut first, KeyCode::Char('W'));
        assert_eq!(first.nav.confirm_modal.kind, ConfirmKind::OverwritePreset);
        press(&mut first, KeyCode::Char('y'));
        assert_eq!(flash(&first), "preset overwrote: glass pad");
        drop(first);

        let mut next = computer.run();
        on_panel(&mut next, InstrumentType::Juno106);
        let before = params(&next);
        press(&mut next, KeyCode::Char('w'));
        assert_eq!(next.nav.preset_modal.entries, ["glass pad"]);
        press(&mut next, KeyCode::Char('j'));
        press(&mut next, KeyCode::Enter);
        assert_eq!(params(&next), made, "the sound did not come back");
        assert_eq!(next.nav.tracks[0].preset.as_deref(), Some("glass pad"));
        press(&mut next, KeyCode::Esc);
        let shown = screen(&next, 140, 40);
        assert!(shown.contains("user: glass pad"), "the patch control does not say whose sound it is");

        next.perform_undo();
        assert_eq!(params(&next), before, "one u did not take the preset back");
        assert_eq!(next.nav.tracks[0].preset, None);
    }

    /// A turn of the patch control lets go of the preset's name; a knob
    /// keeps it — the sound is still that preset, moved.
    #[test]
    fn the_patch_control_lets_go_of_the_name() {
        let computer = Computer::new("letgo");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::Juno60);
        press(&mut app, KeyCode::Char('W'));
        type_line(&mut app, "x");
        press(&mut app, KeyCode::Enter);
        app.nav.clip_view.synth_param_cursor = phosphor_app::factory::patch_selector(InstrumentType::Juno60).unwrap();
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.tracks[0].preset, None, "a new patch still reads as the preset");
    }

    /// The window lists A to Z, finds as it is typed, and a rename moves
    /// the star with it.
    #[test]
    fn find_rename_and_the_star_follows() {
        let computer = Computer::new("rename");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::Odyssey);
        // New names through the window's save row: `W` saves over the
        // preset the track already plays.
        press(&mut app, KeyCode::Char('w'));
        for name in ["zap", "Bass", "arp"] {
            app.nav.preset_modal.cursor = PresetModal::SAVE_ROW;
            press(&mut app, KeyCode::Enter);
            type_line(&mut app, name);
            press(&mut app, KeyCode::Enter);
        }
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('w'));
        // It opens standing on the preset the track plays.
        assert_eq!(app.nav.preset_modal.selected_name(), Some("arp"));
        assert_eq!(app.nav.preset_modal.entries, ["arp", "Bass", "zap"]);
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "ba");
        assert_eq!(app.nav.preset_modal.selected_name(), Some("Bass"));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.preset_modal.filter.is_none() && app.nav.preset_modal.open);
        assert_eq!(app.nav.preset_modal.selected_name(), Some("Bass"), "Esc lost the cursor's preset");
        press(&mut app, KeyCode::Char('*'));
        let starred = SoundRef::preset(InstrumentType::Odyssey, "Bass").unwrap();
        assert!(app.nav.favourites().contains(&starred));
        press(&mut app, KeyCode::Char('n'));
        type_line(&mut app, "low");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.preset_modal.entries, ["arp", "low", "zap"]);
        assert!(app.nav.favourites().contains(&SoundRef::preset(InstrumentType::Odyssey, "low").unwrap()));
        assert!(!app.nav.favourites().contains(&starred));
        // The window draws its stars and its find line at every size.
        press(&mut app, KeyCode::Char('/'));
        for (w, h) in [(140, 40), (60, 16), (40, 12)] {
            let _ = screen(&app, w, h);
        }
    }

    /// `*` on a panel stars its factory patch; the favourites view, in a
    /// new song, loads it onto a track of that instrument and adds a track
    /// for another's — each one undo step.
    #[test]
    fn favourites_star_list_load_and_add_across_songs() {
        let computer = Computer::new("faves");
        let mut first = computer.run();
        on_panel(&mut first, InstrumentType::Cs80);
        let cs80_patch = phosphor_app::factory::place(InstrumentType::Cs80, &params(&first)).unwrap();
        press(&mut first, KeyCode::Char('*'));
        assert!(flash(&first).contains("is a favourite"), "{}", flash(&first));
        // A starred patch says so on its control.
        assert!(screen(&first, 140, 40).contains('\u{2605}'), "no star on the patch control");
        drop(first);

        let mut next = computer.run();
        on_panel(&mut next, InstrumentType::Juno60);
        // A library patch, starred from the add browser's patch list.
        next.nav.instrument_modal.prefs.favourites.toggle(SoundRef::factory(InstrumentType::Juno60, 9).unwrap());
        faves(&mut next);
        assert!(next.nav.favourites_view.open);
        assert_eq!(next.nav.favourites_view.entry_count(), 2);
        // The CS-80's group comes before or after the Juno's in the add
        // browser's order; walk to the Juno's star.
        while next.nav.favourites_view.selected().is_some_and(|e| e.sound.synth() != Some("juno60")) {
            press(&mut next, KeyCode::Char('j'));
        }
        let steps = next.nav.undo_stack.done().len();
        press(&mut next, KeyCode::Enter);
        assert_eq!(params(&next), phosphor_app::factory::sound(InstrumentType::Juno60, 9).unwrap().params);
        assert!(next.nav.favourites_view.open, "loading onto the track closed the view");
        assert_eq!(next.nav.undo_stack.done().len(), steps + 1);
        // The CS-80's star is another instrument's: a new track plays it.
        press(&mut next, KeyCode::Char('g'));
        while next.nav.favourites_view.selected().is_some_and(|e| e.sound.synth() != Some("cs80")) {
            press(&mut next, KeyCode::Char('j'));
        }
        press(&mut next, KeyCode::Enter);
        assert!(!next.nav.favourites_view.open);
        assert_eq!(next.nav.tracks.iter().filter(|t| t.instrument_type.is_some()).count(), 2);
        let added = &next.nav.tracks[next.nav.track_cursor];
        assert_eq!(added.instrument_type, Some(InstrumentType::Cs80));
        assert_eq!(phosphor_app::factory::place(InstrumentType::Cs80, &added.synth_params), Some(cs80_patch));
        next.perform_undo();
        assert!(next.nav.tracks.iter().all(|t| t.instrument_type != Some(InstrumentType::Cs80)), "u did not take the track away");
    }

    /// A preset of another instrument, from the favourites: a new track
    /// playing it, one undo step, saying so.
    #[test]
    fn a_favourite_preset_adds_a_track_playing_it() {
        let computer = Computer::new("preset-add");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::Prophet6);
        tweak(&mut app);
        let made = params(&app);
        press(&mut app, KeyCode::Char('W'));
        type_line(&mut app, "wide brass");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('*'));
        drop(app);

        let mut next = computer.run();
        on_panel(&mut next, InstrumentType::Rhodes);
        faves(&mut next);
        let steps = next.nav.undo_stack.done().len();
        press(&mut next, KeyCode::Enter);
        let added = &next.nav.tracks[next.nav.track_cursor];
        assert_eq!(added.instrument_type, Some(InstrumentType::Prophet6));
        assert_eq!(added.synth_params, made);
        assert_eq!(added.preset.as_deref(), Some("wide brass"));
        assert!(flash(&next).starts_with("added Prophet-6: wide brass"), "{}", flash(&next));
        assert_eq!(next.nav.undo_stack.done().len(), steps + 1, "more than one step");
    }

    /// A favourite whose sound is gone stays, red, says so on Enter, and
    /// goes only when the player says yes.
    #[test]
    fn a_gone_favourite_stays_until_removed() {
        let computer = Computer::new("gone");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::Synth);
        app.nav.instrument_modal.prefs.favourites.toggle(SoundRef::preset(InstrumentType::Synth, "never saved").unwrap());
        faves(&mut app);
        assert!(app.nav.favourites_view.selected().is_some_and(|e| e.missing));
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("never saved") && shown.contains("gone"), "{shown}");
        press(&mut app, KeyCode::Enter);
        assert!(flash(&app).contains("gone"));
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.favourites().len(), 1, "no took it away");
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.favourites().is_empty());
        let reread = Favourites::load(Some(computer.dir.join("favourites.json")));
        assert!(reread.is_empty(), "the removal was not saved");
    }

    /// The add browser's Favourites family is the same list: a preset
    /// starred anywhere shows there, and Enter adds a track playing it.
    #[test]
    fn the_add_browser_lists_the_same_favourites() {
        let computer = Computer::new("browser");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::Jupiter8);
        press(&mut app, KeyCode::Char('W'));
        type_line(&mut app, "sync lead");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('*'));
        app.nav.focus_pane(Pane::Tracks);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('a'));
        app.nav.instrument_modal.set_family(phosphor_app::state::add_browser::Family::Favourites);
        let items = app.nav.instrument_modal.items(app.nav.add_plugins());
        assert_eq!(items.len(), 1);
        press(&mut app, KeyCode::Enter);
        let added = &app.nav.tracks[app.nav.track_cursor];
        assert_eq!(added.instrument_type, Some(InstrumentType::Jupiter8));
        assert_eq!(added.preset.as_deref(), Some("sync lead"));
        assert_eq!(app.nav.tracks.iter().filter(|t| t.instrument_type.is_some()).count(), 2);
    }

    /// A song keeps the preset's name with the track and reads back as it
    /// was; a song without one writes nothing new.
    #[test]
    fn a_song_keeps_the_name() {
        let computer = Computer::new("song");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::Juno60);
        let json = |app: &App| {
            phosphor_app::session::to_json(&phosphor_app::session::snapshot(&app.nav, &app.engine.transport)).unwrap()
        };
        let plain = json(&app);
        assert!(!plain.contains("\"preset\""), "a factory patch wrote a preset field");
        press(&mut app, KeyCode::Char('W'));
        type_line(&mut app, "kept");
        press(&mut app, KeyCode::Enter);
        let saved = json(&app);
        assert!(saved.contains("\"preset\": \"kept\""), "{saved}");
        let back: phosphor_app::session::SessionFile = serde_json::from_str(&saved).unwrap();
        assert!(back.tracks.iter().any(|t| t.preset.as_deref() == Some("kept")));
    }

    /// A plugin's preset keeps the plugin's own state, and loading it builds
    /// the plugin again from that state — what the knobs alone cannot bring
    /// back — as one undo step back to the plugin as it was heard.
    #[test]
    fn a_plugin_preset_keeps_and_restores_the_plugins_state() {
        use phosphor_app::{plugins, preset};
        let id = crate::test_plugins::tests::fixture_plugin_as(plugins::Format::Clap, phosphor_test_plugin::SINE_ID, true);
        let sine = InstrumentType::Plugin(id);
        let computer = Computer::new("plugin");
        let mut app = computer.run();
        app.create_instrument_track_undoable(sine);
        assert!(!plugins::is_missing(id), "{:?}", plugins::why_missing(id));
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        press(&mut app, KeyCode::Char('W'));
        type_line(&mut app, "low sine");
        press(&mut app, KeyCode::Enter);
        let dir = computer.dir.join("presets");
        let mut bank = preset::load_bank(&dir, sine).unwrap();
        let kept = bank.presets[0].extra.as_ref().and_then(|e| e.plugin.clone()).expect("no plugin state kept");
        assert!(plugins::base64::decode(&kept.state).unwrap().starts_with(b"PHOSTEST"), "not the plugin's own state");

        // The preset as a sound made elsewhere: level a quarter, an octave
        // up, the state and the knobs saying the same.
        let mut state = b"PHOSTEST".to_vec();
        for v in [0.25f64, 1.0] {
            state.extend_from_slice(&v.to_le_bytes());
        }
        bank.presets[0].params = vec![0.25, 0.75];
        bank.presets[0].extra.as_mut().unwrap().plugin.as_mut().unwrap().state = plugins::base64::encode(&state);
        preset::save_bank(&dir, sine, &bank).unwrap();

        let before = app.nav.tracks[app.nav.track_cursor].with_plugins_read();
        let mixer_id = before.mixer_id;
        let tracks = app.nav.tracks.len();
        app.nav.track_selected = true;
        let _ = app.drain_mixer_commands();

        // While this track records, the load is refused and nothing moves.
        app.nav.tracks[app.nav.track_cursor].armed = true;
        app.engine.transport.toggle_record();
        app.engine.transport.play();
        press(&mut app, KeyCode::Char('w'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert!(flash(&app).starts_with("stop recording first"), "{}", flash(&app));
        assert_eq!(app.nav.tracks[app.nav.track_cursor].synth_params, before.synth_params, "it loaded mid-take");
        app.engine.transport.stop();
        app.engine.transport.toggle_record();

        let steps = app.nav.undo_stack.done().len();
        press(&mut app, KeyCode::Enter);
        let sent = app.drain_mixer_commands();
        let track = &app.nav.tracks[app.nav.track_cursor];
        assert_eq!(track.instrument_type, Some(sine));
        assert_eq!(track.synth_params, [0.25, 0.75]);
        assert_eq!(&*track.with_plugins_read().plugin.unwrap().state, &state[..], "the plugin was not given the state");
        assert_eq!(track.preset.as_deref(), Some("low sine"));
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1);
        // Swapped in place: the same track, the same mixer id, nothing taken
        // down, the clip view and the selection where they were.
        assert_eq!(track.mixer_id, mixer_id, "the track was rebuilt under a new id");
        assert_eq!(app.nav.tracks.len(), tracks);
        assert!(!sent.iter().any(|c| matches!(c, phosphor_core::mixer::MixerCommand::RemoveTrack { .. })), "the track was deleted to load a sound");
        assert!(
            sent.iter().any(|c| matches!(c, phosphor_core::mixer::MixerCommand::InstallInstrument { track_id, .. } if Some(*track_id) == mixer_id)),
            "the plugin was not swapped into the track's own slot"
        );
        assert!(app.nav.track_selected, "the selection was dropped");
        assert_eq!(app.nav.focused_pane, Pane::ClipView, "the clip view was closed");

        app.perform_undo();
        let back = app.nav.tracks[app.nav.track_cursor].with_plugins_read();
        assert_eq!(back.mixer_id, mixer_id, "undo rebuilt the track under a new id");
        assert_eq!(back.synth_params, before.synth_params);
        assert_eq!(back.plugin.map(|p| p.state), before.plugin.map(|p| p.state), "undo did not bring the old plugin back");
        app.perform_redo();
        assert_eq!(&*app.nav.tracks[app.nav.track_cursor].with_plugins_read().plugin.unwrap().state, &state[..]);

        // A preset whose state the plugin will not take is refused, and the
        // working track neither changes nor turns red.
        let mut bank = preset::load_bank(&dir, sine).unwrap();
        bank.presets[0].extra.as_mut().unwrap().plugin.as_mut().unwrap().state = plugins::base64::encode(b"not this plugin's");
        preset::save_bank(&dir, sine, &bank).unwrap();
        press(&mut app, KeyCode::Char('w'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert!(flash(&app).contains("would not take that sound"), "{}", flash(&app));
        assert!(!plugins::is_missing(id), "a refused sound turned the working track red");
        assert_eq!(&*app.nav.tracks[app.nav.track_cursor].with_plugins_read().plugin.unwrap().state, &state[..]);
    }

    /// The star is `*` wherever a sound is — the panel, the [synth] column,
    /// the preset window, the add browser — so `f` keeps its one meaning
    /// (fold, fades) on the screen the panel shares with the roll, and the
    /// favourites are reached by Space then capital F alone.
    #[test]
    fn star_is_star_and_f_is_left_alone() {
        let computer = Computer::new("keys");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::Juno60);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('F'));
        assert!(app.nav.favourites().is_empty(), "f still stars on a panel");
        assert!(!app.nav.favourites_view.open, "F still opens the favourites from a panel");
        press(&mut app, KeyCode::Char('*'));
        assert_eq!(app.nav.favourites().len(), 1);
        // The [synth] column, where Space 3 lands.
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        press(&mut app, KeyCode::Char('*'));
        assert!(app.nav.favourites().is_empty(), "* on the [synth] column did not unstar");
        faves(&mut app);
        assert!(app.nav.favourites_view.open);
    }

    /// The view draws at every size, full and empty, finding and not.
    #[test]
    fn the_view_draws_at_every_size() {
        let computer = Computer::new("draw");
        let mut app = computer.run();
        on_panel(&mut app, InstrumentType::DX7);
        faves(&mut app);
        for (w, h) in [(140, 40), (60, 16), (40, 12), (20, 8)] {
            let _ = screen(&app, w, h);
        }
        press(&mut app, KeyCode::Esc);
        for index in (0..1024).step_by(7) {
            if let Some(sound) = SoundRef::factory(InstrumentType::DX7, index) {
                app.nav.instrument_modal.prefs.favourites.toggle(sound);
            }
        }
        faves(&mut app);
        press(&mut app, KeyCode::Char('G'));
        for (w, h) in [(140, 40), (60, 16), (40, 12), (20, 8)] {
            let _ = screen(&app, w, h);
        }
        let small = screen(&app, 60, 16);
        assert!(small.contains("FAVOURITES"), "{small}");
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "pia");
        let _ = screen(&app, 60, 16);
    }
}
