//! The Dream Synth, driven as a player drives it: a bank and a patch made
//! on its panel, layers added from the add browser, a split set by keys
//! and by learning, undo, and the library shared by two runs on one
//! computer — the thing it exists for.

#[cfg(test)]
pub(crate) mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::dream::library::Library;
    use phosphor_app::dream::snapshot::Link;
    use phosphor_app::paths::ScratchDir;
    use phosphor_app::state::add_browser::{Family, Pick};
    use phosphor_app::state::dream_panel::Row;
    use phosphor_core::dream::Field;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;
    use phosphor_midi::message::MidiMessageType;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, press_shift, screen, type_line};

    /// One computer: a Dream library of the test's own.
    pub(crate) struct Computer {
        pub(crate) dir: ScratchDir,
    }

    impl Computer {
        pub(crate) fn new(tag: &str) -> Self {
            Self { dir: ScratchDir::new(&format!("phosphor-dream-ui-{tag}")) }
        }

        pub(crate) fn run(&self) -> App {
            let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
            app.nav.dream.library = Library::load(Some(self.dir.join("dream.json")));
            app
        }
    }

    /// A Dream track, added as the browser adds one, its panel holding the
    /// keys.
    pub(crate) fn dream_track(app: &mut App) -> usize {
        app.add_pick(Pick::instrument(InstrumentType::Dream));
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        let _ = app.drain_mixer_commands();
        app.nav.track_cursor
    }

    pub(crate) fn flash(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    pub(crate) fn patch(app: &App, idx: usize) -> phosphor_app::dream::Patch {
        app.nav.tracks[idx].dream_track().unwrap().patch.clone().expect("a patch")
    }

    /// `a` on the bank row and on the patch row: a bank and a patch, the
    /// names offered kept with Enter.
    pub(crate) fn bank_and_patch(app: &mut App) {
        app.nav.dream.row = Row::Bank;
        press(app, KeyCode::Char('a'));
        press(app, KeyCode::Enter);
        press(app, KeyCode::Char('j'));
        press(app, KeyCode::Char('a'));
        press(app, KeyCode::Enter);
    }

    /// The browser asking for a layer, on `instrument`'s first sound.
    pub(crate) fn add_layer(app: &mut App, instrument: InstrumentType) {
        press(app, KeyCode::Char('a'));
        assert!(app.nav.instrument_modal.open, "a on a layer row opened no picker");
        app.nav.instrument_modal.set_family(Family::Synths);
        let at = phosphor_app::state::add_browser::catalog::synths().position(|i| i == instrument).unwrap();
        app.nav.instrument_modal.cursor = at;
        press(app, KeyCode::Enter);
        assert!(!app.nav.instrument_modal.open);
    }

    pub(crate) fn play(app: &mut App, note: u8, velocity: u8) {
        app.handle_tap_event(MidiMessageType::NoteOn { channel: 0, note, velocity }, None);
    }

    /// The owner's split, made on the panel: a bank, a patch, a Juno-106
    /// and a CS-80 from the browser, the bass's top edge walked down with
    /// the right-left trick, the brass's zone learned from two keys and
    /// shifted up an octave. The library holds what the song holds.
    #[test]
    fn a_split_is_made_on_the_panel() {
        let computer = Computer::new("split");
        let mut app = computer.run();
        let idx = dream_track(&mut app);
        bank_and_patch(&mut app);
        assert_eq!(app.nav.dream.library.banks().len(), 1);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.dream.row, Row::Layer(0));
        add_layer(&mut app, InstrumentType::Juno106);
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::InstallSamplerChild { child: Some(_), .. })), "the patch was not built");
        // keys: the high edge from C9-ish down to B2 with H.
        app.nav.dream.column = phosphor_app::dream::column::Column::Keys;
        press(&mut app, KeyCode::Enter);
        for _ in 0..(127 - 47) {
            press_shift(&mut app, 'H');
        }
        press(&mut app, KeyCode::Esc);
        assert_eq!(patch(&app, idx).layers[0].zone.high, 47);
        // A second layer, its zone learned.
        press(&mut app, KeyCode::Char('j'));
        add_layer(&mut app, InstrumentType::Cs80);
        assert_eq!(patch(&app, idx).layers.len(), 2);
        app.nav.dream.column = phosphor_app::dream::column::Column::Keys;
        press(&mut app, KeyCode::Char('r'));
        play(&mut app, 96, 100);
        play(&mut app, 48, 100);
        assert!(flash(&app).contains("keys C3"), "{}", flash(&app));
        app.nav.dream.column = phosphor_app::dream::column::Column::Plays;
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, 'L');
        press(&mut app, KeyCode::Esc);
        let made = patch(&app, idx);
        assert_eq!((made.layers[1].zone.low, made.layers[1].zone.high, made.layers[1].zone.shift), (48, 96, 12));
        // The engine was told the zones.
        let params = &app.nav.tracks[idx].synth_params;
        assert_eq!(Field::Shift.decode(params[phosphor_core::dream::index(1, Field::Shift)]), 12);
        // The library has the same patch: the song is in step with it.
        assert_eq!(app.nav.tracks[idx].dream_track().unwrap().link(&app.nav.dream.library), Link::InStep);
        let back = Library::load(Some(computer.dir.join("dream.json")));
        assert_eq!(back.patch(&made.id), Some(&made));
    }

    /// Undo takes back a zone in the song and in the library together,
    /// and a deleted layer comes back whole.
    #[test]
    fn undo_puts_back_the_song_and_the_library() {
        let computer = Computer::new("undo");
        let mut app = computer.run();
        let idx = dream_track(&mut app);
        bank_and_patch(&mut app);
        press(&mut app, KeyCode::Char('j'));
        add_layer(&mut app, InstrumentType::Rhodes);
        app.nav.dream.column = phosphor_app::dream::column::Column::Vol;
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Esc);
        assert_eq!(patch(&app, idx).layers[0].mix.db, -2);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(patch(&app, idx).layers[0].mix.db, 0, "two presses on one cell are one step");
        let id = patch(&app, idx).id;
        assert_eq!(Library::load(Some(computer.dir.join("dream.json"))).patch(&id).unwrap().layers[0].mix.db, 0);
        // d asks; y deletes; u brings it back.
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.open);
        press(&mut app, KeyCode::Char('y'));
        assert!(patch(&app, idx).layers.is_empty());
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(patch(&app, idx).layers.len(), 1);
    }

    /// The point of it: one computer, two songs. A patch made in one is
    /// there in the next; changed there, the first song keeps playing its
    /// own copy and says so honestly, and U takes the library's.
    #[test]
    fn a_patch_made_in_one_song_is_there_in_the_next() {
        let computer = Computer::new("two");
        let mut first = computer.run();
        let a = dream_track(&mut first);
        bank_and_patch(&mut first);
        press(&mut first, KeyCode::Char('j'));
        add_layer(&mut first, InstrumentType::DX7);
        let made = patch(&first, a);

        let mut second = computer.run();
        let b = dream_track(&mut second);
        assert_eq!(patch(&second, b), made, "the new song did not start on the library's patch");
        press(&mut second, KeyCode::Char('j'));
        press(&mut second, KeyCode::Char('j'));
        add_layer(&mut second, InstrumentType::Prophet6);
        assert_eq!(patch(&second, b).layers.len(), 2);

        first.nav.dream.library.reload();
        assert_eq!(first.nav.tracks[a].dream_track().unwrap().link(&first.nav.dream.library), Link::Newer);
        assert_eq!(patch(&first, a).layers.len(), 1, "an old song changed sound");
        let text = screen(&first, 140, 40);
        assert!(text.contains("library has a newer version"), "{text}");
        press_shift(&mut first, 'U');
        assert_eq!(patch(&first, a).layers.len(), 2);
        press(&mut first, KeyCode::Char('u'));
        assert_eq!(patch(&first, a).layers.len(), 1);
    }

    /// Two Phosphors on one computer: the first makes a bank and a patch,
    /// the second a bank of its own; the first undoes both of its steps,
    /// and then redoes them. The second's bank is never touched.
    #[test]
    fn an_undo_never_takes_what_another_phosphor_made() {
        let computer = Computer::new("two-undo");
        let mut first = computer.run();
        dream_track(&mut first);
        bank_and_patch(&mut first);
        let mut second = computer.run();
        dream_track(&mut second);
        second.nav.dream.row = Row::Bank;
        press(&mut second, KeyCode::Char('a'));
        type_line(&mut second, "theirs");
        press(&mut second, KeyCode::Enter);
        let names = |dir: &ScratchDir| -> Vec<String> {
            Library::load(Some(dir.join("dream.json"))).banks().iter().map(|b| b.name.clone()).collect()
        };
        assert_eq!(names(&computer.dir), ["bank 1", "theirs"]);
        // Undo the patch, the bank's name, the bank: the first's own steps.
        for _ in 0..4 {
            press(&mut first, KeyCode::Char('u'));
        }
        assert_eq!(names(&computer.dir), ["theirs"], "an undo took another Phosphor's bank");
        for _ in 0..4 {
            press_ctrl(&mut first, 'r');
        }
        assert_eq!(names(&computer.dir), ["bank 1", "theirs"]);
    }

    /// The launch's road to the player's files: with no dream.json yet,
    /// the files read as a launch reads them, a bank made on the panel is
    /// on the disk — the first write a real run once never made.
    #[test]
    fn the_first_bank_of_a_real_run_reaches_the_disk() {
        let computer = Computer::new("first-write");
        let path = computer.dir.join("dream.json");
        let _ = std::fs::remove_file(&path);
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.read_player_files(Some(path.clone()));
        dream_track(&mut app);
        app.nav.dream.row = Row::Bank;
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        assert!(path.exists(), "the bank never reached the disk");
        assert_eq!(Library::load(Some(path)).banks().len(), 1);
    }

    /// The panel draws at every size the house supports, never panicking,
    /// with its rows where a player looks for them.
    #[test]
    fn the_panel_draws_at_every_size() {
        let computer = Computer::new("sizes");
        let mut app = computer.run();
        let _ = dream_track(&mut app);
        let empty = screen(&app, 140, 40);
        assert!(empty.contains("DREAM SYNTH") && empty.contains("no banks yet"), "{empty}");
        bank_and_patch(&mut app);
        press(&mut app, KeyCode::Char('j'));
        add_layer(&mut app, InstrumentType::Juno60);
        for (w, h) in [(140, 40), (200, 50), (60, 16), (40, 10), (20, 6)] {
            let text = screen(&app, w, h);
            if w >= 60 {
                assert!(text.contains("Juno-60"), "{w}x{h}:\n{text}");
            }
        }
    }

    /// A hardware synth as a layer: chosen from the browser's track kinds,
    /// its port picked from the list and its program set on the external
    /// synth's own rows, each an undo step; the song can no longer render
    /// all of itself, and says so.
    #[test]
    fn a_hardware_layer_picks_its_port_and_program() {
        let computer = Computer::new("hardware");
        let mut app = computer.run();
        let idx = dream_track(&mut app);
        bank_and_patch(&mut app);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('a'));
        app.nav.instrument_modal.set_family(Family::Tracks);
        app.nav.instrument_modal.cursor = 0;
        press(&mut app, KeyCode::Enter);
        assert!(patch(&app, idx).has_hardware(), "the track kinds' external synth was not a layer");
        assert!(app.nav.tracks[idx].plays_hardware());
        app.nav.dream.column = phosphor_app::dream::column::Column::Sound;
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.dream.hardware, Some(0));
        app.nav.midi_out.ports = vec!["Juno-106 MIDI 1".into()];
        press(&mut app, KeyCode::Enter);
        assert!(screen(&app, 120, 40).contains("-- MENU --"));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Char('l'));
        let ext = |app: &App| match &patch(app, idx).layers[0].source {
            phosphor_app::dream::Source::External(e) => e.clone(),
            phosphor_app::dream::Source::Sound(_) => panic!("not a hardware layer"),
        };
        assert_eq!((ext(&app).port.as_str(), ext(&app).program), ("Juno-106 MIDI 1", Some(0)));
        let text = screen(&app, 120, 40);
        assert!(text.contains("EXTERNAL \u{b7} Juno-106 MIDI 1"), "{text}");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(ext(&app).program, None);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.dream.hardware, None);
        assert!(screen(&app, 140, 40).contains("ext \u{b7} Juno-106 MIDI 1 ch 1"));
    }

    /// On stage: the controller's program change picks patch N+1, a bank
    /// select before it picks the bank, one past the end says so; the
    /// stage view shows the name large and every zone labelled.
    #[test]
    fn program_changes_and_the_stage_view() {
        let computer = Computer::new("stage");
        let mut app = computer.run();
        let idx = dream_track(&mut app);
        bank_and_patch(&mut app);
        press(&mut app, KeyCode::Char('j'));
        add_layer(&mut app, InstrumentType::Rhodes);
        // A second patch in the bank, and a second bank with one patch.
        app.nav.dream.row = Row::Patch;
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        app.nav.dream.row = Row::Bank;
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        app.nav.dream.bank = 0;
        app.handle_tap_event(MidiMessageType::ProgramChange { channel: 0, program: 0 }, None);
        assert_eq!(patch(&app, idx).name, "patch 1");
        app.handle_tap_event(MidiMessageType::ProgramChange { channel: 0, program: 1 }, None);
        assert_eq!(patch(&app, idx).name, "patch 2");
        app.handle_tap_event(MidiMessageType::ProgramChange { channel: 0, program: 9 }, None);
        assert!(flash(&app).starts_with("no patch 10"), "{}", flash(&app));
        app.handle_tap_event(MidiMessageType::ControlChange { channel: 0, controller: 0, value: 1 }, None);
        app.handle_tap_event(MidiMessageType::ProgramChange { channel: 0, program: 0 }, None);
        assert_eq!(app.nav.dream.bank, 1);
        assert_eq!(app.nav.tracks[idx].dream_track().unwrap().bank, "bank 2");
        // The stage view, on the first patch's split.
        app.handle_tap_event(MidiMessageType::ControlChange { channel: 0, controller: 0, value: 0 }, None);
        app.handle_tap_event(MidiMessageType::ProgramChange { channel: 0, program: 0 }, None);
        press(&mut app, KeyCode::Char('v'));
        let text = screen(&app, 140, 40);
        assert!(text.contains("P A T C H   1") && text.contains("-- STAGE --"), "{text}");
        assert!(text.contains("Rhodes"), "the zone is not labelled:\n{text}");
        assert!(text.contains("patch 2 \u{25B8}"), "no next patch:\n{text}");
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(patch(&app, idx).name, "patch 2");
        let small = screen(&app, 60, 16);
        assert!(small.contains("STAGE"), "{small}");
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.nav.dream.stage);
    }

    /// A deleted bank asks first, and the track moves on to what is left.
    #[test]
    fn deleting_a_bank_asks_and_undoes() {
        let computer = Computer::new("delete");
        let mut app = computer.run();
        let _ = dream_track(&mut app);
        bank_and_patch(&mut app);
        app.nav.dream.row = Row::Bank;
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.message.contains("Delete bank"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.dream.library.is_empty());
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.dream.library.banks().len(), 1);
    }
}
