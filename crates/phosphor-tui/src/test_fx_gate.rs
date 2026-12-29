//! The gate, end to end: menu to mixer, its key, listen that never outlives
//! the panel, the panel, its keys, undo and a session round trip. Its
//! timing is measured in `phosphor_dsp::fx::gate`.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::sidechain::KeyAt;
    use phosphor_app::state::{FxType, InstrumentType};
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::fx::gate::{default_natural_params, recall, PARAM_LOOKAHEAD, PARAM_THRESHOLD, SOUNDS};

    use crate::test_fx_tape::tests::{assert_bit_identical, bin, press, screen, Rig, Tone};
    use crate::ui::fx::{GATE_ROWS, GATE_ROW_KEY, GATE_ROW_LISTEN};

    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
        rig.app.nav.clip_view_visible = true;
    }

    /// **The menu puts it first**, ahead of a vocoder-less chain's EQ.
    #[test]
    fn the_menu_puts_the_gate_first() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::Eq);
        rig.add_fx(track, FxType::Compressor);
        let slot = rig.add_fx(track, FxType::Gate);
        assert_eq!(slot, 0);
        let kinds: Vec<FxType> = rig.app.nav.tracks[track].fx_chain.iter().map(|s| s.fx_type).collect();
        assert_eq!(kinds, [FxType::Gate, FxType::Eq, FxType::Compressor]);
    }

    /// **Open on a loud tone it is the dry track to the bit** (no
    /// lookahead, so no delay), and **keyed to a silent track it shuts**.
    #[test]
    fn open_it_is_the_track_and_a_silent_key_shuts_it() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();
        let mut open = Rig::with_tone();
        let track = open.app.nav.track_cursor;
        open.add_fx(track, FxType::Gate);
        assert_bit_identical(&open.full_render(), &bare, "an open gate");

        let mut keyed = Rig::with_tone();
        let track = keyed.app.nav.track_cursor;
        keyed.app.create_instrument_track(InstrumentType::Synth);
        let quiet = keyed.app.nav.track_cursor;
        let quiet_id = keyed.app.nav.tracks[quiet].mixer_id.expect("an id");
        keyed.app.nav.track_cursor = track;
        let slot = keyed.add_fx(track, FxType::Gate);
        keyed.app.set_key(KeyAt { track, slot }, Some(quiet_id), None);
        let shut = keyed.full_render();
        assert!(bin(&shut, 1_000.0) < 1.0e-6, "a silent key let the tone through: {}", bin(&shut, 1_000.0));
    }

    /// **Listening plays the key and never outlives the panel.**
    #[test]
    fn listen_never_outlives_the_panel() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Gate);
        open_panel(&mut rig, slot);
        let monitor = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].gr.as_ref().unwrap().monitor() & 3;
        rig.app.nav.clip_view.fx.band = GATE_ROW_LISTEN;
        press(&mut rig.app, KeyCode::Enter);
        assert_eq!(monitor(&rig), phosphor_app::fx::gate::LISTEN, "Enter did not listen");
        assert!(screen(&rig.app, 140, 44).contains("-- LISTEN: KEY --"), "no mode tag");
        rig.app.close_fx_panel();
        rig.app.enforce_fx_listen();
        assert_eq!(monitor(&rig), 0, "listening outlived the panel");
    }

    /// **A lookahead is planned as latency**: the mix's delay compensation
    /// reads it from the settings, exactly.
    #[test]
    fn a_lookahead_is_planned_as_latency() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Gate);
        rig.app.set_fx_param(track, slot, PARAM_LOOKAHEAD, 3.0);
        let params = rig.app.nav.tracks[track].fx_chain[slot].params.clone();
        assert_eq!(phosphor_app::fx::latency_of(FxType::Gate, &params, 48_000), 240, "5 ms at 48 kHz");
    }

    /// **A session brings it back, every control and the key.**
    #[test]
    fn a_session_restores_every_control() {
        let dir = std::env::temp_dir().join(format!("phosphor-gate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gate.phos").to_string_lossy().to_string();
        let mut saving = Rig::with_tone();
        let track = saving.app.nav.track_cursor;
        let slot = saving.add_fx(track, FxType::Gate);
        let mut moved = default_natural_params().to_vec();
        recall(2, &mut moved);
        moved[PARAM_THRESHOLD] = -31.0;
        for (index, &value) in moved.iter().enumerate() {
            saving.app.set_fx_param(track, slot, index, value);
        }
        saving.app.do_save(&path);
        let mut rig = Rig::new();
        rig.app.do_load(&path);
        let track = rig.app.nav.tracks.iter().position(|t| t.instrument_type.is_some()).expect("a track");
        let id = rig.app.nav.tracks[track].mixer_id.expect("an id");
        let _ = rig.app.engine.shared.mixer_command_tx.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(Tone::new(1_000.0)) });
        assert_eq!(rig.app.nav.tracks[track].fx_chain[0].fx_type, FxType::Gate);
        assert_eq!(rig.app.nav.tracks[track].fx_chain[0].params, moved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **The panel says what it hears**, and names itself at 60×16.
    #[test]
    fn the_panel_draws_what_its_controls_mean() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Gate);
        open_panel(&mut rig, slot);
        let text = screen(&rig.app, 140, 44);
        for expected in ["GATE", "DRUMS", "TIME", "KEY", "thresh", "return", "range", "attack", "hold", "releas", "flip   gate", "ahead  off", "key    own track", "listen off", "shut", "-40dB"] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }
        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("gat") && small.contains("sound"), "60×16:\n{small}");
    }

    /// **The keys walk every row, turn, recall, open the key list, and `u`
    /// takes the turns back.**
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Gate);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();
        press(&mut rig.app, KeyCode::Char('l'));
        let mut want = default_natural_params().to_vec();
        recall(1, &mut want);
        assert_eq!(params(&rig), want, "kick was not recalled whole");
        assert!(rig.app.live_status().unwrap_or_default().contains(SOUNDS[1].name));
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Char('L'));
        assert_eq!(params(&rig)[PARAM_THRESHOLD], -24.0);
        let mut seen = vec![rig.app.nav.clip_view.fx.band];
        for _ in 0..GATE_ROWS {
            press(&mut rig.app, KeyCode::Char('j'));
            seen.push(rig.app.nav.clip_view.fx.band);
        }
        assert!(seen.contains(&GATE_ROW_KEY) && seen.contains(&GATE_ROW_LISTEN));
        rig.app.nav.clip_view.fx.band = GATE_ROW_KEY;
        press(&mut rig.app, KeyCode::Enter);
        assert!(rig.app.nav.side_picker.is_some(), "Enter on key did not open the list");
        press(&mut rig.app, KeyCode::Esc);
        rig.app.perform_undo();
        rig.app.perform_undo();
        assert_eq!(params(&rig), default_natural_params().to_vec());
    }
}
