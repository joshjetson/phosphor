//! Plugins through the real application: sessions that hold them, slots
//! that keep their place when one cannot be played, and the panel.
//!
//! These drive the real `do_save` / `do_load`, because a session format is
//! only half of what keeps a song — the other half is the loader putting
//! it back on fresh tracks.

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::session::SessionFile;
    use crate::state::*;
    use phosphor_app::plugins;
    use phosphor_core::EngineConfig;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A directory of this test's own, so two of them cannot race on a file.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-plugins-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("song.phos")
    }

    fn read(path: &std::path::Path) -> SessionFile {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// A song that uses a little of everything a session stores, and no
    /// plugin: reopened and saved, it is the same file — and nothing about
    /// plugins was written into it.
    ///
    /// Held from the second save, not the first: a brand-new track's
    /// selector knobs sit at 0.0 and a reopened one's at the centre of the
    /// same position, an old quirk of the selector format that settles on
    /// the first reopen and is not what this test is about.
    #[test]
    fn a_song_without_plugins_saves_back_byte_for_byte() {
        let path = scratch("bytes");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Prophet6);
        app.create_instrument_track(InstrumentType::DrumRack);
        let track = app.nav.track_cursor;
        app.nav.tracks[track].fx_chain.push(FxInstance::new(FxType::Reverb, phosphor_app::fx::default_params(FxType::Reverb)));
        app.nav.tracks[track].pan = -0.25;
        app.do_save(path.to_str().unwrap());

        let resave = || {
            let mut reopened = self::app();
            reopened.do_load(path.to_str().unwrap());
            reopened.do_save(path.to_str().unwrap());
            std::fs::read_to_string(&path).unwrap()
        };
        let settled = resave();
        let again = resave();
        assert_eq!(settled, again, "reopening and saving changed the file");
        assert!(!again.contains("\"plugin\""), "a song with no plugin wrote a plugin field:\n{again}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// An instrument and an effect a newer Phosphor wrote keep the track and
    /// the slot — clips, panel and all — and save back under the names they
    /// were read with. They used to be dropped, and the next save lost them
    /// for good.
    #[test]
    fn what_a_newer_phosphor_wrote_keeps_its_place_and_saves_back() {
        let path = scratch("newer");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.tracks[app.nav.track_cursor].fx_chain.push(FxInstance::new(FxType::Eq, vec![1.0, 2.0]));
        app.do_save(path.to_str().unwrap());

        // The file as a newer build would have written it.
        let mut file = read(&path);
        file.tracks[0].instrument_type = "theremin".into();
        file.tracks[0].synth_params = vec![0.1, 0.2, 0.3];
        file.tracks[0].fx[0].kind = "chorus".into();
        file.tracks[0].clips.push(crate::session::SessionClip {
            start_tick: 0,
            length_ticks: 3840,
            notes: Vec::new(),
            controls: Vec::new(),
        });
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let track = reopened.nav.tracks.iter().find(|t| t.instrument_type.is_some()).expect("the track was dropped");
        let id = track.instrument_type.and_then(InstrumentType::plugin).expect("not kept as a stand-in");
        assert!(plugins::is_missing(id), "a theremin this build does not have is playable?");
        assert_eq!(track.synth_params, [0.1, 0.2, 0.3]);
        assert_eq!(track.clips.len(), 1);
        assert_eq!(track.fx_chain.len(), 1, "the unknown effect lost its slot");
        assert!(crate::ui::missing_reason(id).is_some_and(|r| r.contains("newer Phosphor")));

        reopened.do_save(path.to_str().unwrap());
        let again = read(&path);
        assert_eq!(again.tracks[0].instrument_type, "theremin");
        assert_eq!(again.tracks[0].synth_params, [0.1, 0.2, 0.3]);
        assert_eq!(again.tracks[0].fx[0].kind, "chorus");
        assert_eq!(again.tracks[0].fx[0].params, [1.0, 2.0]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A plugin that is not installed keeps its track and its effect slot,
    /// silent and red, and its saved state is written back untouched — the
    /// day it is installed again, the song sounds as it was left.
    #[test]
    fn a_missing_plugin_keeps_its_place_and_its_state() {
        use phosphor_app::plugins::session::SessionPlugin;
        let path = scratch("missing");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.do_save(path.to_str().unwrap());

        let block = |id: &str, state: &[u8]| SessionPlugin {
            format: plugins::Format::Clap,
            id: id.into(),
            name: "Nowhere".into(),
            vendor: "Tests".into(),
            version: "2.1".into(),
            path: "/nowhere/at/all.clap".into(),
            state: plugins::base64::encode(state),
            controller_state: String::new(),
        };
        let mut file = read(&path);
        file.tracks[0].instrument_type = "plugin".into();
        file.tracks[0].plugin = Some(block("test.missing.synth", b"synth state \x00\xff"));
        file.tracks[0].fx = vec![crate::session::SessionFx {
            kind: "plugin".into(),
            bypass: true,
            params: vec![0.5],
            chords: Vec::new(),
            chords_name: String::new(),
            plugin: Some(block("test.missing.verb", b"verb state")),
        }];
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
        let written = read(&path);

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let track = reopened.nav.tracks.iter().find(|t| t.instrument_type.is_some()).unwrap();
        let id = track.instrument_type.and_then(InstrumentType::plugin).expect("dropped");
        assert!(plugins::is_missing(id));
        assert_eq!(&*track.plugin.as_ref().unwrap().state, b"synth state \x00\xff");
        assert!(crate::ui::missing_reason(id).is_some_and(|r| r.starts_with("Nowhere is missing")));

        reopened.do_save(path.to_str().unwrap());
        let again = read(&path);
        assert_eq!(again.tracks[0].plugin, written.tracks[0].plugin, "the instrument's state changed");
        assert_eq!(again.tracks[0].fx, written.tracks[0].fx, "the effect's slot changed");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    fn press(app: &mut App, code: crossterm::event::KeyCode) {
        use crossterm::event::{Event, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
        app.handle_event(Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }));
    }

    /// The last row of Space+A opens the installed instrument plugins in
    /// the same box; typing narrows them, and Esc steps back one thing at a
    /// time — the filter, then the list — to the menu it came from.
    #[test]
    fn the_last_row_of_the_add_menu_opens_the_plugin_list() {
        use crossterm::event::KeyCode;
        use phosphor_app::plugins::host::{scan::Found, Format};
        let synth = |id: &str, name: &str| Found {
            format: Format::Clap,
            id: id.into(),
            name: name.into(),
            vendor: "Tui Tests".into(),
            version: String::new(),
            path: format!("/x/{id}.clap").into(),
            instrument: true,
        };
        plugins::adopt_scan(&[synth("tui.browse.one", "TuiOne"), synth("tui.browse.two", "TuiTwo")]);

        let mut app = app();
        app.nav.instrument_modal.open_for_track();
        let rows = app.nav.instrument_modal.row_count();
        for _ in 0..rows {
            press(&mut app, KeyCode::Char('j'));
        }
        assert!(app.nav.instrument_modal.on_plugins_row(), "j walks onto the plugins row");
        press(&mut app, KeyCode::Enter);
        let browser = app.nav.plugin_browser().expect("Enter opens the plugin list");
        assert!(browser.instrument);
        assert!(app.nav.instrument_modal.open, "a step down in the same menu, not a new one");

        for ch in "two".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        assert!(matches!(
            app.nav.plugin_row(),
            Some(phosphor_app::state::plugin_browser::Row::Plugin(id)) if plugins::name(id) == "TuiTwo"
        ));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.plugin_browser().map(|b| b.filter.as_str()), Some(""), "Esc clears the filter first");
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.plugin_browser().is_none(), "then goes back to the menu");
        assert!(app.nav.instrument_modal.open);
    }

    /// The insert menu's last row opens the effect plugins the same way.
    #[test]
    fn the_last_row_of_the_insert_menu_opens_the_effect_plugins() {
        use crossterm::event::KeyCode;
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.fx_menu.open_at_top();
        app.nav.fx_menu.cursor = app.nav.fx_menu.item_count() - 1;
        app.fx_menu_choose();
        let browser = app.nav.plugin_browser().expect("the effect plugins");
        assert!(!browser.instrument);
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.plugin_browser().is_none());
        assert!(app.nav.fx_menu.open, "back in the insert menu");
    }

    /// The test plugin, installed once for the run, and registered under
    /// `id` — the scan's job in the real program.
    fn fixture_plugin(id: &str, instrument: bool) -> plugins::PluginId {
        fixture_plugin_as(plugins::Format::Clap, id, instrument)
    }

    /// The same, in either standard's build.
    fn fixture_plugin_as(format: plugins::Format, id: &str, instrument: bool) -> plugins::PluginId {
        static PATHS: std::sync::OnceLock<[std::path::PathBuf; 2]> = std::sync::OnceLock::new();
        let [clap, vst3] = PATHS.get_or_init(|| {
            let dir = std::env::temp_dir().join(format!("phosphor-tui-plugins-{}", std::process::id()));
            [phosphor_test_plugin::install_into(&dir), phosphor_test_plugin::install_vst3_into(&dir)]
        });
        let path = if format == plugins::Format::Clap { clap.clone() } else { vst3.clone() };
        plugins::intern(plugins::Origin::Plugin(plugins::PluginRef {
            format,
            id: id.into(),
            name: if instrument { "Test Sine".into() } else { "Test Gain".into() },
            vendor: "Phosphor".into(),
            version: "1.0.0".into(),
            path,
            instrument,
        }))
    }

    /// The fixture's own state format: its tag, then each control as a
    /// little-endian number.
    fn fixture_state(values: [f64; 2]) -> Vec<u8> {
        let mut bytes = b"PHOSTEST".to_vec();
        for v in values {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        bytes
    }

    /// Picking a plugin instrument makes a track playing it: its panel is
    /// the plugin's own controls, at the plugin's own defaults, and its
    /// instrument slot holds the hosted plugin rather than a stand-in.
    #[test]
    fn a_plugin_instrument_is_a_track_with_the_plugins_own_panel() {
        let id = fixture_plugin(phosphor_test_plugin::SINE_ID, true);
        let mut app = app();
        let _ = app.drain_mixer_commands();
        app.create_instrument_track_undoable(InstrumentType::Plugin(id));
        let track = app.nav.current_track().expect("a track");
        assert_eq!(track.instrument_type, Some(InstrumentType::Plugin(id)));
        assert!(!plugins::is_missing(id), "{:?}", plugins::why_missing(id));
        assert!(track.plugin.as_ref().and_then(|p| p.live).is_some(), "the mirror knows its live plugin");
        assert_eq!(track.synth_params, [0.5, 0.5], "level 0.5, octave 0 of -2..=2");
        let names = phosphor_app::param_names::param_names(InstrumentType::Plugin(id));
        assert_eq!(names.iter().collect::<Vec<_>>(), ["level", "octave"]);
        let sent = app.drain_mixer_commands();
        let instrument = sent.iter().find_map(|c| match c {
            phosphor_core::mixer::MixerCommand::SetInstrument { instrument, .. } => Some(instrument.info().name),
            _ => None,
        });
        assert_eq!(instrument.as_deref(), Some("plugin"), "the hosted plugin, not a stand-in");
        assert!(app.nav.undo_stack.can_undo(), "adding it is one undo step");
    }

    /// A plugin's saved state is the truth: a session holding one opens
    /// with the plugin given that state, and the panel shows what the
    /// plugin then holds — not the copy of the panel the file also keeps.
    /// Saved again, the state is the plugin's own, read from it live.
    #[test]
    fn a_plugin_track_reopens_from_its_saved_state() {
        use phosphor_app::plugins::session::SessionPlugin;
        let id = fixture_plugin(phosphor_test_plugin::SINE_ID, true);
        let path = scratch("plugin-state");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.do_save(path.to_str().unwrap());

        let mut file = read(&path);
        let plugin = plugins::plugin_ref(id).unwrap();
        file.tracks[0].instrument_type = "plugin".into();
        file.tracks[0].synth_params = vec![0.9, 0.9]; // a stale panel, to be overruled
        file.tracks[0].plugin = Some(SessionPlugin {
            format: plugins::Format::Clap,
            id: plugin.id.clone(),
            name: plugin.name.clone(),
            vendor: plugin.vendor.clone(),
            version: plugin.version.clone(),
            path: plugin.path.clone(),
            state: plugins::base64::encode(&fixture_state([0.25, 1.0])),
            controller_state: String::new(),
        });
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let track = reopened.nav.tracks.iter().find(|t| t.instrument_type.is_some()).unwrap();
        assert!(!plugins::is_missing(id), "{:?}", plugins::why_missing(id));
        assert_eq!(track.synth_params, [0.25, 0.75], "read back from the plugin: level 0.25, octave +1");

        reopened.do_save(path.to_str().unwrap());
        let again = read(&path);
        let state = plugins::base64::decode(&again.tracks[0].plugin.as_ref().unwrap().state).unwrap();
        assert_eq!(state, fixture_state([0.25, 1.0]), "saved from the live plugin");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// An effect plugin goes in the chain like any effect: one slot, its
    /// controls in its own units, saved and reopened by its state.
    #[test]
    fn a_plugin_effect_goes_in_the_chain_and_comes_back() {
        let id = fixture_plugin(phosphor_test_plugin::GAIN_ID, false);
        let path = scratch("plugin-fx");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let outcome = app.nav.add_fx(FxType::Plugin(id));
        app.apply_fx_add(outcome);
        let slot = &app.nav.current_track().unwrap().fx_chain[0];
        assert_eq!(slot.fx_type, FxType::Plugin(id));
        assert_eq!(slot.params, [0.0], "the gain at 0 dB, in decibels");
        app.do_save(path.to_str().unwrap());
        let file = read(&path);
        assert_eq!(file.tracks[0].fx[0].kind, "plugin");
        assert_eq!(
            plugins::base64::decode(&file.tracks[0].fx[0].plugin.as_ref().unwrap().state).unwrap(),
            fixture_state([0.0, 0.0])
        );

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let slot = &reopened.nav.tracks.iter().find(|t| t.instrument_type.is_some()).unwrap().fx_chain[0];
        assert_eq!(slot.fx_type, FxType::Plugin(id));
        assert!(slot.plugin.as_ref().and_then(|p| p.live).is_some(), "rebuilt live, not a stand-in");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A VST3 instrument and effect make the same round trip, with both of
    /// the plugin's halves saved: the component's state, which is the
    /// truth, and the controller's own, which it is given back.
    #[test]
    fn a_vst3_track_saves_both_halves_and_comes_back() {
        let sine = fixture_plugin_as(plugins::Format::Vst3, &phosphor_test_plugin::vst3::id("sine"), true);
        let gain = fixture_plugin_as(plugins::Format::Vst3, &phosphor_test_plugin::vst3::id("gain"), false);
        let path = scratch("plugin-vst3");
        let mut app = app();
        app.create_instrument_track_undoable(InstrumentType::Plugin(sine));
        assert!(!plugins::is_missing(sine), "{:?}", plugins::why_missing(sine));
        assert_eq!(app.nav.current_track().unwrap().synth_params, [0.5, 0.5]);
        let outcome = app.nav.add_fx(FxType::Plugin(gain));
        app.apply_fx_add(outcome);
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params, [24.0 / 36.0], "0 dB, as the VST3 holds it");
        app.do_save(path.to_str().unwrap());

        let file = read(&path);
        let track = file.tracks.iter().find(|t| t.plugin.is_some()).expect("the plugin track");
        let saved = track.plugin.as_ref().unwrap();
        assert_eq!(saved.format, plugins::Format::Vst3);
        assert_eq!(plugins::base64::decode(&saved.state).unwrap(), fixture_state([0.5, 0.0]));
        let controller = plugins::base64::decode(&saved.controller_state).unwrap();
        assert_eq!(controller, b"PHOSCTRL\0", "the controller's own state, never restored yet");
        assert!(track.fx[0].plugin.is_some(), "the effect is saved too");

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        assert!(!plugins::is_missing(sine) && !plugins::is_missing(gain));
        reopened.do_save(path.to_str().unwrap());
        let again = read(&path);
        let track = again.tracks.iter().find(|t| t.plugin.is_some()).unwrap();
        let controller = plugins::base64::decode(&track.plugin.as_ref().unwrap().controller_state).unwrap();
        assert_eq!(controller, b"PHOSCTRL\x01", "the controller was given its state back on reopening");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// What you hear is what you get, with plugins: a song of plugin
    /// instruments and effects — a CLAP sine through a CLAP gain, a VST3
    /// sine through a VST3 delay that reports latency — opened and played by
    /// a live engine fed exactly what the open sent it, and exported by the
    /// offline renderer from fresh instances built from the saved state,
    /// are the same samples, bit for bit, on one thread or several.
    #[test]
    fn an_export_with_plugins_is_what_playback_plays() {
        use phosphor_app::render::{self, Progress, Song, Span};
        use phosphor_app::timeline::TICKS_PER_BAR;
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::mixer::Mixer;

        let rate = 44_100;
        // Activated for the block the live engine below runs at.
        let app_at_block = || App::new(EngineConfig { buffer_size: render::BLOCK as u32, sample_rate: rate }, false, false);
        let clip = |notes: &[u8]| {
            let notes = notes
                .iter()
                .enumerate()
                .map(|(i, &note)| NoteSnapshot { note, velocity: 100, start_tick: i as i64 * 240, duration_ticks: 700, muted: false })
                .collect();
            Clip::of_notes(0, TICKS_PER_BAR, notes)
        };
        let sine = fixture_plugin(phosphor_test_plugin::SINE_ID, true);
        let gain = fixture_plugin(phosphor_test_plugin::GAIN_ID, false);
        let vst_sine = fixture_plugin_as(plugins::Format::Vst3, &phosphor_test_plugin::vst3::id("sine"), true);
        let vst_delay = fixture_plugin_as(plugins::Format::Vst3, &phosphor_test_plugin::vst3::id("delay"), false);

        let path = scratch("plugin-playback");
        let mut source = app_at_block();
        for (instrument, effect, notes) in [(sine, gain, [60u8, 64, 67]), (vst_sine, vst_delay, [48, 55, 62])] {
            source.create_instrument_track_undoable(InstrumentType::Plugin(instrument));
            let outcome = source.nav.add_fx(FxType::Plugin(effect));
            source.apply_fx_add(outcome);
            source.nav.current_track_mut().unwrap().clips = vec![clip(&notes)];
        }
        assert!(source.do_save(path.to_str().unwrap()));
        let mut app = app_at_block();
        app.do_load(path.to_str().unwrap());
        assert!([sine, gain, vst_sine, vst_delay].iter().all(|&id| !plugins::is_missing(id)));
        let commands = app.drain_mixer_commands();

        let tempo = app.engine.transport.tempo_bpm();
        let mut live = render::Engine::with_mixer(rate, render::BLOCK, tempo, |rx, vu, takes| {
            Mixer::new(rx, vu, takes, rate, render::BLOCK)
        });
        for command in commands {
            live.send(command);
        }
        while live.queued() > 0 {
            live.block(0, &[]);
        }
        live.transport.play();
        let compared = live.transport.frames_for_ticks(TICKS_PER_BAR - 1, rate) as usize * 2;
        let mut played = Vec::new();
        while played.len() < compared {
            played.extend_from_slice(live.block(render::BLOCK, &[]));
        }
        played.truncate(compared);
        let loud = played.iter().filter(|s| s.abs() > 0.01).count();
        assert!(loud > compared / 4, "playback was mostly silence");

        app.nav.refresh_plugins();
        let song = Song { tracks: app.nav.tracks.clone(), tempo_bpm: tempo };
        for threads in [1, 4] {
            let mut exported = Vec::new();
            let span = Span { start: 0, end: TICKS_PER_BAR, tail: false };
            render::render(&song, span, rate, threads, &Progress::default(), |block| {
                exported.extend_from_slice(block);
                Ok(())
            })
            .expect("the export finishes");
            exported.truncate(compared);
            let first_difference = played.iter().zip(&exported).position(|(a, b)| a.to_bits() != b.to_bits());
            assert_eq!(first_difference, None, "{threads} thread(s): the export left playback here");
            assert_eq!(exported.len(), played.len());
        }
        drop(live);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A plugin that delays its track says so when it is added, and its
    /// panel keeps saying so.
    #[test]
    fn a_plugin_with_latency_says_how_late_its_track_sounds() {
        let delay = fixture_plugin(phosphor_test_plugin::DELAY_ID, false);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let outcome = app.nav.add_fx(FxType::Plugin(delay));
        app.apply_fx_add(outcome);
        let message = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        // 64 samples at 44.1 kHz.
        assert!(message.ends_with("added at slot 1 \u{b7} 1.5 ms late"), "{message}");
        let slot = &app.nav.current_track().unwrap().fx_chain[0];
        assert_eq!(plugins::build::latency(slot.plugin.as_ref()), phosphor_test_plugin::DELAY_LATENCY);
    }

    /// Every plugin keeps its presets in a bank of its own: a session calls
    /// them all `plugin`, and one plugin's panel loaded into another's is a
    /// wrong sound with nothing to say so.
    #[test]
    fn each_plugin_has_a_preset_bank_of_its_own() {
        use phosphor_app::preset;
        let sine = InstrumentType::Plugin(fixture_plugin(phosphor_test_plugin::SINE_ID, true));
        let vst_sine =
            InstrumentType::Plugin(fixture_plugin_as(plugins::Format::Vst3, &phosphor_test_plugin::vst3::id("sine"), true));
        let dir = scratch("plugin-presets").parent().unwrap().to_path_buf();
        let path = preset::bank_path(&dir, sine);
        assert_eq!(path.file_name().unwrap(), "plugin-clap-audio.phosphor.test.sine.json");
        assert_ne!(path, preset::bank_path(&dir, vst_sine));

        let mut bank = preset::PresetFile::new(sine);
        bank.store("bright", sine, &[0.9, 0.5]).unwrap();
        preset::save_bank(&dir, sine, &bank).unwrap();
        assert!(preset::load_bank(&dir, vst_sine).unwrap().presets.is_empty(), "the other plugin's bank is its own");
        let loaded = preset::load_bank(&dir, sine).unwrap();
        assert!(loaded.params_at(0, sine, 2).unwrap().is_ok());
        assert!(loaded.params_at(0, vst_sine, 2).unwrap().is_err(), "and refuses another plugin");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A plugin that will not load is not added: no silent red track for a
    /// sound the player just picked, and the bottom bar says why.
    #[test]
    fn a_plugin_that_will_not_load_is_not_added() {
        let id = plugins::intern(plugins::Origin::Plugin(plugins::PluginRef {
            format: plugins::Format::Clap,
            id: "test.tui.absent".into(),
            name: "Absent".into(),
            vendor: String::new(),
            version: String::new(),
            path: "/nowhere/absent.clap".into(),
            instrument: true,
        }));
        let mut app = app();
        let before = app.nav.tracks.len();
        app.create_instrument_track_undoable(InstrumentType::Plugin(id));
        assert_eq!(app.nav.tracks.len(), before, "the failed track was taken back out");
        assert!(!app.nav.undo_stack.can_undo());
        let message = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        assert!(message.starts_with("Absent would not load"), "{message}");
    }

    /// The headless export plays the same song the screen opens: a track
    /// whose plugin is missing is there, and silent, not left out.
    #[test]
    fn the_headless_song_keeps_a_track_whose_instrument_is_missing() {
        let path = scratch("headless");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Rhodes);
        app.do_save(path.to_str().unwrap());
        let mut file = read(&path);
        file.tracks[0].instrument_type = "theremin".into();
        let restored = phosphor_app::session_load::restore(&file, path.parent().unwrap());
        assert_eq!(restored.unknown, 1);
        let tracks = phosphor_app::session_load::song_tracks(&file, restored);
        let instruments: Vec<_> = tracks.iter().filter(|t| t.instrument_type.is_some()).collect();
        assert_eq!(instruments.len(), 2);
        assert_eq!(instruments[1].mixer_id, Some(1), "the tracks after it kept their numbers");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
