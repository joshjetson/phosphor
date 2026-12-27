//! Sends, returns and the master, driven the way a player drives them:
//! the keys on the track row and in the strips' racks, the files they save
//! to, and what the mixer is told.

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, screen};
    use crossterm::event::KeyCode;
    use phosphor_core::fx::ReturnSlot;
    use phosphor_core::EngineConfig;

    pub(crate) fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A directory of this test's own.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-sends-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("song.phos")
    }

    fn row(app: &App, pick: impl Fn(&TrackState) -> bool) -> usize {
        app.nav.tracks.iter().position(pick).expect("no such row")
    }

    /// The cursor on `cell` of row `index`, the row selected.
    fn on_cell(app: &mut App, index: usize, cell: TrackElement) {
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_cursor = index;
        app.nav.track_selected = true;
        app.nav.track_element = cell;
    }

    /// A send turned on the track row reads in percent, from off: `l` is
    /// 1%, `L` 10%, typing sets it exactly, and the hint bar says which
    /// return it feeds.
    #[test]
    fn a_send_turns_in_percent_and_takes_a_typed_amount() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        on_cell(&mut app, track, TrackElement::SendA);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('L'));
        let a = ReturnSlot::at(0);
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 10.0);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 11.0);
        let said = app.live_status().unwrap_or_default();
        assert!(said.starts_with("send A \u{2192} rvb: 11%"), "the step does not name the return: {said}");
        // Typed while held: "3", "5", Enter.
        press(&mut app, KeyCode::Char('3'));
        press(&mut app, KeyCode::Char('5'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 35.0);
        assert!(screen(&app, 60, 16).contains(" 35"), "the 60-column row lost the send");
        // One undo takes the whole ride back.
        app.nav.escape();
        press(&mut app, KeyCode::Char('u'));
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks[track].send(a), 0.0, "undo did not close the send");
    }

    /// Enter on a return's `fx` opens its rack with the reverb in it — the
    /// effect can be opened and turned — and its page says who feeds it.
    #[test]
    fn a_returns_reverb_can_be_opened_and_turned() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        app.nav.tracks[track].sends[0] = phosphor_app::sends::gain(50.0);
        let a = row(&app, |t| t.return_slot() == Some(ReturnSlot::at(0)));
        on_cell(&mut app, a, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.focused_pane, Pane::ClipView);
        assert!(!app.nav.fx_menu.open, "a full rack opened the add menu");
        press(&mut app, KeyCode::Enter); // open the reverb
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
        let before = app.nav.tracks[a].fx_chain[0].params.clone();
        press(&mut app, KeyCode::Char('l'));
        assert_ne!(app.nav.tracks[a].fx_chain[0].params, before, "the reverb did not turn");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Strip);
        press(&mut app, KeyCode::Tab);
        let text = screen(&app, 140, 40);
        assert!(text.contains("fed by 1") && text.contains("50%"), "the return's page does not say who feeds it:\n{text}");
    }

    /// The master's `fx` opens its empty rack with the add menu on it, and
    /// the menu lists no MIDI effects there; an EQ chosen goes in and can
    /// be opened.
    #[test]
    fn an_eq_on_the_master_can_be_added_opened_and_turned() {
        let mut app = app();
        let master = row(&app, TrackState::is_master);
        on_cell(&mut app, master, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.fx_menu.open, "the empty master opened without its add menu");
        assert_eq!(app.nav.fx_menu.item_count(), FxType::ALL.len() + 1, "midi effects on the master's menu");
        let eq = FxType::ALL.iter().position(|&f| f == FxType::Eq).unwrap();
        for _ in 0..eq {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[master].fx_chain.first().map(|f| f.fx_type), Some(FxType::Eq));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx, "the master's eq did not open");
        let before = app.nav.tracks[master].fx_chain[0].params.clone();
        press(&mut app, KeyCode::Char('l'));
        assert_ne!(app.nav.tracks[master].fx_chain[0].params, before, "the master's eq did not turn");
        // A track's menu still has them.
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.open_fx_menu();
        assert!(app.nav.fx_menu.item_count() > FxType::ALL.len() + 1);
    }

    /// An effect added to a return goes in 100% wet, on the screen and in
    /// the effect the mixer is sent.
    #[test]
    fn an_effect_added_to_a_return_is_all_wet() {
        let mut app = app();
        let b = row(&app, |t| t.return_slot() == Some(ReturnSlot::at(1)));
        app.nav.track_cursor = b;
        let _ = app.drain_mixer_commands();
        let outcome = app.nav.add_fx(FxType::Reverb);
        let phosphor_app::state::FxAdd::Added { effect, slot, .. } = outcome else { panic!("no reverb") };
        let mix = phosphor_dsp::fx::reverb::PARAM_MIX;
        assert_eq!(effect.get_parameter(mix), 100.0, "the effect the mixer gets is not all wet");
        assert_eq!(app.nav.tracks[b].fx_chain[slot].params[mix], 100.0, "the panel says it is not all wet");
        // On a track it stays an insert's mix.
        app.create_instrument_track(InstrumentType::Synth);
        let phosphor_app::state::FxAdd::Added { effect, .. } = app.nav.add_fx(FxType::Reverb) else { panic!() };
        assert!(effect.get_parameter(mix) < 100.0);
    }

    /// Both returns emptied, saved and opened again stay empty: they used to
    /// come back with the reverb and the delay in them.
    #[test]
    fn emptied_returns_stay_empty_through_a_save() {
        let path = scratch("empty");
        let mut app = app();
        for index in 0..app.nav.tracks.len() {
            if app.nav.tracks[index].return_slot().is_some() {
                app.nav.tracks[index].fx_chain.clear();
            }
        }
        assert!(app.do_save(&path.display().to_string()));
        let mut reopened = self::app();
        reopened.do_load(&path.display().to_string());
        let returns: Vec<_> = reopened.nav.tracks.iter().filter(|t| t.return_slot().is_some()).collect();
        assert_eq!(returns.len(), 2);
        assert!(returns.iter().all(|t| t.fx_chain.is_empty()), "an emptied return came back full");
    }

    /// The rows wear the right letters: returns their own, the master M;
    /// a return has no solo and refuses one in words.
    #[test]
    fn returns_wear_their_letters_and_refuse_solo() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let a = row(&app, |t| t.return_slot() == Some(ReturnSlot::at(0)));
        assert_eq!(app.nav.row_letter(0), 'A');
        assert_eq!(app.nav.row_letter(a), 'A', "return A is not lettered A");
        assert_eq!(app.nav.row_letter(a + 1), 'B');
        assert_eq!(app.nav.row_letter(a + 2), 'M');
        on_cell(&mut app, a, TrackElement::Mute);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::Mute, "the cursor stepped onto a solo a return has not got");
        press(&mut app, KeyCode::Char('s'));
        assert!(!app.nav.tracks[a].soloed);
        assert!(app.live_status().unwrap_or_default().contains("always heard"), "{:?}", app.live_status());
    }
}
