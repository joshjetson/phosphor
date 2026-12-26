//! The add browser, driven the way a player drives it: Space A, the keys,
//! Enter — and drawn at the sizes a terminal comes in.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::state::add_browser::{Family, Pick};
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, screen, type_line};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn space(app: &mut App, ch: char) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char(ch));
    }

    /// Two synth tracks, the cursor on the first.
    fn two_tracks() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = 0;
        app.nav.track_selected = false;
        app
    }

    /// Enter on a patch adds the instrument after the selected track, on
    /// that patch, armed — and one u takes it away, Ctrl+R brings it back
    /// on the same patch in the same place.
    #[test]
    fn enter_adds_after_the_selected_track_on_the_chosen_patch() {
        let mut app = two_tracks();
        space(&mut app, 'a');
        assert!(app.nav.instrument_modal.open, "Space a did not open the browser");
        press(&mut app, KeyCode::Char('j')); // the Wavetable, beside the Phosphor synth
        press(&mut app, KeyCode::Char('j')); // Juno-60
        press(&mut app, KeyCode::Char('l')); // its patches
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('j'));
        }
        let steps = app.nav.undo_stack.done().len();
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.instrument_modal.open);
        let want = phosphor_app::factory::sound(InstrumentType::Juno60, 3).unwrap().params;
        let added = &app.nav.tracks[1];
        assert_eq!(added.instrument_type, Some(InstrumentType::Juno60), "it did not land after the selected track");
        assert_eq!(added.synth_params, want, "it is not on the chosen patch");
        assert!(added.armed);
        assert_eq!(app.nav.track_cursor, 1);
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "more than one undo step");

        app.perform_undo();
        assert!(app.nav.tracks.iter().all(|t| t.instrument_type != Some(InstrumentType::Juno60)));
        app.perform_redo();
        assert_eq!(app.nav.tracks[1].instrument_type, Some(InstrumentType::Juno60));
        assert_eq!(app.nav.tracks[1].synth_params, want, "redo lost the patch");

        // It is the first recent now, and `1` adds it again.
        assert_eq!(app.nav.instrument_modal.recent(1), Some(Pick::Sound { instrument: InstrumentType::Juno60, patch: Some(3) }));
        space(&mut app, 'a');
        press(&mut app, KeyCode::Char('1'));
        assert_eq!(app.nav.tracks.iter().filter(|t| t.instrument_type == Some(InstrumentType::Juno60)).count(), 2);
    }

    /// An instrument row adds on its first patch — the one the card names.
    #[test]
    fn an_instrument_row_adds_on_its_first_patch() {
        let mut app = two_tracks();
        space(&mut app, 'a');
        for _ in 0..10 {
            press(&mut app, KeyCode::Char('j')); // DX7, past Phosphor's two and the analog polys
        }
        press(&mut app, KeyCode::Enter);
        let track = &app.nav.tracks[1];
        assert_eq!(track.instrument_type, Some(InstrumentType::DX7));
        assert_eq!(phosphor_app::factory::index_of(InstrumentType::DX7, &track.synth_params), Some(0));
    }

    /// `/` searches the patch names; Esc clears it, a second Esc closes, and
    /// nothing was added.
    #[test]
    fn the_search_finds_a_patch_and_esc_backs_out() {
        let mut app = two_tracks();
        let tracks = app.nav.tracks.len();
        space(&mut app, 'a');
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "basement");
        assert_eq!(app.nav.instrument_modal.family, Family::Drums);
        assert!(screen(&app, 160, 45).contains("-- ADD \u{b7} FILTER --"));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.instrument_modal.open && app.nav.instrument_modal.filter.is_none());
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.instrument_modal.open);
        assert_eq!(app.nav.tracks.len(), tracks);
    }

    /// `f` stars a row without touching the undo history.
    #[test]
    fn a_favourite_is_not_an_undo_step() {
        let mut app = two_tracks();
        let steps = app.nav.undo_stack.done().len();
        space(&mut app, 'a');
        press(&mut app, KeyCode::Char('f'));
        assert!(app.nav.instrument_modal.prefs.is_favourite(Pick::instrument(InstrumentType::Synth)));
        assert_eq!(app.nav.undo_stack.done().len(), steps);
        assert!(app.status_message.as_ref().is_some_and(|(m, _)| m.contains("favourite")));
    }

    /// A recent plugin that is gone adds nothing, and says so.
    #[test]
    fn a_dead_recent_plugin_adds_nothing() {
        let mut app = two_tracks();
        let ghost = phosphor_app::plugins::recent::from_key("clap:tui.gone.synth").unwrap();
        app.nav.instrument_modal.prefs.recent = vec![Pick::instrument(InstrumentType::Plugin(ghost))];
        let tracks = app.nav.tracks.len();
        space(&mut app, 'a');
        press(&mut app, KeyCode::Char('1'));
        assert_eq!(app.nav.tracks.len(), tracks);
        let (said, _) = app.status_message.clone().unwrap();
        assert!(said.contains("isn't installed"), "{said}");
        assert!(said.chars().count() <= 60, "{said}");
    }

    /// Drawn at every size a terminal comes in — the smallest, odd ones,
    /// the mockup's — browsing, searching and in the patch column, in every
    /// theme, without a panic and with the mode named.
    #[test]
    fn it_draws_at_every_size() {
        let mut app = two_tracks();
        space(&mut app, 'a');
        let sizes = [(60, 16), (61, 17), (99, 25), (100, 26), (120, 30), (160, 45), (200, 60), (73, 41), (250, 18)];
        for theme_index in 0..crate::theme::THEME_COUNT {
            crate::theme::set_theme(theme_index);
            for &(w, h) in &sizes {
                let text = screen(&app, w, h);
                assert!(text.contains("ADD"), "{w}x{h}:\n{text}");
            }
        }
        crate::theme::set_theme(0);
        press(&mut app, KeyCode::Char('l'));
        for &(w, h) in &sizes {
            screen(&app, w, h);
        }
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "bass");
        for &(w, h) in &sizes {
            screen(&app, w, h);
        }
        // Every family, browsing.
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('h'));
        for _ in 0..Family::ALL.len() {
            press(&mut app, KeyCode::Char('j'));
            for &(w, h) in &sizes {
                screen(&app, w, h);
            }
        }
        let big = screen(&app, 160, 45);
        assert!(big.contains("Group"), "the Tracks family is not listed:\n{big}");
    }

    /// The 160-column sheet says where the track lands and what Enter does.
    #[test]
    fn the_sheet_says_where_and_what() {
        let mut app = two_tracks();
        space(&mut app, 'a');
        let text = screen(&app, 160, 45);
        assert!(text.contains("lands after 1 synth"), "{text}");
        assert!(text.contains("enter adds Phosphor Synth on"), "{text}");
        let small = screen(&app, 60, 16);
        assert!(small.contains("enter adds on"), "{small}");
    }
}
