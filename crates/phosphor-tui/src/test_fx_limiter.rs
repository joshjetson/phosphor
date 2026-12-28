//! The limiter, end to end: the menu, the panel behind its slot, its keys
//! and undo, the listen switch that never outlives the panel, and the
//! master's aim from the key to the knob.
//!
//! The DSP is held to the plan's measurements in `phosphor_dsp::fx::limiter`
//! and the adapter in `phosphor_app::fx::limiter`; what is under test here
//! is everything between, on the tape's rig.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::{Clip, ConfirmKind, FxType};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_dsp::fx::limiter::{
        default_natural_params, LISTEN_DELTA, LISTEN_MATCHED, LISTEN_WATCHED, PARAM_GAIN, PARAM_RELEASE, PARAM_STYLE, STYLES,
    };

    use crate::test_fx_tape::tests::{press, screen, Rig};
    use crate::ui::fx::LIMITER_ROW_LISTEN;

    /// Open the panel of `slot` on the current track, focused, as Enter on
    /// its slot does.
    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.open_fx_panel(slot);
        rig.app.nav.clip_view_visible = true;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    fn monitor(rig: &Rig, track: usize, slot: usize) -> u8 {
        rig.app.nav.tracks[track].fx_chain[slot].gr.as_ref().map_or(0, |m| m.monitor())
    }

    /// **The menu adds one at the end of the chain**, after a delay and a
    /// reverb, and says the delay it brings.
    #[test]
    fn the_menu_adds_a_limiter_last() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::Reverb);
        rig.add_fx(track, FxType::Delay);
        rig.app.nav.fx_menu.open = true;
        rig.app.nav.fx_menu.cursor = FxType::ALL.iter().position(|f| *f == FxType::Limiter).expect("in the menu");
        rig.app.fx_menu_choose();
        let kinds: Vec<FxType> = rig.app.nav.tracks[track].fx_chain.iter().map(|s| s.fx_type).collect();
        assert_eq!(kinds, [FxType::Delay, FxType::Reverb, FxType::Limiter]);
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("limiter added at slot 3") && status.contains("ms delay"), "the status bar said {status:?}");
    }

    /// **The panel draws its face** — the style, the boxes, the listen
    /// switch, the meter and the delay — and in the smallest terminal still
    /// keeps the meter line.
    #[test]
    fn the_panel_draws_its_face_and_folds_small() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Limiter);
        open_panel(&mut rig, slot);
        let text = screen(&rig.app, 140, 44);
        for expected in ["LIMITER", "CLEAN", "LIMIT", "CLIP", "LISTEN", "gain", "ceil", "releas", "listen", "ms delay", "GR", "last"] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }
        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("lim") && small.contains("GR"), "60×16:\n{small}");
        let wide = screen(&rig.app, 200, 50);
        assert!(wide.contains("LIMITER"), "200×50:\n{wide}");
    }

    /// **The keys turn it and `u` takes it back**: it opens on the gain, a
    /// press is a tenth, a stride a whole decibel; the style writes its
    /// release; and every turn undoes.
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Limiter);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();
        assert_eq!(rig.app.nav.clip_view.fx.band, PARAM_GAIN, "it did not open on the gain");
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_GAIN], 0.1);
        press(&mut rig.app, KeyCode::Char('L'));
        assert_eq!(params(&rig)[PARAM_GAIN], 1.1);
        rig.app.nav.clip_view.fx.band = PARAM_STYLE;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!((params(&rig)[PARAM_STYLE], params(&rig)[PARAM_RELEASE]), (1.0, STYLES[1].release_ms), "the style did not bring its release");
        for _ in 0..8 {
            rig.app.perform_undo();
        }
        assert_eq!(params(&rig), default_natural_params().to_vec(), "undo did not take it all back");
    }

    /// **Listening never outlives the panel**: Enter on the listen row goes
    /// matched, then delta; leaving the panel puts the limiter back on the
    /// speakers; a bypassed limiter refuses, saying why.
    #[test]
    fn listening_never_outlives_the_panel() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Limiter);
        open_panel(&mut rig, slot);
        rig.app.enforce_limiter_listen();
        assert_eq!(monitor(&rig, track, slot), LISTEN_WATCHED, "an open panel does not measure");
        rig.app.nav.clip_view.fx.band = LIMITER_ROW_LISTEN;
        press(&mut rig.app, KeyCode::Enter);
        assert_eq!(monitor(&rig, track, slot), LISTEN_MATCHED | LISTEN_WATCHED);
        assert!(screen(&rig.app, 140, 44).contains("-- LISTEN: MATCHED --"), "no mode tag");
        press(&mut rig.app, KeyCode::Enter);
        assert_eq!(monitor(&rig, track, slot), LISTEN_DELTA | LISTEN_WATCHED);
        rig.app.close_fx_panel();
        rig.app.enforce_limiter_listen();
        assert_eq!(monitor(&rig, track, slot), 0, "listening outlived the panel");

        open_panel(&mut rig, slot);
        rig.app.toggle_fx_bypass(slot);
        rig.app.nav.clip_view.fx.band = LIMITER_ROW_LISTEN;
        press(&mut rig.app, KeyCode::Enter);
        assert_eq!(monitor(&rig, track, slot) & 3, 0, "a bypassed limiter was listened to");
        assert!(rig.app.live_status().unwrap_or_default().contains("nothing to compare"));
    }

    /// **Aim, from the key to the knob.** On a track it says where it
    /// works; on the master it asks, renders, lands the gain on the knob as
    /// one step, and `u` puts the old gain back.
    #[test]
    fn aim_lands_on_the_knob_and_undoes() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let notes = [48u8, 55, 64].iter().map(|&n| NoteSnapshot::new(n, 110, 0, 1_800)).collect();
        rig.app.nav.tracks[track].clips = vec![Clip::of_notes(0, 4 * 4 * phosphor_core::transport::Transport::PPQ, notes)];
        let on_track = rig.add_fx(track, FxType::Limiter);
        open_panel(&mut rig, on_track);
        press(&mut rig.app, KeyCode::Char('A'));
        assert!(rig.app.live_status().unwrap_or_default().contains("master's limiter"), "a track's limiter was aimed");

        let master = rig.app.nav.tracks.iter().position(phosphor_app::state::TrackState::is_master).expect("a master");
        let slot = rig.add_fx(master, FxType::Limiter);
        rig.app.nav.track_cursor = master;
        open_panel(&mut rig, slot);
        press(&mut rig.app, KeyCode::Char('A'));
        assert!(rig.app.nav.confirm_modal.open && rig.app.nav.confirm_modal.kind == ConfirmKind::AimLimiter, "aim did not ask");
        rig.app.nav.confirm_modal.open = false;
        rig.app.execute_confirm(ConfirmKind::AimLimiter);
        for _ in 0..600 {
            rig.app.poll_aim();
            if rig.app.aim_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let gain = rig.app.nav.tracks[master].fx_chain[slot].params[PARAM_GAIN];
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(gain > 0.0 && status.contains("LUFS") && status.contains("u undoes"), "gain {gain}, status {status:?}");
        rig.app.perform_undo();
        assert_eq!(rig.app.nav.tracks[master].fx_chain[slot].params[PARAM_GAIN], 0.0, "u did not put the gain back");
    }
}
