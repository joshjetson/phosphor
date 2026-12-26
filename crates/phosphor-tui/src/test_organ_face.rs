//! The organ's face, driven the way a player drives it: keys in through
//! `handle_event`, the panel and the screen read back.

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use phosphor_core::EngineConfig;
    use phosphor_dsp::organ::{self, Set};

    use crate::app::App;
    use crate::state::{ClipTab, ClipViewFocus, InstrumentType, Pane};

    fn press(app: &mut App, code: KeyCode) {
        app.handle_event(Event::Key(KeyEvent { code, modifiers: KeyModifiers::NONE, kind: KeyEventKind::Press, state: KeyEventState::NONE }));
    }

    fn keys(app: &mut App, text: &str) {
        for ch in text.chars() {
            press(app, KeyCode::Char(ch));
        }
    }

    /// An organ track, its face in front with the keys, on UPPER B.
    fn organ() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false);
        app.create_instrument_track(InstrumentType::B3);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = 0;
        press(&mut app, KeyCode::Char(']'));
        let _ = app.drain_mixer_commands();
        app
    }

    fn set(app: &App, set: Set) -> String {
        set.registration(app.nav.panel().unwrap().params)
    }

    /// Nine digits dial a set and stop at its last bar; one u takes the whole
    /// dial back; a 9 changes nothing.
    #[test]
    fn digits_dial_a_set_as_one_undo_step() {
        let mut app = organ();
        assert!(app.nav.on_drawbars());
        keys(&mut app, "8868000049");
        assert_eq!(set(&app, Set::UpperB), "88 6800 004");
        assert_eq!(app.nav.clip_view.synth_param_cursor, organ::P_UPPER_B + 8, "the dial spilled past the 1'");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(set(&app, Set::UpperB), "88 8000 000");
    }

    /// h/l pick a bar, j pulls it out and k pushes it in, J/K all the way.
    #[test]
    fn j_pulls_a_bar_out_and_k_pushes_it_in() {
        let mut app = organ();
        keys(&mut app, "lll");
        keys(&mut app, "jj");
        assert_eq!(set(&app, Set::UpperB), "88 8200 000");
        keys(&mut app, "k");
        assert_eq!(set(&app, Set::UpperB), "88 8100 000");
        keys(&mut app, "J");
        assert_eq!(set(&app, Set::UpperB), "88 8800 000");
        keys(&mut app, "HK");
        assert_eq!(set(&app, Set::UpperB), "08 8800 000");
    }

    /// y and p copy a set onto another in one step; the pedals' pair is not
    /// pasted onto a manual's nine.
    #[test]
    fn a_set_copies_onto_another_but_not_onto_the_pedals() {
        let mut app = organ();
        keys(&mut app, "y]p");
        assert_eq!(set(&app, Set::UpperA), "88 8000 000");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(set(&app, Set::UpperA), "88 8888 888", "the paste was not one step");
        keys(&mut app, "]]]p");
        assert_eq!(set(&app, Set::Pedal), "5 0");
    }

    /// t switches the Leslie between slow and fast, T stops it.
    #[test]
    fn t_switches_the_leslie() {
        let mut app = organ();
        let speed = |app: &App| organ::discrete_label(organ::P_LESLIE, app.nav.panel().unwrap().params[organ::P_LESLIE]).unwrap();
        assert_eq!(speed(&app), "slow");
        keys(&mut app, "t");
        assert_eq!(speed(&app), "fast");
        keys(&mut app, "t");
        assert_eq!(speed(&app), "slow");
        keys(&mut app, "T");
        assert_eq!(speed(&app), "stop");
    }

    /// Enter types a whole set, spaces or none.
    #[test]
    fn enter_types_a_registration() {
        let mut app = organ();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.input_modal.open);
        app.nav.input_modal.buffer = "80 0808 000".into();
        press(&mut app, KeyCode::Enter);
        assert_eq!(set(&app, Set::UpperB), "80 0808 000");
    }

    /// The face draws at the smallest size and at a large one without a
    /// panic, the bars and the mode tag on screen.
    #[test]
    fn the_face_draws_at_every_size() {
        let app = organ();
        for (w, h) in [(60, 16), (80, 24), (140, 40), (220, 62)] {
            let backend = ratatui::backend::TestBackend::new(w, h);
            let mut terminal = ratatui::Terminal::new(backend).unwrap();
            let snapshot = app.engine.transport.snapshot();
            terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, app.live_status())).unwrap();
            let buffer = terminal.backend().buffer().clone();
            let text: String = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| buffer[(x, y)].symbol().to_string()).collect();
            assert!(text.contains("DRAWBARS"), "{w}x{h} lost the mode tag");
            assert!(text.contains('\u{2588}'), "{w}x{h} drew no bars");
        }
    }
}
