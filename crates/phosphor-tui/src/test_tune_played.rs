//! Tune's played notes through the keys: the `from` row's list and its
//! steps as one undo step each, `rest`, `r` learning the strip from the
//! keyboard, a session round trip, and the panel's words.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::{FxType, InstrumentType};
    use phosphor_dsp::fx::tune::{strip_masks, PARAM_FROM, PARAM_NOTE_C, PARAM_NO_NOTE};
    use phosphor_midi::message::MidiMessageType;

    use crate::test_fx_tape::tests::{press, screen, Rig};

    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
        rig.app.nav.clip_view_visible = true;
    }

    /// A voice's track (audio) with Tune, and a melody's (an instrument)
    /// named Lead: the rig, the voice's place, Tune's slot, Lead's id.
    fn voice_and_lead() -> (Rig, usize, usize, usize) {
        let mut rig = Rig::new();
        rig.app.create_instrument_track(InstrumentType::Synth);
        let lead = rig.app.nav.track_cursor;
        rig.app.nav.tracks[lead].name = "Lead".into();
        let lead_id = rig.app.nav.tracks[lead].mixer_id.expect("an id");
        rig.app.create_audio_track();
        let voice = rig.app.nav.track_cursor;
        let slot = rig.add_fx(voice, FxType::Tune);
        open_panel(&mut rig, slot);
        (rig, voice, slot, lead_id)
    }

    fn params(rig: &Rig, track: usize, slot: usize) -> Vec<f32> {
        rig.app.nav.tracks[track].fx_chain[slot].params.clone()
    }

    /// **`from` is a list, as a sidechain's source is**: Enter opens off,
    /// the keyboard and Lead; Lead chosen sets the control and the key
    /// together, and one `u` takes both back.
    #[test]
    fn from_picks_a_track_as_one_undo_step() {
        let (mut rig, voice, slot, lead_id) = voice_and_lead();
        rig.app.nav.clip_view.fx.band = PARAM_FROM;
        press(&mut rig.app, KeyCode::Enter);
        let labels: Vec<String> = rig.app.nav.side_picker.as_ref().expect("the list").choices.iter().map(|c| c.label.clone()).collect();
        assert_eq!(labels, ["off", "keyboard", "Lead"]);
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Enter);
        assert!(rig.app.nav.side_picker.is_none());
        assert_eq!(params(&rig, voice, slot)[PARAM_FROM], 2.0);
        assert_eq!(rig.app.nav.tracks[voice].fx_chain[slot].key.source, Some(lead_id));
        press(&mut rig.app, KeyCode::Char('u'));
        assert_eq!(params(&rig, voice, slot)[PARAM_FROM], 0.0, "one u took the choice back");
        assert_eq!(rig.app.nav.tracks[voice].fx_chain[slot].key.source, None, "and the key with it");
    }

    /// **`h`/`l` step `from`**, and `rest` turns only once notes are
    /// played to: greyed before, pass and key after.
    #[test]
    fn h_and_l_step_from_and_rest_waits_for_played_notes() {
        let (mut rig, voice, slot, _) = voice_and_lead();
        rig.app.nav.clip_view.fx.band = PARAM_NO_NOTE;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig, voice, slot)[PARAM_NO_NOTE], 0.0, "rest is greyed with from off");
        rig.app.nav.clip_view.fx.band = PARAM_FROM;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig, voice, slot)[PARAM_FROM], 1.0, "the keyboard");
        assert_eq!(rig.app.nav.tracks[voice].fx_chain[slot].key.source, None, "the keyboard names no track");
        press(&mut rig.app, KeyCode::Char('j'));
        assert_eq!(rig.app.nav.clip_view.fx.band, PARAM_NO_NOTE, "rest comes after from");
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig, voice, slot)[PARAM_NO_NOTE], 1.0);
    }

    /// **`r` learns the strip from the keyboard**: the notes played on,
    /// the rest out, one undo step; Esc leaves it as it was.
    #[test]
    fn r_learns_the_scale_from_the_keyboard() {
        let (mut rig, voice, slot, _) = voice_and_lead();
        press(&mut rig.app, KeyCode::Char('r'));
        assert!(rig.app.nav.tune_learn.is_some(), "r listens");
        assert!(screen(&rig.app, 100, 30).contains("-- LEARN --"), "the mode tag says so");
        for note in [62u8, 64, 65, 67, 69, 70, 72] {
            rig.app.handle_tap_event(MidiMessageType::NoteOn { channel: 0, note, velocity: 90 }, None);
        }
        press(&mut rig.app, KeyCode::Enter);
        assert!(rig.app.nav.tune_learn.is_none());
        let d_minor: u16 = [2, 4, 5, 7, 9, 10, 0].iter().fold(0, |m, c| m | 1 << c);
        assert_eq!(strip_masks(&params(&rig, voice, slot)), (d_minor, 0, 0x0FFF & !d_minor));
        press(&mut rig.app, KeyCode::Char('u'));
        assert_eq!(strip_masks(&params(&rig, voice, slot)), (0, 0, 0), "one u takes the whole scale back");
        press(&mut rig.app, KeyCode::Char('r'));
        rig.app.handle_tap_event(MidiMessageType::NoteOn { channel: 0, note: 61, velocity: 90 }, None);
        press(&mut rig.app, KeyCode::Esc);
        assert!(rig.app.nav.tune_learn.is_none());
        assert_eq!(strip_masks(&params(&rig, voice, slot)), (0, 0, 0), "Esc wrote nothing");
        assert!((PARAM_NOTE_C..PARAM_NOTE_C + 12).all(|i| params(&rig, voice, slot)[i] == 0.0));
    }

    /// **A session brings back where the notes come from**: the control,
    /// `rest`, and the track by name.
    #[test]
    fn a_session_keeps_where_the_notes_come_from() {
        let dir = std::env::temp_dir().join(format!("phosphor-tune-played-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tune.phos").to_string_lossy().to_string();
        let (mut saving, voice, slot, lead_id) = voice_and_lead();
        let at = phosphor_app::sidechain::KeyAt { track: voice, slot };
        saving.app.set_tune_from(at, Some(lead_id));
        saving.app.set_fx_param(voice, slot, PARAM_NO_NOTE, 1.0);
        saving.app.do_save(&path);
        let mut rig = Rig::new();
        rig.app.do_load(&path);
        let voice = rig.app.nav.tracks.iter().position(|t| t.fx_chain.iter().any(|f| f.fx_type == FxType::Tune)).expect("the voice");
        let lead = rig.app.nav.tracks.iter().position(|t| t.name == "Lead").expect("Lead");
        let fx = &rig.app.nav.tracks[voice].fx_chain[0];
        assert_eq!((fx.params[PARAM_FROM], fx.params[PARAM_NO_NOTE]), (2.0, 1.0));
        assert_eq!(fx.key.source, rig.app.nav.tracks[lead].mixer_id, "played to Lead again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Through the whole path, a key held moves the voice to it**: a
    /// 1 kHz tone (B5, 21 cents sharp) on an instrument's track, Tune on it
    /// playing to this track's keys. Nothing held, the tone passes as it
    /// is; C6 held, it comes out at C6.
    #[test]
    fn a_key_held_moves_the_voice_through_the_mixer() {
        use crate::test_fx_tape::tests::bin;
        use phosphor_dsp::fx::tune::{PARAM_FLEX, PARAM_HUMANIZE, PARAM_SPEED};
        use phosphor_midi::message::MidiMessage;
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Tune);
        for (param, value) in [(PARAM_SPEED, 0.0), (PARAM_FLEX, 0.0), (PARAM_HUMANIZE, 0.0)] {
            rig.app.set_fx_param(track, slot, param, value);
        }
        // From another track whose keys are played: the keyed road.
        rig.app.create_instrument_track(InstrumentType::Synth);
        let lead = rig.app.nav.track_cursor;
        let lead_id = rig.app.nav.tracks[lead].mixer_id;
        rig.app.set_tune_from(phosphor_app::sidechain::KeyAt { track, slot }, lead_id);
        rig.app.nav.route_live_input();
        let passing = rig.full_render();
        assert!(bin(&passing, 1_000.0) > 10.0 * bin(&passing, 1_046.5), "nothing held: the tone as it is");
        let c6 = MidiMessage { received_micros: None, message_type: MidiMessageType::NoteOn { channel: 0, note: 84, velocity: 100 }, raw: [0x90, 84, 100], len: 3 };
        let mut out = vec![0.0f32; 256 * 2];
        rig.mixer.process(&mut out, &[c6], &rig.transport);
        let _ = rig.render(100);
        let held = rig.render(400);
        assert!(bin(&held, 1_046.5) > 10.0 * bin(&held, 1_000.0), "C6 held: the tone at C6 ({} against {})", bin(&held, 1_046.5), bin(&held, 1_000.0));
    }

    /// **A strip cell clicked turns its note round**, as Enter on it does;
    /// on a frozen track the click asks to unfreeze and changes nothing,
    /// while walking onto and along the strip only moves.
    #[test]
    fn a_strip_click_turns_the_note_and_a_frozen_track_asks() {
        use crate::test_mouse::{click, frame_at};
        use crate::test_picture_handles::BIG;
        use crate::ui::hit::{Control, Target};
        use phosphor_dsp::fx::tune::{note_rule, NoteRule};
        let mut app = crate::test_mouse_controls::fx_app(&[FxType::Tune], false);
        frame_at(&mut app, BIG.0, BIG.1);
        let rule = |app: &crate::app::App, c: usize| note_rule(&app.nav.current_track().unwrap().fx_chain[0].params, c);
        click(&mut app, Target::Control(Control::Fx(PARAM_NOTE_C + 4)));
        assert_eq!(rule(&app, 4), NoteRule::Bypass, "a note it lands on goes free");
        frame_at(&mut app, BIG.0, BIG.1);
        click(&mut app, Target::Control(Control::Fx(PARAM_NOTE_C + 4)));
        assert_eq!(rule(&app, 4), NoteRule::Remove, "free goes out");
        assert_eq!(app.nav.clip_view.fx.band, PARAM_NOTE_C + 4, "the cursor on the note clicked");
        // Frozen: the click asks, and nothing changes.
        crate::test_frozen_handles::freeze(&mut app);
        let before = app.nav.current_track().unwrap().fx_chain[0].params.clone();
        // The button let go, as a terminal reports it after a click.
        let at = crate::test_mouse::spot(&app, Target::Control(Control::Fx(PARAM_NOTE_C + 4)));
        crate::test_mouse::mouse(&mut app, crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left), at, crossterm::event::KeyModifiers::NONE);
        for key in ['n', 'n', 'l'] {
            press(&mut app, KeyCode::Char(key));
            assert!(
                !app.nav.confirm_modal.open,
                "{key} on the strip asked to unfreeze: {} (band {})",
                app.nav.confirm_modal.message,
                app.nav.clip_view.fx.band
            );
        }
        frame_at(&mut app, BIG.0, BIG.1);
        click(&mut app, Target::Control(Control::Fx(PARAM_NOTE_C + 7)));
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.message.contains("frozen"), "no unfreeze question");
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params, before);
    }

    /// **The computer keyboard plays a vocal's Tune**: on an audio track the
    /// keys are refused until Tune plays to the keyboard; then Ctrl+K's
    /// letters go out through the live door, reach the engine, and Tune
    /// holds their notes.
    #[test]
    fn the_computer_keyboard_plays_a_vocals_tune() {
        use crate::test_support::{press_ctrl, type_line};
        use phosphor_midi::message::MidiMessage;
        let (mut rig, voice, slot, _) = voice_and_lead();
        rig.app.nav.track_cursor = voice;
        rig.app.nav.route_live_input();
        press_ctrl(&mut rig.app, 'k');
        type_line(&mut rig.app, "a");
        assert!(rig.app.live_sent.is_empty(), "with from off, an audio track's keys go nowhere");
        press(&mut rig.app, KeyCode::Esc);
        rig.app.set_tune_from(phosphor_app::sidechain::KeyAt { track: voice, slot }, rig.app.nav.tracks[voice].mixer_id);
        press_ctrl(&mut rig.app, 'k');
        type_line(&mut rig.app, "ad");
        let sent: Vec<MidiMessage> = rig.app.live_sent.iter().filter_map(|b| MidiMessage::from_bytes(b)).collect();
        assert!(sent.iter().any(|m| m.raw[0] & 0xF0 == 0x90), "the letters played notes: {:?}", rig.app.live_sent);
        rig.settle_commands();
        let mut out = vec![0.0f32; 64 * 2];
        rig.mixer.process(&mut out, &sent, &rig.transport);
        // Held from when their sound comes out, Tune's delay on.
        let _ = rig.render(10);
        let meter = rig.app.nav.tracks[voice].fx_chain[slot].pitch.clone().expect("Tune's meter");
        let held = meter.now().held.expect("Tune plays to the keyboard");
        // One note at a time on the keys: D let go of C, so E is held.
        assert_eq!(held, 1 << 4, "E held in Tune: {held:#b}");
    }

    /// **`r` learns from the computer keyboard** on a vocal's Tune, from off
    /// or not: Ctrl+K's letters are the scale, Enter keeps it.
    #[test]
    fn r_learns_the_scale_from_the_computer_keyboard() {
        use crate::test_support::{press_ctrl, type_line};
        let (mut rig, voice, slot, _) = voice_and_lead();
        rig.app.nav.track_cursor = voice;
        rig.app.nav.route_live_input();
        press(&mut rig.app, KeyCode::Char('r'));
        press_ctrl(&mut rig.app, 'k');
        type_line(&mut rig.app, "asdfghj");
        press_ctrl(&mut rig.app, 'k');
        press(&mut rig.app, KeyCode::Enter);
        let c_major: u16 = [0, 2, 4, 5, 7, 9, 11].iter().fold(0, |m, c| m | 1 << c);
        assert_eq!(strip_masks(&params(&rig, voice, slot)), (c_major, 0, 0x0FFF & !c_major), "the white keys are the scale");
    }

    /// **The panel says where the notes come from**, at 60×16 too, and a
    /// track deleted reads missing.
    #[test]
    fn the_panel_names_where_the_notes_come_from() {
        let (mut rig, voice, slot, lead_id) = voice_and_lead();
        let at = phosphor_app::sidechain::KeyAt { track: voice, slot };
        rig.app.set_tune_from(at, Some(lead_id));
        let wide = screen(&rig.app, 140, 44);
        assert!(wide.contains("from Lead"), "{wide}");
        assert!(wide.contains("nothing held \u{b7} passing"), "{wide}");
        let small = screen(&rig.app, 60, 16);
        assert!(!small.is_empty());
        // Lead deleted: its name stays, missing.
        let lead = rig.app.nav.tracks.iter().position(|t| t.mixer_id == Some(lead_id)).unwrap();
        rig.app.nav.tracks.remove(lead);
        let voice = rig.app.nav.tracks.iter().position(|t| t.fx_chain.iter().any(|f| f.fx_type == FxType::Tune)).unwrap();
        rig.app.nav.track_cursor = voice;
        assert!(screen(&rig.app, 140, 44).contains("Lead (missing)"));
    }
}
