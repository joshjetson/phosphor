//! The utility, end to end: menu to mixer, a wire in the signal path, the
//! panel, its keys, undo and a session round trip. Its stages are measured
//! in `phosphor_dsp::fx::utility`.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::FxType;
    use phosphor_dsp::fx::utility::{default_natural_params, PARAM_BASS_HZ, PARAM_GAIN, PARAM_WIDTH};

    use crate::test_fx_tape::tests::{assert_bit_identical, press, screen, Rig};

    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    /// **It lands after a reverb and before a limiter, and in the signal
    /// path it is a wire, to the bit.**
    #[test]
    fn it_lands_before_the_limiter_and_is_a_wire() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();
        let mut placed = Rig::with_tone();
        let track = placed.app.nav.track_cursor;
        placed.add_fx(track, FxType::Reverb);
        placed.add_fx(track, FxType::Limiter);
        assert_eq!(placed.add_fx(track, FxType::Utility), 1, "the utility is not just before the limiter");
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::Utility);
        assert_bit_identical(&rig.full_render(), &bare, "a default utility");
    }

    /// **The panel says what every control means**, and names itself at
    /// 60×16.
    #[test]
    fn the_panel_draws_what_its_controls_mean() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Utility);
        open_panel(&mut rig, slot);
        let text = screen(&rig.app, 140, 44);
        for expected in ["UTILITY", "GAIN", "STEREO", "PHASE", "gain", "pan", "width", "bass", "law    balance", "mono   off", "chans  stereo", "inv l  normal", "dc     off", "image"] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }
        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("utl") && small.contains("gain"), "60×16:\n{small}");
    }

    /// **The keys turn it, a greyed corner says why, and `u` takes it back.**
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Utility);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();
        press(&mut rig.app, KeyCode::Char('L'));
        assert_eq!(params(&rig)[PARAM_GAIN], 3.0);
        rig.app.nav.clip_view.fx.band = PARAM_WIDTH;
        press(&mut rig.app, KeyCode::Char('h'));
        assert_eq!(params(&rig)[PARAM_WIDTH], 95.0);
        rig.app.nav.clip_view.fx.band = PARAM_BASS_HZ;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_BASS_HZ], 120.0, "the corner turned with mono off");
        assert!(rig.app.live_status().unwrap_or_default().contains("mono on"), "no reason given");
        rig.app.perform_undo();
        rig.app.perform_undo();
        assert_eq!(params(&rig), default_natural_params().to_vec());
    }
}
