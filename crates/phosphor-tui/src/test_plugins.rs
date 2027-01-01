//! Plugins through the real application: sessions that hold them, slots
//! that keep their place when one cannot be played, and the panel.
//!
//! These drive the real `do_save` / `do_load`, because a session format is
//! only half of what keeps a song — the other half is the loader putting
//! it back on fresh tracks.

#[cfg(test)]
pub(crate) mod tests {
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
        let first = std::fs::read_to_string(&path).unwrap();

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        reopened.do_save(path.to_str().unwrap());
        let again = std::fs::read_to_string(&path).unwrap();
        assert_eq!(first, again, "reopening and saving changed the file");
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
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
            hidden: Vec::new(),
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
        assert!(crate::ui::missing_reason(id, track.plugin.as_ref().and_then(|p| p.live)).is_some_and(|r| r.contains("newer Phosphor")));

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
            plugin: Some(block("test.missing.verb", b"verb state")),
            ..crate::session::SessionFx::default()
        }];
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
        let written = read(&path);

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let track = reopened.nav.tracks.iter().find(|t| t.instrument_type.is_some()).unwrap();
        let id = track.instrument_type.and_then(InstrumentType::plugin).expect("dropped");
        assert!(plugins::is_missing(id));
        assert_eq!(&*track.plugin.as_ref().unwrap().state, b"synth state \x00\xff");
        assert!(crate::ui::missing_reason(id, track.plugin.as_ref().and_then(|p| p.live)).is_some_and(|r| r.starts_with("Nowhere is missing")));

        reopened.do_save(path.to_str().unwrap());
        let again = read(&path);
        assert_eq!(again.tracks[0].plugin, written.tracks[0].plugin, "the instrument's state changed");
        assert_eq!(again.tracks[0].fx, written.tracks[0].fx, "the effect's slot changed");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    use crate::test_support::press;

    /// Space+A's Plugins family lists the installed instrument plugins;
    /// `/` narrows them, and Esc steps back one thing at a time — the
    /// search, then the browser.
    #[test]
    fn the_add_browsers_plugins_family_lists_and_finds_them() {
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
        // h to the families, down to Plugins, l back into the list.
        press(&mut app, KeyCode::Char('h'));
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.instrument_modal.family, phosphor_app::state::add_browser::Family::Plugins);
        let named = |app: &App| app.nav.add_choice().and_then(|p| p.plugin()).map(plugins::name);
        assert!(named(&app).is_some(), "the family does not list the plugins");

        press(&mut app, KeyCode::Char('/'));
        for ch in "two".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        assert_eq!(named(&app).as_deref(), Some("TuiTwo"));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.instrument_modal.filter.is_none(), "Esc clears the search first");
        assert!(app.nav.instrument_modal.open);
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.instrument_modal.open, "then closes the browser");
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
    pub(crate) fn fixture_plugin_as(format: plugins::Format, id: &str, instrument: bool) -> plugins::PluginId {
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
            phosphor_core::mixer::MixerCommand::InstallInstrument { instrument, .. } => Some(instrument.info().name),
            _ => None,
        });
        assert_eq!(instrument.as_deref(), Some("plugin"), "the hosted plugin, not a stand-in");
        assert!(app.nav.undo_stack.can_undo(), "adding it is one undo step");
    }

    /// A new plugin's panel shows what it starts with, not what its controls
    /// say their defaults are: Steinberg's mda JX10 opens on its first
    /// factory patch (oscillator mix full up) while its controls name 15%
    /// as the default. Needs a built VST3 SDK, as the host's SDK tests do.
    #[test]
    #[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
    fn sdk_a_new_plugin_shows_the_patch_it_opens_on() {
        let Some(folder) = std::env::var_os("PHOSPHOR_VST3_SDK_PLUGINS") else { return };
        let id = plugins::intern(plugins::Origin::Plugin(plugins::PluginRef {
            format: plugins::Format::Vst3,
            id: "5653544D44416A6D6461206A78313000".into(),
            name: "mda JX10".into(),
            vendor: "mda".into(),
            version: String::new(),
            path: std::path::Path::new(&folder).join("mda-vst3.vst3"),
            instrument: true,
        }));
        let mut app = app();
        app.create_instrument_track_undoable(InstrumentType::Plugin(id));
        assert!(!plugins::is_missing(id), "{:?}", plugins::why_missing(id));
        let names = phosphor_app::param_names::param_names(InstrumentType::Plugin(id));
        let mix = names.iter().position(|n| n == "OSC Mix").expect("an OSC Mix control");
        let track = app.nav.current_track().unwrap();
        assert!((track.synth_params[mix] - 1.0).abs() < 1e-3, "OSC Mix reads {}", track.synth_params[mix]);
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

    /// A plugin that delays its track says so when it is added, and its
    /// panel keeps saying so.
    /// The live plugin a command just sent to the engine carries, turned
    /// and run a block as the audio thread would, so its state moves away
    /// from what the slot last saved.
    fn turn_live(sent: &mut [phosphor_core::mixer::MixerCommand], value: f32) {
        use phosphor_core::mixer::MixerCommand;
        let (mut left, mut right) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        for command in sent.iter_mut() {
            match command {
                MixerCommand::InstallInstrument { instrument, .. } => {
                    instrument.set_parameter(0, value);
                    instrument.process(&[], &mut [&mut left, &mut right], &[]);
                }
                MixerCommand::InstallFx { effect, .. } => {
                    effect.set_parameter(0, value);
                    effect.process(&mut left, &mut right, &phosphor_core::fx::FxContext::bare(44_100.0));
                }
                _ => {}
            }
        }
    }

    /// A knob turned on a plugin since the song was opened is in what a
    /// freeze renders: the freeze reads the live plugins first.
    #[test]
    fn a_freeze_renders_the_plugin_as_it_sounds_now() {
        use phosphor_core::clip::NoteSnapshot;
        let sine = fixture_plugin(phosphor_test_plugin::SINE_ID, true);
        let path = scratch("plugin-freeze");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Plugin(sine));
        let notes = vec![NoteSnapshot::new(69, 127, 0, 1800)];
        app.nav.tracks[0].clips = vec![Clip::of_notes(0, 3840, notes)];
        assert!(app.do_save(path.to_str().unwrap()));
        let mut engine = app.drain_mixer_commands();
        turn_live(&mut engine, 0.1); // the level, from 0.5
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = false;
        app.nav.track_cursor = 0;
        crate::test_support::press_shift(&mut app, 'F');
        for _ in 0..4000 {
            app.poll_freeze();
            if app.freeze_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let frozen = app.nav.tracks[0].frozen.clone().expect("the track froze");
        let peak = frozen.pcm.expect("its audio").data.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        // One voice at full velocity is a quarter of the level: 0.025 at
        // the turned level, 0.125 at the saved one.
        assert!(peak > 0.01 && peak < 0.05, "the freeze played the saved level: peak {peak}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Undoing an effect added after a plugin's knob was turned brings the
    /// chain back with the knob as it was turned, not as last saved.
    #[test]
    fn undo_after_adding_an_effect_keeps_a_plugins_turned_knob() {
        let gain = fixture_plugin(phosphor_test_plugin::GAIN_ID, false);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let outcome = app.nav.add_fx(FxType::Plugin(gain));
        app.apply_fx_add(outcome);
        let mut engine = app.drain_mixer_commands();
        turn_live(&mut engine, -6.0);
        let index = app.nav.track_cursor;
        let before = app.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: index });
        let outcome = app.nav.add_fx(FxType::Reverb);
        app.apply_fx_add(outcome);
        app.nav.commit_undo(before, "add effect");
        press(&mut app, crossterm::event::KeyCode::Char('u'));
        let chain = &app.nav.tracks[index].fx_chain;
        assert_eq!(chain.len(), 1, "the reverb came back out");
        let state = &chain[0].plugin.as_ref().unwrap().state;
        assert_eq!(&state[..], &fixture_state([-6.0, 0.0])[..], "the turned gain was lost");
    }

    /// An export of a song with a late plugin starts on the song's first
    /// sample, not after the delay compensation's gap: a note at the top
    /// on a track with no latency sounds from the very start of the file.
    #[test]
    fn an_export_starts_on_the_songs_first_sample_whatever_the_plugins_delay() {
        use phosphor_app::render::{self, Progress, Song, Span};
        use phosphor_core::clip::NoteSnapshot;
        let sine = fixture_plugin(phosphor_test_plugin::SINE_ID, true);
        let delay = fixture_plugin(phosphor_test_plugin::DELAY_ID, false);
        let mut app = app();
        let bar = 4 * phosphor_core::transport::Transport::PPQ;
        let note = || vec![NoteSnapshot::new(69, 127, 0, bar / 2)];
        for late in [false, true] {
            app.create_instrument_track(InstrumentType::Plugin(sine));
            if late {
                let outcome = app.nav.add_fx(FxType::Plugin(delay));
                app.apply_fx_add(outcome);
            }
            app.nav.current_track_mut().unwrap().clips = vec![Clip::of_notes(0, bar, note())];
        }
        let _engine = app.drain_mixer_commands();
        app.nav.refresh_plugins();
        let song = Song::of(&app.nav);
        let mut out = Vec::new();
        let span = Span { start: 0, end: bar, tail: false };
        let done = render::render(&song, span, 44_100, 1, &Progress::default(), |block| {
            out.extend_from_slice(block);
            Ok(())
        })
        .unwrap();
        let first = out.chunks(2).position(|f| f[0].abs() > 1e-6).unwrap();
        assert!(first < 4, "the song starts {first} frames into the file");
        assert_eq!(done.frames, render::span_frames(span, 44_100, &app.nav.tempo), "and lasts the song, no more");
    }

    #[test]
    fn a_plugin_with_latency_says_so_and_the_mix_is_kept_in_time() {
        use phosphor_core::mixer::MixerCommand;
        let delay = fixture_plugin(phosphor_test_plugin::DELAY_ID, false);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        // What was sent is kept, as an engine would keep it: a plugin
        // dropped with its command is put away, and its delay with it.
        let mut engine = app.drain_mixer_commands();
        let outcome = app.nav.add_fx(FxType::Plugin(delay));
        app.apply_fx_add(outcome);
        let message = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        // 64 samples at 44.1 kHz.
        assert!(message.ends_with("added at slot 1 \u{b7} 1.5 ms delay"), "{message}");
        let slot = &app.nav.current_track().unwrap().fx_chain[0];
        assert_eq!(plugins::latency::of_slot(slot.plugin.as_ref()), phosphor_test_plugin::DELAY_LATENCY);

        // The next frame plans the compensation: every other track waits.
        let mut total = |app: &mut App| {
            app.sync_compensation();
            let sent = app.drain_mixer_commands();
            let total = sent.iter().find_map(|c| match c {
                MixerCommand::SetCompensation(plan) => Some(plan.total),
                _ => None,
            });
            engine.extend(sent);
            total
        };
        assert_eq!(total(&mut app), Some(phosphor_test_plugin::DELAY_LATENCY as usize));
        assert_eq!(app.nav.audio_setup.plugin_delay, phosphor_test_plugin::DELAY_LATENCY as usize);
        assert_eq!(total(&mut app), None, "nothing changed, nothing sent");

        // Bypassed, the delay is off the path, and so is its compensation.
        app.toggle_fx_bypass(0);
        assert_eq!(total(&mut app), Some(0));
        assert_eq!(app.nav.audio_setup.plugin_delay, 0);
    }

    /// `/` on a plugin's panel finds a control by name as it is typed;
    /// Enter keeps the cursor there, Esc puts it back, and while it is
    /// typed every key is the search's — a space is not the menu.
    #[test]
    fn slash_finds_a_control_on_a_plugins_panel() {
        use crossterm::event::KeyCode;
        let sine = fixture_plugin(phosphor_test_plugin::SINE_ID, true);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Plugin(sine));
        let _engine = app.drain_mixer_commands();
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = 0;

        press(&mut app, KeyCode::Char('/'));
        assert!(app.nav.control_search.is_some(), "the search did not start");
        for ch in ['o', 'c', 't'] {
            press(&mut app, KeyCode::Char(ch));
        }
        assert_eq!(app.nav.clip_view.synth_param_cursor, 1, "octave was not found");
        let shown = crate::test_support::screen(&app, 120, 40);
        assert!(shown.contains("-- FIND --") && shown.contains("find: oct"), "{shown}");
        press(&mut app, KeyCode::Char(' '));
        assert!(!app.nav.space_menu.open, "a space is part of the name being typed");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.clip_view.synth_param_cursor, 0, "esc puts the cursor back");
        assert!(app.nav.control_search.is_none());

        press(&mut app, KeyCode::Char('/'));
        press(&mut app, KeyCode::Char('o'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.synth_param_cursor, 1, "enter keeps it");
        assert!(app.nav.control_search.is_none());
    }

    /// A letter typed into the find field is a letter: `u` in "tune" does
    /// not undo, and `'` does not arm a section jump that the next digit
    /// would fire.
    #[test]
    fn the_find_field_types_u_and_quote_as_letters() {
        use crossterm::event::KeyCode;
        let sine = fixture_plugin(phosphor_test_plugin::SINE_ID, true);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Plugin(sine));
        let _engine = app.drain_mixer_commands();
        // A mute is the step a stray `u` would take back.
        app.nav.focus_pane(Pane::Tracks);
        press(&mut app, KeyCode::Char('m'));
        let muted = |app: &App| app.nav.tracks[app.nav.track_cursor].muted;
        assert!(muted(&app) && app.nav.undo_stack.can_undo(), "m did not make an undo step");
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;

        press(&mut app, KeyCode::Char('/'));
        for ch in "tune'1".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        assert!(muted(&app), "u in the search undid the mute");
        assert!(app.nav.undo_stack.can_undo() && !app.nav.undo_stack.can_redo(), "the undo history moved");
        assert!(!app.jump_armed, "' in the search armed a section jump");
        assert_eq!(app.nav.control_search.as_ref().map(|s| s.text.as_str()), Some("tune'1"));
    }

    /// The plugin list's filter is a field too: `'` is part of the search,
    /// not a section jump — even as the first letter.
    #[test]
    fn the_plugin_list_takes_a_quote_as_a_letter() {
        use crossterm::event::KeyCode;
        let mut app = app();
        app.nav.fx_menu.open_at_top();
        app.open_plugin_browser();
        assert!(app.nav.plugin_browser().is_some());
        press(&mut app, KeyCode::Char('\''));
        press(&mut app, KeyCode::Char('1'));
        assert!(!app.jump_armed, "' in the plugin list armed a section jump");
        assert_eq!(app.nav.plugin_browser().map(|b| b.filter.as_str()), Some("'1"));

        // ...and so is the add browser's search.
        app.nav.fx_menu.open = false;
        app.nav.fx_menu.plugins = None;
        app.nav.instrument_modal.open_for_track();
        press(&mut app, KeyCode::Char('/'));
        press(&mut app, KeyCode::Char('\''));
        press(&mut app, KeyCode::Char('1'));
        assert!(!app.jump_armed, "' in the add browser's search armed a section jump");
        assert_eq!(app.nav.instrument_modal.filter.as_deref(), Some("'1"));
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
