//! The master's page and its mono check, and effects copied between strips,
//! driven the way a player drives them: keys, clicks, what the mixer is
//! told and what the screen says.

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_shift, screen};
    use crossterm::event::KeyCode;
    use phosphor_core::mixer::MixerCommand;

    fn app() -> App {
        App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn master(app: &App) -> usize {
        app.nav.tracks.iter().position(TrackState::is_master).unwrap()
    }

    fn on_cell(app: &mut App, index: usize, cell: TrackElement) {
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_cursor = index;
        app.nav.track_selected = true;
        app.nav.track_element = cell;
    }

    /// The master's page, open in the clip view, reads the mix: the tap
    /// goes to the mixer while the page is up and comes back when it goes;
    /// the loudness line is on the page at 140 columns and at 60×16; Enter
    /// on the page measures again from now.
    #[test]
    fn the_master_page_reads_the_mix_only_while_it_is_up() {
        let mut app = app();
        let m = master(&app);
        app.nav.tracks[m].fx_chain = vec![FxInstance::new(FxType::Eq, phosphor_app::fx::default_params(FxType::Eq))];
        on_cell(&mut app, m, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.master_page_shown(), "the master's rack did not open beside its page");
        let _ = app.drain_mixer_commands();
        app.follow_master(false);
        assert!(app.nav.master.meter.is_some());
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetScopeTap(Some(_)))), "no tap went to the mixer");
        // A second frame sends nothing more.
        app.follow_master(false);
        assert!(app.drain_mixer_commands().is_empty());
        // Tall: a line for each part. Short: the reading on one line.
        let tall = screen(&app, 140, 40);
        for part in ["safety limiter", "level", "mute", "mono", "loudness", "LUFS", "TP"] {
            assert!(tall.contains(part), "no {part} on the page:\n{tall}");
        }
        let short = screen(&app, 60, 16);
        assert!(short.contains("LUFS-S") && short.contains(" I \u{00b7} pk"), "no one-line reading at 60x16:\n{short}");
        // The page has the keys: the level held and turned, mute, mono,
        // and Enter on the loudness measures again.
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.clip_view.focus, ClipViewFocus::PianoRoll, "l did not reach the page");
        let before = app.nav.tracks[m].volume;
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('h'));
        assert!(app.nav.tracks[m].volume < before, "the held level did not turn down");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.master.held);
        assert!(app.nav.master_page_shown(), "esc on the held level left the page");
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.tracks[m].muted, "enter on mute did not mute the master");
        press(&mut app, KeyCode::Char('m'));
        assert!(!app.nav.tracks[m].muted);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.master.mono, "enter on mono did not throw it");
        app.toggle_mono();
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert!(app.live_status().unwrap_or_default().contains("measuring again"));
        // Closed: the tap comes home.
        app.nav.clip_view_visible = false;
        app.follow_master(false);
        assert!(app.nav.master.meter.is_none());
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetScopeTap(None))));
    }

    /// Enter on the master's `mono` cell turns the mono check on: the
    /// mixer is told, the mode tag says so, the export panel says the file
    /// stays stereo — and it is no undo step and not in the file.
    #[test]
    fn the_mono_check_is_told_shown_and_never_saved() {
        let mut app = app();
        let m = master(&app);
        on_cell(&mut app, m, TrackElement::Label);
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.track_element, TrackElement::Mono, "the cursor did not reach the mono cell");
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.master.mono);
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetMonoCheck(true))));
        app.nav.escape();
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("-- MONO --"), "no mode tag:\n{shown}");
        assert!(shown.contains("mono"));
        app.nav.export.open = true;
        assert!(screen(&app, 140, 40).contains("the export is stereo"));
        app.nav.export.open = false;
        assert!(!app.nav.undo_stack.can_undo(), "the mono check was an undo step");
        // Off again from the master's menu.
        app.toggle_mono();
        assert!(!app.nav.master.mono);
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetMonoCheck(false))));
    }

    /// `y` on a track's EQ and `p` in the master's rack: the master has the
    /// EQ with the track's settings, the engine is sent it, and one `u`
    /// takes it off. A full chain refuses, saying what to do.
    #[test]
    fn an_effect_copies_from_a_track_to_the_master() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        let mut eq = phosphor_app::fx::default_params(FxType::Eq);
        eq[0] += 1.0;
        app.nav.tracks[track].fx_chain = vec![FxInstance::new(FxType::Eq, eq.clone())];
        app.install_chain(track);
        on_cell(&mut app, track, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        app.nav.clip_view.fx_cursor = app.nav.tracks[track].midi_fx.len();
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.rack_copied.effect.is_some(), "y did not copy the eq");
        let m = master(&app);
        on_cell(&mut app, m, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc); // the empty master's add menu
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(app.nav.tracks[m].fx_chain.len(), 1, "p did not paste onto the master");
        assert_eq!(app.nav.tracks[m].fx_chain[0].params, eq, "the settings did not come with it");
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::InstallFx { target: phosphor_core::fx::FxTarget::Master, .. })));
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[m].fx_chain.is_empty(), "one undo did not take the paste back");
        // Six is the most.
        app.nav.tracks[m].fx_chain =
            (0..phosphor_core::fx::MAX_FX_SLOTS).map(|_| FxInstance::new(FxType::Eq, eq.clone())).collect();
        app.install_chain(m);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(app.nav.tracks[m].fx_chain.len(), phosphor_core::fx::MAX_FX_SLOTS);
        assert!(app.live_status().unwrap_or_default().contains("chain is full"));
    }

    /// `Y` copies a return's whole chain and `P` on another strip asks
    /// before it replaces one there; yes puts the chain in its place as one
    /// undo step.
    #[test]
    fn a_whole_chain_pastes_over_another_after_asking() {
        let mut app = app();
        let a = app.nav.return_row(phosphor_core::fx::ReturnSlot::at(0)).unwrap();
        let b = app.nav.return_row(phosphor_core::fx::ReturnSlot::at(1)).unwrap();
        assert_eq!(app.nav.tracks[a].fx_chain[0].fx_type, FxType::Reverb);
        on_cell(&mut app, a, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, 'Y');
        assert_eq!(app.nav.rack_copied.chain.as_ref().map(Vec::len), Some(1));
        on_cell(&mut app, b, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, 'P');
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.kind == ConfirmKind::ReplaceChain, "P did not ask");
        assert!(app.nav.confirm_modal.message.contains("replace 1 effect on dly"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.nav.tracks[b].fx_chain[0].fx_type, FxType::Reverb, "yes did not put the reverb on B");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks[b].fx_chain[0].fx_type, FxType::Delay, "one undo did not bring the delay back");
    }
}
