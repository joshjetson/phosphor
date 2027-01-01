//! The library (Space then capital L), driven as a player drives it: typed
//! into, walked with the arrows, Enter onto the track or onto a new one,
//! starred, an effect's sound put on, the mouse, and the smallest screen.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::paths::ScratchDir;
    use phosphor_app::sound_ref::{Resolved, SoundRef};
    use phosphor_app::sound_search::Kind;

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{double_click, frame, frame_at};
    use crate::test_support::{press, press_ctrl, press_shift, screen, type_line};
    use crate::ui::hit::{List, Target as Hit};

    /// A song with one track on `instrument`, its row under the cursor.
    fn song(instrument: InstrumentType) -> App {
        let mut app = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(instrument);
        let _ = app.drain_mixer_commands();
        app
    }

    /// Space then capital L, then `line` typed.
    fn library(app: &mut App, line: &str) {
        press(app, KeyCode::Char(' '));
        press_shift(app, 'L');
        assert!(app.nav.library.open, "Space L did not open the library");
        type_line(app, line);
    }

    /// The cursor onto the first row that `wanted` answers.
    fn cursor_onto(app: &mut App, wanted: impl Fn(&phosphor_app::sound_search::Entry) -> bool) {
        let at = (0..app.nav.library.len()).find(|&r| app.nav.library.row(r).is_some_and(|(_, e)| wanted(e)));
        let at = at.expect("nothing in the list answers");
        while app.nav.library.cursor < at {
            press(app, KeyCode::Down);
        }
    }

    /// The instrument tracks: the returns and the master are tracks too.
    fn instruments(app: &App) -> usize {
        app.nav.tracks.iter().filter(|t| t.instrument_type.is_some()).count()
    }

    fn flash(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    /// Every letter types — Space, j, k, h and l too — and only the arrows
    /// move; the mode tag names it.
    #[test]
    fn every_letter_types() {
        let mut app = song(InstrumentType::Juno106);
        library(&mut app, "jkhl pad");
        assert_eq!(app.nav.library.query, "jkhl pad");
        assert_eq!(app.nav.library.cursor, 0);
        press(&mut app, KeyCode::Esc);
        type_line(&mut app, "pad");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.nav.library.cursor, 2);
        press_ctrl(&mut app, 'p');
        assert_eq!(app.nav.library.cursor, 1);
        press_ctrl(&mut app, 'n');
        assert_eq!(app.nav.library.cursor, 2);
        assert!(screen(&app, 140, 40).contains("-- LIBRARY --"));
        // No key reached the song underneath while it typed.
        assert_eq!(instruments(&app), 1);
        assert!(!app.nav.space_menu.open);
    }

    /// Enter on a patch of the instrument the track plays loads it there,
    /// one undo step, the library staying up; on another instrument's it
    /// adds a track and goes. The favourites' own rule, by its own code.
    #[test]
    fn enter_loads_here_or_adds_a_track() {
        let mut app = song(InstrumentType::Juno106);
        let before = app.nav.tracks[0].synth_params.clone();
        let steps = app.nav.undo_stack.done().len();
        library(&mut app, "brass");
        // Not the first patch, which the track is on already.
        cursor_onto(&mut app, |e| {
            matches!(e.target, Resolved::Factory(InstrumentType::Juno106, index) if index > 0)
        });
        let picked = app.nav.library.selected().unwrap().clone();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.library.open, "a load in place closed the library");
        assert_eq!(instruments(&app), 1);
        let Resolved::Factory(_, index) = picked.target else { panic!() };
        assert_eq!(phosphor_app::factory::index_of(InstrumentType::Juno106, &app.nav.tracks[0].synth_params), Some(index));
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "not one undo step");
        assert!(flash(&app).starts_with("loaded "), "{}", flash(&app));

        // Another synth's: a track of its own, and the library goes.
        cursor_onto(&mut app, |e| e.instrument() == Some(InstrumentType::DX7));
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.library.open);
        assert_eq!(instruments(&app), 2);
        assert_eq!(app.nav.tracks[app.nav.track_cursor].instrument_type, Some(InstrumentType::DX7));

        app.perform_undo();
        assert_eq!(instruments(&app), 1, "one u did not take the track away");
        app.perform_undo();
        assert_eq!(app.nav.tracks[0].synth_params, before, "one u did not take the patch back");
    }

    /// Ctrl+T always adds a track, even for the track's own instrument.
    #[test]
    fn ctrl_t_always_adds() {
        let mut app = song(InstrumentType::Juno106);
        library(&mut app, "brass");
        cursor_onto(&mut app, |e| e.instrument() == Some(InstrumentType::Juno106) && e.kind == Kind::Patch);
        press_ctrl(&mut app, 't');
        assert_eq!(instruments(&app), 2);
        assert_eq!(app.nav.tracks[1].instrument_type, Some(InstrumentType::Juno106));
        assert!(!app.nav.library.open);
    }

    /// `*` stars and unstars the sound under the cursor, never types, and
    /// the favourites view lists it.
    #[test]
    fn the_star() {
        let mut app = song(InstrumentType::Cs80);
        library(&mut app, "strings");
        let picked = app.nav.library.selected().unwrap().clone();
        press(&mut app, KeyCode::Char('*'));
        assert_eq!(app.nav.library.query, "strings", "* typed");
        let sound = phosphor_app::state::library_view::LibraryView::sound_ref(&picked).unwrap();
        assert!(app.nav.favourites().contains(&sound));
        assert!(screen(&app, 140, 40).contains('\u{2605}'));
        press(&mut app, KeyCode::Char('*'));
        assert!(!app.nav.favourites().contains(&sound));
        press(&mut app, KeyCode::Char('*'));
        // With nothing typed, the stars are listed.
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.library.selected().map(|e| e.target.clone()), Some(picked.target));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.library.open);
        press(&mut app, KeyCode::Char(' '));
        press_shift(&mut app, 'F');
        assert_eq!(app.nav.favourites_view.entry_count(), 1);
    }

    /// An effect's sound: the effect added with it, one undo step; then
    /// another of its sounds onto that same effect.
    #[test]
    fn an_effects_sound() {
        let mut app = song(InstrumentType::Synth);
        library(&mut app, "flange");
        cursor_onto(&mut app, |e| e.kind == Kind::Effect && e.name == "flange");
        let steps = app.nav.undo_stack.done().len();
        press(&mut app, KeyCode::Enter);
        let chain = &app.nav.tracks[0].fx_chain;
        assert_eq!(chain.len(), 1, "{}", flash(&app));
        assert_eq!(chain[0].fx_type, FxType::TimeProcessor);
        let flange = phosphor_dsp::fx::time_processor::SOUNDS.iter().position(|s| s.name == "flange").unwrap();
        assert_eq!(chain[0].params[0], flange as f32);
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "adding with a sound took more than one step");
        assert!(!app.nav.library.open, "an effect added left the library up");

        // Not on that effect — no panel open, the rack's cursor elsewhere —
        // a second one is added rather than the first changed unseen, and
        // the bar names the slot it landed on.
        app.nav.clip_view.fx.close();
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        library(&mut app, "vibrato");
        cursor_onto(&mut app, |e| matches!(e.target, Resolved::EffectFactory(FxType::TimeProcessor, _)));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[0].fx_chain.len(), 2, "the time processor nobody was on was changed");
        let vibrato = phosphor_dsp::fx::time_processor::SOUNDS.iter().position(|s| s.name == "vibrato").unwrap();
        assert_eq!(app.nav.tracks[0].fx_chain[0].params[0], flange as f32);
        assert_eq!(app.nav.tracks[0].fx_chain[1].params[0], vibrato as f32);
        assert!(flash(&app).contains("slot 2"), "{}", flash(&app));
        // On its panel, a sound loads onto it, and the library stays up.
        app.open_fx_panel(1);
        library(&mut app, "flange");
        cursor_onto(&mut app, |e| e.kind == Kind::Effect && e.name == "flange");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[0].fx_chain.len(), 2, "a sound onto the open effect added one");
        assert_eq!(app.nav.tracks[0].fx_chain[1].params[0], flange as f32);
        assert!(flash(&app).contains("slot 2"), "{}", flash(&app));
        assert!(app.nav.library.open, "a sound onto the effect there closed the library");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        app.perform_undo();
        assert_eq!(app.nav.tracks[0].fx_chain[1].params[0], vibrato as f32);
        app.perform_undo();
        app.perform_undo();
        assert!(app.nav.tracks[0].fx_chain.is_empty());
    }

    /// The player's presets are in it, read when it opens, and load as a
    /// preset loads.
    #[test]
    fn presets_are_found() {
        let dir = ScratchDir::new("phosphor-library-presets");
        let mut app = song(InstrumentType::Prophet6);
        app.preset_dir = Some(dir.join("presets"));
        let params = app.nav.tracks[0].synth_params.clone();
        let mut bank = phosphor_app::preset::PresetFile::new(InstrumentType::Prophet6);
        bank.store("wide glass", InstrumentType::Prophet6, &params).unwrap();
        phosphor_app::preset::save_bank(&dir.join("presets"), InstrumentType::Prophet6, &bank).unwrap();
        library(&mut app, "wide gl");
        let first = app.nav.library.selected().unwrap().clone();
        assert_eq!(first.name, "wide glass");
        assert_eq!(first.kind, Kind::Preset);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[0].preset.as_deref(), Some("wide glass"));
        assert_eq!(instruments(&app), 1);
    }

    /// A double click loads, a click on the star stars; the wheel and a
    /// single click only move.
    #[test]
    fn the_mouse() {
        let mut app = song(InstrumentType::Juno106);
        library(&mut app, "brass");
        frame(&mut app);
        crate::test_mouse::click(&mut app, Hit::Row(List::Library, 2));
        assert_eq!(app.nav.library.cursor, 2);
        assert_eq!(instruments(&app), 1, "a single click loaded");
        // The row's star, taken before the click: a favourite climbs its rank.
        let starred = app.nav.library.row(1).map(|(_, e)| e.clone()).unwrap();
        crate::test_mouse::click(&mut app, Hit::RowKey(List::Library, 1, '*'));
        let sound: SoundRef = phosphor_app::state::library_view::LibraryView::sound_ref(&starred).unwrap();
        assert!(app.nav.favourites().contains(&sound));
        let onto = app.nav.library.row(0).map(|(_, e)| e.instrument()).unwrap();
        double_click(&mut app, Hit::Row(List::Library, 0));
        if onto == Some(InstrumentType::Juno106) {
            assert!(flash(&app).starts_with("loaded "), "a double click did not load: {}", flash(&app));
        } else {
            assert_eq!(instruments(&app), 2, "a double click did not load");
        }
    }

    /// The smallest screen shows the line, rows and the way out; odd sizes
    /// never crash.
    #[test]
    fn small_and_odd_screens() {
        let mut app = song(InstrumentType::DX7);
        library(&mut app, "e piano");
        let small = screen(&app, 60, 16);
        assert!(small.contains("find: e piano"), "{small}");
        assert!(small.contains("enter"), "{small}");
        let rows = small.lines().filter(|l| l.contains("PIANO") || l.contains("Piano") || l.contains("piano")).count();
        assert!(rows >= 4, "{small}");
        for (w, h) in [(1, 1), (5, 3), (20, 6), (59, 15), (300, 90)] {
            frame_at(&mut app, w, h);
        }
        // Walked past the bottom of a small screen, the cursor stays on it.
        for _ in 0..30 {
            press(&mut app, KeyCode::Down);
        }
        let small = screen(&app, 60, 16);
        assert!(small.contains('\u{25B6}'), "the cursor scrolled off:\n{small}");
    }

    /// Track 0 frozen, as a freeze leaves it.
    fn freeze(app: &mut App) {
        let map = std::sync::Arc::clone(&app.nav.tempo);
        app.nav.tracks[0].frozen =
            Some(phosphor_app::freeze::Frozen::new(std::path::PathBuf::from("f.wav"), None, map, None));
    }

    /// A patch onto a frozen track asks first and changes nothing; the yes
    /// unfreezes it and the Enter is played again — from the library and
    /// from the favourites, which share the code.
    #[test]
    fn a_frozen_track_asks_before_a_patch() {
        let mut app = song(InstrumentType::Juno106);
        freeze(&mut app);
        let before = app.nav.tracks[0].synth_params.clone();
        library(&mut app, "brass");
        cursor_onto(&mut app, |e| {
            matches!(e.target, Resolved::Factory(InstrumentType::Juno106, index) if index > 0)
        });
        let Some(Resolved::Factory(_, index)) = app.nav.library.selected().map(|e| e.target.clone()) else {
            panic!()
        };
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "a patch onto a frozen track did not ask");
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::Unfreeze);
        assert_eq!(app.nav.tracks[0].synth_params, before, "the frozen track's panel changed before the answer");
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.tracks[0].frozen.is_none());
        assert_eq!(phosphor_app::factory::index_of(InstrumentType::Juno106, &app.nav.tracks[0].synth_params), Some(index));

        // The favourites: the same question.
        let mut app = song(InstrumentType::Juno106);
        freeze(&mut app);
        let sound = SoundRef::factory(InstrumentType::Juno106, 9).unwrap();
        app.nav.favourites_mut().toggle(sound);
        press(&mut app, KeyCode::Char(' '));
        press_shift(&mut app, 'F');
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "a favourite onto a frozen track did not ask");
        assert_eq!(app.nav.tracks[0].synth_params, before);
        press(&mut app, KeyCode::Char('n'));
        assert!(app.nav.tracks[0].frozen.is_some());
        assert_eq!(app.nav.tracks[0].synth_params, before, "a no changed the panel");
    }

    /// An effect's sound onto a frozen track asks too: no effect is added
    /// under the frozen audio until the yes.
    #[test]
    fn a_frozen_track_asks_before_an_effect() {
        let mut app = song(InstrumentType::Synth);
        freeze(&mut app);
        library(&mut app, "flange");
        cursor_onto(&mut app, |e| e.kind == Kind::Effect && e.name == "flange");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "an effect onto a frozen track did not ask");
        assert!(app.nav.tracks[0].fx_chain.is_empty(), "the effect went in before the answer");
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.tracks[0].frozen.is_none());
        assert_eq!(app.nav.tracks[0].fx_chain.len(), 1);
        assert_eq!(app.nav.tracks[0].fx_chain[0].fx_type, FxType::TimeProcessor);
    }

    /// Ctrl+K moves up a list that is being typed into, beside Ctrl+J —
    /// the library, the add browser's search — and still turns the
    /// computer keyboard on where nothing is typed.
    #[test]
    fn ctrl_k_moves_where_keys_are_typed() {
        let mut app = song(InstrumentType::Juno106);
        library(&mut app, "pad");
        press_ctrl(&mut app, 'j');
        press_ctrl(&mut app, 'j');
        assert_eq!(app.nav.library.cursor, 2);
        press_ctrl(&mut app, 'k');
        assert_eq!(app.nav.library.cursor, 1, "Ctrl+K did not reach the library");
        assert!(!app.nav.computer_keys.on, "Ctrl+K turned the computer keyboard on under the library");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);

        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "bass");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        let at = app.nav.instrument_modal.cursor;
        press_ctrl(&mut app, 'k');
        assert_eq!(app.nav.instrument_modal.cursor, at - 1, "Ctrl+K did not reach the add browser's search");
        assert!(!app.nav.computer_keys.on);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.instrument_modal.open);

        press_ctrl(&mut app, 'k');
        assert!(app.nav.computer_keys.on, "Ctrl+K no longer turns the computer keyboard on");
    }

    /// Ctrl+F from the favourites' find brings the line to the library.
    #[test]
    fn ctrl_f_carries_the_line() {
        let mut app = song(InstrumentType::Juno106);
        press(&mut app, KeyCode::Char(' '));
        press_shift(&mut app, 'F');
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "bass");
        press_ctrl(&mut app, 'f');
        assert!(!app.nav.favourites_view.open);
        assert!(app.nav.library.open);
        assert_eq!(app.nav.library.query, "bass");
        assert!(!app.nav.library.is_empty());
    }
}
