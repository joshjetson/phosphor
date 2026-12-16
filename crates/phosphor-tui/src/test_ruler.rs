//! The ruler, driven through the real App with the real keys: tempo
//! changes and signatures added, carried, ramped, copied, deleted, undone —
//! and what reaches the engine, the screen and the session file.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::tempo_map::Signature;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::test_support::{press, press_ctrl, screen, type_line};

    const BAR: i64 = phosphor_app::timeline::TICKS_PER_BAR;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn space(app: &mut App, ch: char) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char(ch));
    }

    /// `a`, the value, Enter.
    fn add(app: &mut App, value: &str) {
        press(app, KeyCode::Char('a'));
        type_line(app, value);
        press(app, KeyCode::Enter);
    }

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    fn tempo_ticks(app: &App) -> Vec<(i64, u32, bool)> {
        app.nav.tempo.tempos().iter().map(|p| (p.tick, p.centibpm, p.ramp)).collect()
    }

    fn sig_ticks(app: &App) -> Vec<(i64, String)> {
        app.nav.tempo.meters().iter().map(|p| (p.tick, p.sig.to_string())).collect()
    }

    /// Space+T opens the strip on the playhead's bar with its mode tag;
    /// Esc closes it.
    #[test]
    fn space_t_opens_the_ruler_and_esc_closes_it() {
        let mut app = app();
        space(&mut app, 't');
        assert!(app.nav.ruler.open);
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("-- RULER --"), "no mode tag:\n{shown}");
        assert!(shown.contains("\u{2669}120"), "the tempo row does not show the song's tempo:\n{shown}");
        assert!(shown.contains("4/4"), "the signature row is missing:\n{shown}");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.ruler.open);
        assert!(!screen(&app, 120, 30).contains("-- RULER --"));
    }

    /// The small terminal: both rows on one line, and nothing falls over.
    #[test]
    fn the_strip_folds_to_one_line_in_a_small_terminal() {
        let mut app = app();
        space(&mut app, 't');
        press(&mut app, KeyCode::Char('j'));
        add(&mut app, "7/8");
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("7/8") && shown.contains("\u{2669}120"), "{shown}");
    }

    /// The whole journey: add a tempo and a signature, carry the signature
    /// a bar, undo and redo the carry, ramp, delete and bring back.
    #[test]
    fn a_ruler_journey_adds_carries_ramps_deletes_and_undoes() {
        let mut app = app();
        let _ = app.drain_mixer_commands();
        space(&mut app, 't');
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.ruler.cursor, 4 * BAR);

        // A tempo at bar 5, typed — and a bad one refused in words.
        add(&mut app, "128");
        assert_eq!(tempo_ticks(&app), vec![(0, 12_000, false), (4 * BAR, 12_800, false)]);
        assert_eq!(status(&app), "tempo at bar 5: 128");
        add(&mut app, "fast");
        assert!(status(&app).starts_with("tempo must be 20 to 999 bpm"), "{}", status(&app));
        assert_eq!(app.nav.tempo.tempos().len(), 2, "a refused value changed the map");
        let sent = app.drain_mixer_commands();
        assert!(
            sent.iter().any(|c| matches!(c, MixerCommand::SetTempoMap(m) if m.tempos().len() == 2)),
            "the engine was not given the map"
        );

        // 7/8 from bar 5, on the row below. The bars after it renumber.
        press(&mut app, KeyCode::Char('j'));
        add(&mut app, "7/8");
        assert_eq!(sig_ticks(&app), vec![(0, "4/4".into()), (4 * BAR, "7/8".into())]);
        assert_eq!(app.nav.tempo.bar_start(5), 4 * BAR + 3360);

        // Carry it a bar: Enter, l, Enter. It walks the 4/4 bar behind it.
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.ruler.held);
        assert!(screen(&app, 120, 30).contains("-- HOLD --"));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.ruler.held);
        assert_eq!(sig_ticks(&app)[1], (5 * BAR, "7/8".into()));

        // One u takes the carry back; Ctrl+R puts it there again.
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(sig_ticks(&app)[1].0, 4 * BAR, "undo did not bring the signature back");
        press_ctrl(&mut app, 'r');
        assert_eq!(sig_ticks(&app)[1].0, 5 * BAR, "redo did not carry it again");

        // Up to the tempo row, back to bar 2: r ramps the song's tempo into
        // the 128 at bar 5, and r again makes it a jump.
        press(&mut app, KeyCode::Char('k'));
        app.nav.ruler.cursor = BAR;
        press(&mut app, KeyCode::Char('r'));
        assert!(app.nav.tempo.tempos()[0].ramp, "r did not ramp");
        assert_eq!(status(&app), "tempo at bar 1: 120 (ramps to 128)");
        press(&mut app, KeyCode::Char('r'));
        assert!(!app.nav.tempo.tempos()[0].ramp);

        // The last change has nothing to ramp to.
        app.nav.ruler.cursor = 6 * BAR;
        press(&mut app, KeyCode::Char('r'));
        assert!(status(&app).starts_with("a ramp needs a tempo change after it"), "{}", status(&app));

        // d asks; y deletes; u brings it back.
        app.nav.ruler.cursor = 4 * BAR;
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.open, "d did not ask");
        assert!(app.nav.confirm_modal.message.contains("bar 5"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.tempo.is_constant(), "the tempo change is still there");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tempo.tempos().len(), 2, "undo did not bring the change back");

        // Bar 1 stays.
        app.nav.ruler.cursor = 0;
        press(&mut app, KeyCode::Char('d'));
        assert!(!app.nav.confirm_modal.open);
        assert_eq!(status(&app), "bar 1 always has a tempo \u{00b7} a changes it");
    }

    /// y on a change, p at another bar; p over one asks first.
    #[test]
    fn y_and_p_copy_a_change() {
        let mut app = app();
        space(&mut app, 't');
        app.nav.ruler.cursor = 2 * BAR;
        add(&mut app, "90");
        press(&mut app, KeyCode::Char('y'));
        app.nav.ruler.cursor = 6 * BAR;
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(tempo_ticks(&app), vec![(0, 12_000, false), (2 * BAR, 9_000, false), (6 * BAR, 9_000, false)]);
        app.nav.ruler.cursor = 0;
        press(&mut app, KeyCode::Char('p'));
        assert!(app.nav.confirm_modal.open, "pasting over bar 1 did not ask");
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.tempo.base_centibpm(), 12_000, "n still pasted");
    }

    /// `+` with changes in the song moves the one under the playhead, and
    /// says which; the top bar reads the tempo and signature there.
    #[test]
    fn plus_moves_the_tempo_under_the_playhead() {
        let mut app = app();
        space(&mut app, 't');
        app.nav.ruler.cursor = 16 * BAR;
        add(&mut app, "128");
        press(&mut app, KeyCode::Char('j'));
        add(&mut app, "7/8");
        press(&mut app, KeyCode::Esc);
        app.engine.transport.set_position(16 * BAR + 10);
        press(&mut app, KeyCode::Char('+'));
        assert_eq!(status(&app), "tempo at bar 17: 129");
        assert_eq!(app.nav.tempo.base_centibpm(), 12_000, "the song's own tempo moved");
        let top = screen(&app, 140, 30);
        let first_line = top.lines().next().unwrap_or_default();
        assert!(first_line.contains("129") && first_line.contains("7/8"), "{first_line}");

        // Held + is one undo step.
        press(&mut app, KeyCode::Char('+'));
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tempo.tempos()[1].centibpm, 12_800, "the ride was not one step");
    }

    /// A song of one tempo in 4/4 writes nothing new; a song with changes
    /// keeps them, ramp and signatures and all, across a save and a load.
    #[test]
    fn the_map_is_kept_with_the_song() {
        let dir = std::env::temp_dir().join(format!("phosphor-ruler-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut plain = app();
        let plain_path = dir.join("plain.phos");
        assert!(plain.do_save(&plain_path.display().to_string()));
        let json = std::fs::read_to_string(&plain_path).unwrap();
        assert!(!json.contains("tempo_map"), "a plain song wrote a map");

        let mut song = app();
        space(&mut song, 't');
        song.nav.ruler.cursor = 4 * BAR;
        add(&mut song, "92.5");
        song.nav.ruler.cursor = 0;
        press(&mut song, KeyCode::Char('r'));
        press(&mut song, KeyCode::Char('j'));
        song.nav.ruler.cursor = 2 * BAR;
        add(&mut song, "3/4");
        let path = dir.join("changes.phos");
        assert!(song.do_save(&path.display().to_string()));

        let mut back = app();
        back.do_load(&path.display().to_string());
        assert_eq!(*back.nav.tempo, *song.nav.tempo, "the map did not survive the round trip");
        assert_eq!(back.nav.tempo.signature_at(2 * BAR), Signature::new(3, 4).unwrap());
        assert!(back.nav.tempo.tempos()[0].ramp);

        // And loading the plain song after it takes the changes away.
        back.do_load(&plain_path.display().to_string());
        assert!(back.nav.tempo.is_plain(), "the old song's changes stayed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
