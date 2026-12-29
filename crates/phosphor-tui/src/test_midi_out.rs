//! External synths through the real application: the panel and its keys,
//! the port list, undo, saving and reopening, and the renders that refuse
//! a synth on the far end of a cable.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use crate::app::App;
    use crate::state::*;
    use crate::test_fx_tape::tests::{press, screen};
    use phosphor_core::EngineConfig;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// An external-synth track, its `[inst]` tab in front with the keys.
    fn ext_app() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::External);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        let _ = app.drain_mixer_commands();
        app
    }

    fn ext(app: &App) -> phosphor_app::midi_out::External {
        app.nav.tracks[app.nav.track_cursor].external.clone().expect("an external synth")
    }

    #[test]
    fn a_new_external_synth_shows_its_panel_and_no_port() {
        let app = ext_app();
        let track = &app.nav.tracks[app.nav.track_cursor];
        assert_eq!(track.name, phosphor_app::midi_out::UNNAMED);
        assert_eq!(ext(&app), phosphor_app::midi_out::External::default());
        let text = screen(&app, 120, 40);
        assert!(text.contains("EXTERNAL \u{b7} no port"), "{text}");
        assert!(text.contains("program") && text.contains("latency"), "{text}");
        assert!(text.contains(" ext"), "no ext tag on the track row:\n{text}");
    }

    #[test]
    fn the_rows_step_and_a_run_of_presses_is_one_undo() {
        let mut app = ext_app();
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.midi_out.field(), phosphor_app::midi_out::Field::Program);
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(ext(&app).program, Some(2));
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('L'));
        assert_eq!(ext(&app).channel, 4);
        app.perform_undo();
        assert_eq!(ext(&app).channel, 0);
        assert_eq!(ext(&app).program, Some(2));
        app.perform_undo();
        assert_eq!(ext(&app).program, None, "three presses were more than one step");
        app.perform_redo();
        assert_eq!(ext(&app).program, Some(2));
    }

    #[test]
    fn a_port_is_picked_from_the_list_names_the_track_and_undoes() {
        let mut app = ext_app();
        app.nav.midi_out.ports = vec!["Juno-106 MIDI 1".into(), "Phosphor Deck".into()];
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.midi_out.chooser, Some(0));
        let text = screen(&app, 120, 40);
        assert!(text.contains("(none)") && text.contains("Juno-106 MIDI 1"), "{text}");
        assert!(text.contains("(deck)"), "the deck's port is not marked:\n{text}");
        assert!(text.contains("-- MENU --"), "no mode tag for the list:\n{text}");
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.midi_out.chooser, None);
        assert_eq!(ext(&app).port, "Juno-106 MIDI 1");
        assert_eq!(app.nav.tracks[app.nav.track_cursor].name, "juno-106");
        // The port is not open (no MIDI in a test): it shows red, as a
        // missing one does.
        let text = screen(&app, 120, 40);
        assert!(text.contains("not plugged in"), "{text}");
        app.perform_undo();
        assert_eq!(ext(&app).port, "");
        assert_eq!(app.nav.tracks[app.nav.track_cursor].name, phosphor_app::midi_out::UNNAMED);
        // Esc backs out of the list and changes nothing.
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.midi_out.chooser, None);
        assert_eq!(ext(&app).port, "");
    }

    #[test]
    fn a_missing_port_keeps_its_name_in_the_list() {
        let mut app = ext_app();
        let index = app.nav.track_cursor;
        app.nav.tracks[index].external.as_mut().unwrap().port = "Prophet 6".into();
        press(&mut app, KeyCode::Enter);
        let choices = app.nav.midi_out.choices("Prophet 6");
        assert_eq!(app.nav.midi_out.chooser, Some(choices.len() - 1), "the cursor is not on the track's port");
        assert!(!choices.last().unwrap().present);
    }

    #[test]
    fn an_external_synth_saves_and_reopens_with_its_settings() {
        let dir = std::env::temp_dir().join(format!("phosphor-midi-out-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.phos");
        let mut app = ext_app();
        let index = app.nav.track_cursor;
        let set = phosphor_app::midi_out::External {
            port: "Juno-106 MIDI 1".into(),
            channel: 2,
            bank_msb: Some(1),
            bank_lsb: None,
            program: Some(41),
            latency_tenths: 35,
        };
        app.nav.tracks[index].external = Some(set.clone());
        app.do_save(path.to_str().unwrap());
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"instrument_type\": \"external\""), "{saved}");
        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let track = reopened.nav.tracks.iter().find(|t| t.external_out().is_some()).expect("the external synth came back");
        assert_eq!(track.external.as_ref(), Some(&set));
        reopened.do_save(path.to_str().unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved, "reopening and saving changed the file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn freeze_and_bounce_refuse_an_external_synth() {
        let mut app = ext_app();
        app.freeze_or_unfreeze();
        let said = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        assert!(said.contains("can't render offline"), "{said}");
        app.bounce_key(false);
        let said = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        assert!(said.contains("can't render offline"), "{said}");
    }

    /// `phosphor --export` says an external synth is not in the file, as
    /// the panel asks before it writes one — a script's log is the only
    /// place a player would see it.
    #[test]
    fn the_headless_export_says_an_external_synth_is_not_in_the_file() {
        use phosphor_app::export::headless::{export, Request};
        use phosphor_app::render::Progress;
        let dir = std::env::temp_dir().join(format!("phosphor-ext-headless-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = ext_app();
        let index = app.nav.track_cursor;
        app.nav.tracks[index].clips.push(Clip::of_notes(0, 3840, vec![phosphor_core::clip::NoteSnapshot::new(48, 100, 0, 960)]));
        let session = dir.join("ext.phos");
        assert!(app.do_save(&session.display().to_string()));
        let mut said = Vec::new();
        let out = dir.join("ext.wav");
        let request = Request { session: &session, out: &out, brace: false, rate: None };
        assert!(export(&request, &std::sync::Arc::new(Progress::default()), |line| said.push(line.to_string()), None).is_ok());
        assert!(said.iter().any(|l| l.starts_with("1 external synth(s) play in the room")), "{said:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_late_synth_holds_the_rest_of_the_mix_back() {
        let mut app = ext_app();
        let index = app.nav.track_cursor;
        app.nav.tracks[index].external.as_mut().unwrap().latency_tenths = 100;
        let late = phosphor_app::plugins::latency::of_mirror(&app.nav.tracks, &app.nav.tempo, &app.nav.chord_map, 44_100);
        let id = app.nav.tracks[index].mixer_id.unwrap();
        let frames = late.tracks.iter().find(|t| t.track_id == id).map(|t| t.frames);
        assert_eq!(frames, Some(441), "10 ms at 44.1 kHz");
    }

    #[test]
    fn the_setup_card_has_a_midi_tab_for_the_clock() {
        let mut app = app();
        app.nav.midi_out.ports = vec!["TR-8".into()];
        app.nav.audio_setup.open = true;
        press(&mut app, KeyCode::Tab);
        assert!(app.nav.midi_out.setup_midi);
        let text = screen(&app, 100, 30);
        assert!(text.contains("-- SETUP \u{b7} MIDI --"), "{text}");
        assert!(text.contains("TR-8"), "{text}");
        press(&mut app, KeyCode::Char('l'));
        let said = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        assert!(said.contains("turn its clock on first"), "{said}");
        // Kept for the machine (in a test, the run's own scratch folder),
        // and the screen's straight away.
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.midi_out.clock.of("TR-8").mode, phosphor_midi::out::schedule::ClockMode::Play);
        press(&mut app, KeyCode::Char('L'));
        assert_eq!(app.nav.midi_out.clock.of("TR-8").offset_us, 1_000);
        let text = screen(&app, 100, 30);
        assert!(text.contains("while playing"), "{text}");
        press(&mut app, KeyCode::Tab);
        assert!(!app.nav.midi_out.setup_midi);
    }

    #[test]
    fn the_panel_fits_the_smallest_terminal() {
        let mut app = ext_app();
        app.nav.midi_out.ports = (0..20).map(|i| format!("Port {i}")).collect();
        for (w, h) in [(60, 16), (61, 17), (20, 5), (1, 1)] {
            let _ = screen(&app, w, h);
        }
        press(&mut app, KeyCode::Enter);
        for _ in 0..19 {
            press(&mut app, KeyCode::Char('j'));
        }
        let text = screen(&app, 60, 16);
        assert!(text.contains("Port 18"), "the list did not scroll to its cursor:\n{text}");
    }

    /// On a hardware synth's row the fader and pan say the CC 7 and CC 10
    /// they send; a send says why it does nothing, is not held, and takes
    /// no lane or LFO.
    #[test]
    fn the_strip_of_an_external_synth_says_what_it_sends() {
        let mut app = ext_app();
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Volume;
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('h'));
        let status = app.live_status().unwrap_or_default().to_string();
        assert!(status.starts_with("fader: CC7 "), "{status}");
        press(&mut app, KeyCode::Esc);
        app.nav.track_element = TrackElement::Pan;
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('h'));
        let status = app.live_status().unwrap_or_default().to_string();
        assert!(status.starts_with("pan: CC10 "), "{status}");
        press(&mut app, KeyCode::Esc);
        app.nav.track_element = TrackElement::SendA;
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.element_locked, "a send that sends nothing was held");
        assert_eq!(app.live_status().unwrap_or_default(), phosphor_app::midi_out::NO_SENDS);
        let track = &app.nav.tracks[app.nav.track_cursor];
        let slot = app.nav.return_at_place(0).expect("a new song has return A");
        let send = phosphor_app::lfo::Target::Send(slot);
        assert_eq!(phosphor_app::lfo::taper(track, send).unwrap_err(), phosphor_app::lfo::Refusal::Hardware);
        let lane = phosphor_app::envelope::Param::Control(send);
        assert_eq!(phosphor_app::envelope::taper(track, lane).unwrap_err(), phosphor_app::envelope::Refusal::Hardware);
        assert!(phosphor_app::midi_out::NO_SENDS.chars().count() <= 60);
    }
}
