//! The panels a player types into, and what the screen says back.
//!
//! Three defects found by building a five-track song in the running
//! application, all of the same family: a control that looks like it works.
//!
//! * the `[inst]` tab drew a mock-up — `LFO rate`, `Filter cutoff`, four
//!   sections of plausible names at a hard-coded `0%`, wired to nothing —
//!   while the instrument's real panel sat in the narrow column beside it;
//! * the save prompt opened with `sessions/untitled.phos` already in the
//!   field and the cursor at the end, so a typed name landed after the
//!   extension and the file that appeared was called untitled;
//! * drawing the first note on an empty track made a clip out of nothing and
//!   said so nowhere.
//!
//! Every test here drives `handle_event` with the events a terminal sends, or
//! reads the rendered buffer, because all three passed every test that did
//! neither.

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{ClipTab, ClipViewFocus, InstrumentType, Pane};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn press(app: &mut App, code: KeyCode) {
        app.handle_event(Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }));
    }

    fn type_text(app: &mut App, text: &str) {
        for ch in text.chars() {
            press(app, KeyCode::Char(ch));
        }
    }

    fn screen(app: &App, width: u16, height: u16) -> String {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        // The status the running application would be showing, because that
        // is what the bottom bar draws and half of what is under test here
        // is what the bottom bar says.
        let status = app.live_status();
        terminal
            .draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, status))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// An instrument track with the `[inst]` tab open and the keyboard on it.
    fn panel_app(instrument: InstrumentType) -> App {
        let mut app = app();
        app.create_instrument_track(instrument);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = 0;
        // The panel these tests are about, not the face it opens on.
        for device in phosphor_app::device::FaceDevice::ALL {
            app.nav.device_views.set_face(device, false);
        }
        let _ = app.drain_mixer_commands();
        app
    }

    fn params(app: &App) -> Vec<f32> {
        app.nav.current_track().unwrap().synth_params.clone()
    }

    // ── The instrument tab ──

    /// The tab is the instrument's own panel now, not a drawing of one.
    #[test]
    fn the_instrument_tab_draws_the_real_controls() {
        let app = panel_app(InstrumentType::Juno60);
        let text = screen(&app, 120, 40);

        assert!(text.contains("Juno-60"), "the panel does not say whose it is:\n{text}");
        assert!(text.contains("25 controls"), "no control count:\n{text}");
        for real in ["patch", "lfo rate", "dco lfo", "pwm mode", "sustain", "chorus"] {
            assert!(text.contains(real), "the real control {real:?} is missing:\n{text}");
        }
        // The patch selector reads its patch, not a percentage.
        assert!(text.contains("STRINGS"), "the patch is not named:\n{text}");

        // ...and none of the mock-up survives.
        for fake in ["bend range", "portamento", "env amt", "Envelope"] {
            assert!(!text.contains(fake), "the placeholder panel is still drawn: {fake:?}");
        }
    }

    /// Every control is reachable and visible: put the cursor on each one in
    /// turn and it is on the screen, whichever page it lives on. The
    /// Prophet-6's eighty-four are the reason this tab exists.
    #[test]
    fn every_control_of_every_instrument_can_be_seen() {
        for instrument in InstrumentType::ALL.iter().copied() {
            if instrument.is_sequencer() {
                continue;
            }
            let mut app = panel_app(instrument);
            let names = match instrument {
                InstrumentType::DrumRack => &phosphor_dsp::drum_rack::PARAM_NAMES[..],
                InstrumentType::DX7 => &phosphor_dsp::dx7::PARAM_NAMES[..],
                InstrumentType::Jupiter8 => &phosphor_dsp::jupiter::PARAM_NAMES[..],
                InstrumentType::Odyssey => &phosphor_dsp::odyssey::PARAM_NAMES[..],
                InstrumentType::Juno60 => &phosphor_dsp::juno::PARAM_NAMES[..],
                InstrumentType::Juno106 => &phosphor_dsp::juno::j106::PARAM_NAMES[..],
                InstrumentType::Rhodes => &phosphor_dsp::rhodes::PARAM_NAMES[..],
                InstrumentType::LittlePhatty => &phosphor_dsp::phatty::PARAM_NAMES[..],
                InstrumentType::Prophet6 => &phosphor_dsp::prophet6::PARAM_NAMES[..],
                InstrumentType::Teo5 => &phosphor_dsp::teo5::PARAM_NAMES[..],
                InstrumentType::Sampler => &phosphor_dsp::sampler::PARAM_NAMES[..],
                InstrumentType::B3 => &phosphor_dsp::organ::PARAM_NAMES[..],
                InstrumentType::Cs80 => &phosphor_dsp::cs80::PARAM_NAMES[..],
                InstrumentType::Wavetable => &phosphor_dsp::wavetable::PARAM_NAMES[..],
                _ => &phosphor_dsp::synth::PARAM_NAMES[..],
            };
            let count = params(&app).len().min(names.len());
            assert!(count > 0, "{instrument:?} has no parameters");

            for (index, name) in names.iter().enumerate().take(count) {
                app.nav.clip_view.synth_param_cursor = index;
                let text = screen(&app, 120, 40);
                // A program control is named by its place in the bank,
                // `prog 01`, where the instrument's labels carry no number.
                let shown = phosphor_app::program_bank::name(instrument, &params(&app), index);
                let name = shown.as_deref().unwrap_or(name);
                assert!(
                    text.contains(name),
                    "{instrument:?} control {index} ({name}) is not on the screen when the \
                     cursor is on it",
                );
            }
        }
    }

    /// Keys typed into the tab reach the instrument — the panel changes and
    /// so does the audio thread. This is the whole complaint: the tab
    /// answered keys and nothing happened anywhere.
    #[test]
    fn keys_in_the_instrument_tab_reach_the_instrument() {
        let mut app = panel_app(InstrumentType::Juno60);
        press(&mut app, KeyCode::Char('j')); // off the patch selector
        press(&mut app, KeyCode::Char('j'));
        let index = app.nav.clip_view.synth_param_cursor;
        assert_eq!(index, 2, "j did not walk the controls");

        let before = params(&app);
        press(&mut app, KeyCode::Char('l'));
        let after = params(&app);
        assert!(after[index] > before[index], "l did not turn the knob");
        assert_eq!(
            before.iter().zip(&after).filter(|(a, b)| a != b).count(),
            1,
            "one keypress moved more than one control",
        );

        let commands = app.drain_mixer_commands();
        assert!(
            commands.iter().any(|command| matches!(
                command,
                MixerCommand::SetParameter { param_index, .. } if *param_index == index
            )),
            "the audio thread was never told",
        );

        press(&mut app, KeyCode::Char('h'));
        assert!(
            (params(&app)[index] - before[index]).abs() < 1e-6,
            "h did not put it back",
        );
    }

    /// The patch knob is the first control, and turning it reloads the whole
    /// panel — every value of which has to reach the audio thread, or the
    /// sound is half the old patch.
    #[test]
    fn the_patch_knob_reloads_the_whole_panel() {
        let mut app = panel_app(InstrumentType::Juno60);
        let before = params(&app);

        press(&mut app, KeyCode::Char('l'));
        let after = params(&app);
        assert_ne!(before[0], after[0], "the patch did not change");
        assert!(
            before.iter().zip(&after).filter(|(a, b)| a != b).count() > 1,
            "the patch changed but nothing else did",
        );

        let sent = app
            .drain_mixer_commands()
            .into_iter()
            .filter(|command| matches!(command, MixerCommand::SetParameter { .. }))
            .count();
        assert_eq!(sent, after.len(), "the audio thread got part of a patch");
    }

    /// Esc leaves the panel rather than being swallowed by it.
    #[test]
    fn escape_leaves_the_instrument_tab() {
        let mut app = panel_app(InstrumentType::Juno60);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.focused_pane, Pane::Tracks);
    }

    // ── The save prompt ──
    //
    // The typed prompt is the road behind `/` now rather than the front
    // door — the save picker is the front door — so these drive it the way a
    // player reaches it. What it does once it is open has not changed, and
    // neither have the defects it was shaped around.

    /// The save picker's `/`, which is how the typed prompt is reached.
    fn typed_save_prompt(app: &mut App) {
        app.handle_save();
        assert!(app.nav.file_picker.open, "no save picker");
        press(app, KeyCode::Char('/'));
        assert!(app.nav.input_modal.open, "`/` did not offer the typed prompt");
        assert!(!app.nav.file_picker.open, "the picker stayed up behind the field");
    }

    /// The prompt asks for a name, and takes exactly the name it is given.
    ///
    /// It used to open on `sessions/untitled.phos` with the cursor at the
    /// end: a player typing the name of their song got
    /// `sessions/untitled.phosneon_causeway`, and the file was untitled.
    /// Then it opened on the folder alone, which was correct and still made
    /// a player read an absolute path before they could type. Now the field
    /// is empty and the folder is named under it.
    #[test]
    fn the_save_prompt_takes_exactly_what_is_typed() {
        let mut app = app();
        typed_save_prompt(&mut app);

        assert_eq!(app.nav.input_modal.value(), "", "the field opens with something in it");
        assert_eq!(app.nav.input_modal.cursor, 0);
        // The folder named under the field is the folder the save will
        // actually use — the picker's own, which is where `/` was pressed.
        // Two lookups would be two answers waiting to differ, which is
        // exactly how a file goes missing.
        assert_eq!(
            app.nav.input_modal.hint(),
            app.projects_dir().display().to_string(),
            "the prompt names a different folder than the save would use",
        );

        type_text(&mut app, "neon_causeway");
        assert_eq!(app.nav.input_modal.value(), "neon_causeway");
        assert_eq!(app.nav.input_modal.resolved(), "neon_causeway");
        assert!(app.nav.input_modal.placeholder().is_empty(), "the suggestion outstayed its welcome");

        // ...and the folder is on the screen, because a save that lands
        // somewhere the prompt never named is a save that goes missing.
        let text = screen(&app, 100, 30);
        assert!(text.contains("neon_causeway"), "the name is not on the screen:\n{text}");
        assert!(text.contains("into "), "the folder is not on the screen:\n{text}");
    }

    /// Enter on an untouched prompt still means untitled — the suggestion is
    /// a default, not a decoration.
    #[test]
    fn an_untouched_save_prompt_falls_back_to_the_suggestion() {
        let mut app = app();
        typed_save_prompt(&mut app);

        assert_eq!(app.nav.input_modal.placeholder(), "untitled.phos");
        assert_eq!(app.nav.input_modal.resolved(), "untitled.phos");

        // ...and it is on the screen, so nobody has to guess what Enter does.
        assert!(
            screen(&app, 100, 30).contains("untitled.phos"),
            "the suggestion is not shown",
        );
    }

    /// A field longer than the box it is drawn in scrolls, so what is being
    /// typed is what is visible. A name can be any length, and the prompt is
    /// fifty columns wide wherever it is opened.
    #[test]
    fn a_long_path_scrolls_rather_than_running_off_the_prompt() {
        let mut app = app();
        typed_save_prompt(&mut app);
        type_text(&mut app, "a_rather_long_song_name_for_the_evening_and_the_one_after_it");

        let text = screen(&app, 100, 30);
        assert!(
            text.contains("after_it"),
            "the end of what was typed is not on the screen:\n{text}",
        );
        assert!(text.contains('\u{2026}'), "nothing said the field was scrolled:\n{text}");

        // ...and every line of the modal still fits inside its border.
        for line in text.lines().filter(|line| line.contains("name:")) {
            let width = line.trim_end().chars().count();
            assert!(width <= 100, "the field ran off the terminal: {width}");
        }
    }

    /// The name goes into the projects folder, which is the folder the
    /// picker opens on: a save the picker cannot find is the whole defect
    /// this changed for.
    #[test]
    fn a_saved_name_lands_in_the_projects_folder() {
        let dir = std::env::temp_dir()
            .join(format!("phosphor-savename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut app = app();
        app.browse_sessions = Some(dir.clone());

        // The whole gesture, through the front door: Ctrl+S on a session
        // with no path opens the save picker, the name is typed into it, and
        // Enter writes it into the folder the picker is showing.
        app.handle_save();
        assert!(app.nav.file_picker.open, "the first save did not offer the picker");
        type_text(&mut app, "neon_causeway");
        press(&mut app, KeyCode::Enter);
        assert!(dir.join("neon_causeway.phos").is_file(), "the session is not in the folder");
        assert!(
            app.live_status().is_some_and(|s| s.contains("saved")),
            "the save said nothing: {:?}",
            app.live_status(),
        );

        // ...and from then on Ctrl+S goes back to that same file rather
        // than asking again.
        app.handle_save();
        assert!(!app.nav.input_modal.open, "the quick save asked for a name");
        assert!(!app.nav.file_picker.open, "the quick save offered the list again");

        // A path is still a path: typed with a separator, it goes exactly
        // where it says.
        let elsewhere = dir.join("ideas");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let typed = elsewhere.join("sketch.phos");
        app.do_save(&typed.to_string_lossy());
        assert!(typed.is_file(), "a typed path did not land where it was typed");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A name with characters outside ASCII in it does not take the
    /// application down. The field used to slice its buffer by bytes.
    #[test]
    fn a_name_with_wide_characters_does_not_panic() {
        let mut app = app();
        typed_save_prompt(&mut app);
        type_text(&mut app, "prélude_日本");
        let _ = screen(&app, 100, 30);
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Left);
        let _ = screen(&app, 100, 30);
        press(&mut app, KeyCode::Backspace);
        let _ = screen(&app, 100, 30);
        assert!(app.nav.input_modal.value().contains("prélude"));
    }

    /// Typing takes the suggestion off the screen: it is where the name goes,
    /// not something to read around.
    #[test]
    fn the_suggestion_gets_out_of_the_way() {
        let mut app = app();
        typed_save_prompt(&mut app);
        type_text(&mut app, "b");
        assert!(app.nav.input_modal.placeholder().is_empty());
        assert!(!screen(&app, 100, 30).contains("untitled.phos"));

        // ...and comes back if the name is erased again.
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.nav.input_modal.placeholder(), "untitled.phos");
    }

    /// The open prompt was always right, and stays right.
    #[test]
    fn the_open_prompt_has_no_suggestion() {
        let mut app = app();
        app.nav.input_modal.open_load();
        assert!(app.nav.input_modal.placeholder().is_empty());
        let value = app.nav.input_modal.value().to_string();
        assert_eq!(app.nav.input_modal.resolved(), value);
    }

    // ── The clip that appears out of nowhere ──

    /// Drawing the first note on an empty track makes a clip. Saying so is
    /// the difference between a feature and a surprise: the only other sign
    /// of it is a block appearing in a pane the player is not looking at.
    #[test]
    fn drawing_on_an_empty_track_says_a_clip_was_made() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Juno60);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        assert!(app.nav.current_track().unwrap().clips.is_empty());

        press(&mut app, KeyCode::Char('n'));

        assert_eq!(app.nav.current_track().unwrap().clips.len(), 1, "no clip was made");
        let status = app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("clip 1 created"), "nothing was said: {status:?}");
        assert!(status.contains("bar"), "the status does not say how long: {status:?}");
        assert!(
            screen(&app, 100, 30).contains("clip 1 created"),
            "the message never reached the bottom bar",
        );

        // The second note on the same clip says nothing — one clip, one
        // announcement.
        app.status_message = None;
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.current_track().unwrap().clips.len(), 1);
        assert!(app.live_status().is_none(), "the message repeated on every note");
    }

    /// A window of any size draws without crashing: none at all (some ptys
    /// start that way), a sliver, and just under the smallest real layout,
    /// which asks for more room instead.
    #[test]
    fn a_tiny_window_asks_for_room_instead_of_crashing() {
        let mut app = panel_app(InstrumentType::Sampler);
        for (w, h) in [(0, 0), (1, 1), (0, 40), (120, 0), (3, 2), (59, 40), (120, 15)] {
            screen(&app, w, h);
        }
        assert!(screen(&app, 59, 20).contains("Make the window bigger"));
        assert!(!screen(&app, 60, 16).contains("Make the window bigger"));
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('f'));
        for (w, h) in [(0, 0), (1, 1), (60, 16), (61, 17)] {
            screen(&app, w, h);
        }
    }
}

/// The help browser: a list of topics that opens a reference card.
///
/// It shipped as nine one-line summaries with nothing behind them and an
/// Enter key that resolved rows by their shortcut — help topics have no
/// shortcut, so Enter did nothing at all and the section was a menu to
/// nowhere. There was no themes topic either, which is the one thing a
/// player is most likely to go looking for.
#[cfg(test)]
mod help {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use phosphor_app::state::{HelpLine, HELP_TOPICS};
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::SpaceMenuSection;

    fn app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        // What the main loop tells it every frame.
        app.nav.space_menu.set_terminal_rows(40);
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        app.handle_event(Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }));
    }

    fn screen(app: &App) -> String {
        let backend = ratatui::backend::TestBackend::new(100, 40);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal
            .draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, None))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..40u16)
            .map(|y| (0..100u16).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Open the help list with the cursor on topic `index`.
    fn open_list(index: usize) -> App {
        let mut app = app();
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.nav.space_menu.section, SpaceMenuSection::Help);
        for _ in 0..index {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.space_menu.cursor, index);
        app
    }

    /// The defect, for every topic there is: Enter opens a card with the
    /// topic's own content on it.
    #[test]
    fn enter_opens_a_card_for_every_topic() {
        for (index, topic) in HELP_TOPICS.iter().enumerate() {
            let mut app = open_list(index);
            press(&mut app, KeyCode::Enter);
            // The tour's row is the one exception: Enter starts the tour,
            // which is the way back to it (its card is what a search finds).
            if topic.title == phosphor_app::state::TOUR_TOPIC {
                assert!(app.nav.tour.is_open(), "enter on the tour's row did not start the tour");
                assert!(!app.nav.space_menu.open, "the menu stayed up over the tour");
                continue;
            }

            assert_eq!(
                app.nav.space_menu.topic,
                Some(index),
                "enter on {:?} opened nothing",
                topic.title,
            );
            assert!(!topic.body.is_empty(), "{:?} has an empty card", topic.title);

            let text = screen(&app);
            assert!(
                text.contains(&format!("help \u{00b7} {}", topic.title)),
                "the card for {:?} is not on the screen:\n{text}",
                topic.title,
            );
            // ...and the first thing the card says is on the screen too, so
            // "opened" means "readable" rather than "an empty box".
            let first = topic
                .body
                .iter()
                .find_map(|line| match line {
                    HelpLine::Heading(text) | HelpLine::Note(text) => Some(*text),
                    HelpLine::Key(keys, _) => Some(*keys),
                    HelpLine::Gap => None,
                })
                .expect("a card of nothing but blank lines");
            assert!(
                text.contains(first),
                "the card for {:?} drew none of its content:\n{text}",
                topic.title,
            );
        }
    }

    /// The tour from help: its card has every key while it is up, steps
    /// with Enter and h, is whole at 60×16, and Esc goes back to the list.
    #[test]
    fn the_tour_takes_its_keys_and_esc_goes_back_to_help() {
        let tour = HELP_TOPICS.iter().position(|t| t.title == phosphor_app::state::TOUR_TOPIC).unwrap();
        let mut app = open_list(tour);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tour.current().map(|(at, _)| at), Some(0));
        // Space would open the menu behind the card: it does nothing.
        press(&mut app, KeyCode::Char(' '));
        assert!(!app.nav.space_menu.open, "a key went through the tour's card");
        assert_eq!(app.nav.tour.current().map(|(at, _)| at), Some(0));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tour.current().map(|(at, _)| at), Some(1));

        let backend = ratatui::backend::TestBackend::new(60, 16);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, None)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let text: String = (0..16u16)
            .map(|y| (0..60u16).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        let step = phosphor_app::tour::STEPS[1];
        assert!(text.contains("tour 2/6") && text.contains(step.title), "the card is not whole at 60x16:\n{text}");
        for line in step.lines {
            assert!(text.contains(line), "{line:?} is cut at 60x16:\n{text}");
        }
        assert!(text.contains("-- TOUR --"), "no mode tag:\n{text}");

        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.tour.current().map(|(at, _)| at), Some(0));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.tour.is_open());
        assert!(app.nav.space_menu.open && app.nav.space_menu.section == SpaceMenuSection::Help);
        assert_eq!(app.nav.space_menu.cursor, tour);
    }

    /// On the smallest terminal the list is shorter than the topics: it
    /// follows the cursor down, so the last topic can be reached and read.
    #[test]
    fn the_topic_list_scrolls_on_a_small_terminal() {
        let last = HELP_TOPICS.len() - 1;
        let app = open_list(last);
        let backend = ratatui::backend::TestBackend::new(60, 16);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, None)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let text: String = (0..16u16)
            .map(|y| (0..60u16).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        assert!(text.contains(&format!("\u{25B6} {}", HELP_TOPICS[last].title)), "the last topic is off the screen:\n{text}");
    }

    /// The topic list is the application as it is today. Two of the old ones
    /// described things that were never built — "plugins: loading and
    /// managing plugins" promised a runtime plugin loader — and the one a
    /// player asks for first was not there at all. Plugins has its topic
    /// back now that there is a loader for it to describe.
    #[test]
    fn the_topics_are_the_ones_the_application_has() {
        let titles: Vec<&str> = HELP_TOPICS.iter().map(|topic| topic.title).collect();
        assert_eq!(
            titles,
            vec![
                "tour",
                "navigation",
                "transport",
                "tracks",
                "clips",
                "piano roll",
                "note tools",
                "step sequencer",
                "patterns",
                "chance",
                "fingers",
                "playground",
                "keys",
                "effects",
                "sends & master",
                "mixer",
                "tonnetz",
                "wingman",
                "lfo",
                "automation",
                "instruments",
                "sampler",
                "plugins",
                "controllers",
                "external synths",
                "dream synth",
                "presets & sessions",
                "export",
                "audio tracks",
                "comping and punch",
                "pitch editing",
                "midi files",
                "tempo & ruler",
                "time-stretch",
                "arranging",
                "chord track",
                "undo history",
                "themes",
                "motion",
                "window",
                "mouse",
                "shortcuts",
            ],
        );
    }

    /// Themes, which is what the player went looking for and could not find.
    #[test]
    fn the_themes_card_says_how_to_cycle_and_where_the_choice_is_kept() {
        let index = HELP_TOPICS.iter().position(|t| t.title == "themes").unwrap();
        let mut app = open_list(index);
        press(&mut app, KeyCode::Enter);
        let text = screen(&app);

        assert!(text.contains("spc+v"), "the card does not say which key:\n{text}");
        assert!(text.contains("config.json"), "it does not say where the choice is kept");
        assert!(text.contains(".phosphor"), "it does not say which folder");
        for name in ["Phosphor", "Gruvbox", "Catppuccin", "SpaceVim2"] {
            assert!(text.contains(name), "the theme {name} is not named on the card");
        }
        // Every one of them, by the theme module's own list.
        for name in crate::theme::THEME_NAMES {
            assert!(text.contains(name), "the theme {name} is missing from the card");
        }
    }

    /// The transport card carries the stop key, which is newer than the
    /// manual and the first thing a player looks for after play.
    #[test]
    fn the_transport_card_carries_stop() {
        let index = HELP_TOPICS.iter().position(|t| t.title == "transport").unwrap();
        let mut app = open_list(index);
        press(&mut app, KeyCode::Enter);
        let text = screen(&app);
        assert!(text.contains("spc+0"), "no stop key on the transport card:\n{text}");
        assert!(text.contains("bar 1"), "it does not say where stop goes");
    }

    /// Esc walks back out the way Enter came in: card, list, closed.
    #[test]
    fn escape_walks_out_of_the_card_and_then_the_menu() {
        let mut app = open_list(2);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.space_menu.topic.is_some());

        press(&mut app, KeyCode::Esc);
        assert!(app.nav.space_menu.topic.is_none(), "esc did not close the card");
        assert!(app.nav.space_menu.open, "esc closed the menu as well as the card");
        assert_eq!(app.nav.space_menu.cursor, 2, "the list lost its place");

        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.space_menu.open, "esc did not close the menu");
    }

    /// A card longer than its box scrolls, and stops at both ends.
    #[test]
    fn a_long_card_scrolls_and_stops() {
        let index = HELP_TOPICS
            .iter()
            .position(|t| t.title == "step sequencer")
            .unwrap();
        let mut app = open_list(index);
        press(&mut app, KeyCode::Enter);
        assert!(
            app.nav.space_menu.scroll_max() > 0,
            "this card was supposed to be longer than the box",
        );

        let top = screen(&app);
        assert!(top.contains("more"), "a scrollable card does not say so:\n{top}");
        for _ in 0..6 {
            press(&mut app, KeyCode::Char('j'));
        }
        let moved = screen(&app);
        assert_ne!(top, moved, "j did not scroll the card");
        assert_eq!(app.nav.space_menu.scroll, 6);

        // ...and it stops at the bottom rather than scrolling into nothing.
        for _ in 0..200 {
            press(&mut app, KeyCode::Char('j'));
        }
        let bottom = screen(&app);
        assert_eq!(app.nav.space_menu.scroll, app.nav.space_menu.scroll_max());
        let last = match HELP_TOPICS[index].body.last().unwrap() {
            HelpLine::Key(keys, _) => *keys,
            HelpLine::Heading(text) | HelpLine::Note(text) => *text,
            HelpLine::Gap => " ",
        };
        assert!(bottom.contains(last), "the end of the card is unreachable:\n{bottom}");

        for _ in 0..200 {
            press(&mut app, KeyCode::Char('k'));
        }
        assert_eq!(app.nav.space_menu.scroll, 0);
        assert_eq!(screen(&app), top, "scrolling back up did not come home");
    }

    /// A page of text is not a menu: the shortcuts underneath do not fire
    /// while one is open, so reading about the transport cannot start it.
    #[test]
    fn a_card_swallows_the_shortcuts_underneath_it() {
        let mut app = open_list(1);
        press(&mut app, KeyCode::Enter);

        press(&mut app, KeyCode::Char('p'));
        assert!(!app.engine.transport.is_playing(), "reading about play started it");
        assert!(app.nav.space_menu.topic.is_some(), "a stray key closed the card");

        press(&mut app, KeyCode::Tab);
        assert_eq!(
            app.nav.space_menu.section,
            SpaceMenuSection::Help,
            "tab switched sections from under the card",
        );
    }

    /// Every theme, one card. Nothing in the help browser picks a colour of
    /// its own — the overlay is drawn from the palette like everything else.
    #[test]
    fn the_card_belongs_to_the_theme() {
        let mut app = open_list(5);
        press(&mut app, KeyCode::Enter);
        let first = screen(&app);
        for index in 0..crate::theme::THEME_COUNT {
            crate::theme::set_theme(index);
            assert_eq!(
                screen(&app),
                first,
                "the help card drew different characters in theme {}",
                crate::theme::theme_name(),
            );
        }
        crate::theme::set_theme(0);
        assert!(
            !include_str!("ui/overlays.rs").contains("Color::Rgb"),
            "an overlay names a colour instead of asking the theme for one",
        );
    }

    /// Every line of every card fits the card. A reference that is clipped
    /// at the right margin is a reference that lies by omission — and the
    /// lines are written by hand, so nothing else stops one from growing.
    #[test]
    fn every_line_fits_the_card() {
        // The card is 72 columns wide; four of them are its borders and the
        // padding inside them, and a key column is sixteen.
        const TEXT: usize = 72 - 4;
        const KEYS: usize = 16;

        for topic in HELP_TOPICS {
            assert!(topic.title.chars().count() <= 20, "{:?} is a long title", topic.title);
            assert!(
                topic.summary.chars().count() <= 46,
                "the summary of {:?} does not fit the list",
                topic.title,
            );
            for line in topic.body {
                let width = match line {
                    HelpLine::Heading(text) | HelpLine::Note(text) => text.chars().count() + 2,
                    HelpLine::Key(keys, action) => {
                        assert!(
                            keys.chars().count() < KEYS,
                            "the keys {keys:?} in {:?} overflow their column",
                            topic.title,
                        );
                        2 + KEYS + action.chars().count()
                    }
                    HelpLine::Gap => 0,
                };
                assert!(
                    width <= TEXT,
                    "a line of {:?} is {width} columns wide: {line:?}",
                    topic.title,
                );
            }
        }
    }
}

/// The effect layer's face: the chain, and the eight-band parametric behind
/// a slot of it.
///
/// Everything here drives `handle_event` and reads the rendered buffer,
/// because the two questions that matter about an effect panel are whether a
/// key reaches the audio thread and whether the number on the screen is the
/// one the filter is running.
#[cfg(test)]
mod fx {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use phosphor_core::fx::ReturnSlot;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{ClipTab, ClipViewFocus, FxPanelTab, FxType, FxView, InstrumentType, Pane, TrackElement};

    fn press(app: &mut App, code: KeyCode) {
        app.handle_event(Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }));
    }

    fn press_shift(app: &mut App, code: KeyCode) {
        app.handle_event(Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::SHIFT,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }));
    }

    fn screen(app: &App, width: u16, height: u16) -> String {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        let status = app.live_status();
        terminal
            .draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, status))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A track with an EQ in it, the chain list focused.
    fn chain_app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false);
        app.create_instrument_track(InstrumentType::Juno60);
        app.nav.add_fx(FxType::Eq);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        on_panels(&mut app);
        let _ = app.drain_mixer_commands();
        app
    }

    /// Every face device shown as its panel: these tests are the panels'.
    /// The faces' own are in `test_faces`.
    fn on_panels(app: &mut App) {
        for device in phosphor_app::device::FaceDevice::ALL {
            app.nav.device_views.set_face(device, false);
        }
    }

    /// The panel open on the EQ.
    fn eq_app() -> App {
        let mut app = chain_app();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
        app
    }

    fn params(app: &App) -> Vec<f32> {
        app.nav.current_track().unwrap().fx_chain[0].params.clone()
    }

    /// A track with a delay in it, the panel open on it.
    fn delay_app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false);
        app.create_instrument_track(InstrumentType::Juno60);
        let outcome = app.nav.add_fx(FxType::Delay);
        app.apply_fx_add(outcome);
        on_panels(&mut app);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
        app
    }

    /// The cursor walked down to a named control.
    fn to_delay_control(app: &mut App, control: usize) {
        while app.nav.clip_view.fx.band < control {
            press(app, KeyCode::Char('j'));
        }
        while app.nav.clip_view.fx.band > control {
            press(app, KeyCode::Char('k'));
        }
        assert_eq!(app.nav.clip_view.fx.band, control);
    }

    /// A track with a reverb in it, the panel open on it.
    fn reverb_app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false);
        app.create_instrument_track(InstrumentType::Juno60);
        let outcome = app.nav.add_fx(FxType::Reverb);
        app.apply_fx_add(outcome);
        on_panels(&mut app);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
        app
    }

    // ── The chain ──

    /// The slot list: what is in the chain, which one the cursor is on, and
    /// whether each one is in the signal path.
    #[test]
    fn the_chain_lists_its_slots() {
        let app = chain_app();
        let text = screen(&app, 120, 40);
        assert!(text.contains("eq"), "the slot is not listed:\n{text}");
        assert!(text.contains('\u{25CF}'), "no active mark on an active slot");
        assert!(text.contains("enter open"), "the list does not say what enter does");
    }

    /// Bypass, from the list, on both sides: the glyph changes and the audio
    /// thread is told.
    #[test]
    fn bypass_toggles_the_slot_glyph_and_the_signal_path() {
        // The slot's own row, not the hint line under the list.
        let slot_row = |app: &App| {
            screen(app, 120, 40)
                .lines()
                .find(|line| line.contains("eq"))
                .unwrap_or_default()
                .to_string()
        };
        let mut app = chain_app();
        assert!(slot_row(&app).contains('\u{25CF}'), "an active slot is not marked active");
        assert!(!slot_row(&app).contains("byp"));

        press(&mut app, KeyCode::Char('b'));
        assert!(app.nav.current_track().unwrap().fx_chain[0].bypass);
        let row = slot_row(&app);
        assert!(row.contains("byp"), "the row does not say it is bypassed: {row:?}");
        assert!(row.contains('\u{25CB}'), "the switch glyph did not change: {row:?}");
        assert!(
            app.drain_mixer_commands().iter().any(|c| matches!(
                c,
                MixerCommand::SetFxBypass { bypass: true, slot: 0, .. }
            )),
            "the audio thread was not told",
        );

        press(&mut app, KeyCode::Char('b'));
        assert!(!app.nav.current_track().unwrap().fx_chain[0].bypass);
    }

    /// Reorder round-trips: the mirror moves, the audio thread is told, and
    /// moving it back puts the chain where it started.
    #[test]
    fn reordering_round_trips() {
        let mut app = chain_app();
        app.nav.add_fx(FxType::Eq);
        let _ = app.drain_mixer_commands();
        assert_eq!(app.nav.current_track().unwrap().fx_chain.len(), 2);

        // Mark the two apart, so a move is visible in the mirror.
        app.set_fx_param(app.nav.track_cursor, 1, 2, 6.0);
        let _ = app.drain_mixer_commands();

        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.fx_cursor, 1);
        press(&mut app, KeyCode::Char('['));
        assert_eq!(app.nav.clip_view.fx_cursor, 0, "the cursor did not follow the slot");
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[2], 6.0);
        assert!(
            app.drain_mixer_commands()
                .iter()
                .any(|c| matches!(c, MixerCommand::MoveFx { from: 1, to: 0, .. })),
            "the audio thread was not told to move it",
        );

        press(&mut app, KeyCode::Char(']'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[1].params[2], 6.0);
        assert_eq!(app.nav.clip_view.fx_cursor, 1);
    }

    /// Removing asks first, and then removes on both sides.
    #[test]
    fn removing_an_effect_asks_and_then_removes_it() {
        let mut app = chain_app();
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.open, "it removed without asking");
        assert!(!app.nav.current_track().unwrap().fx_chain.is_empty());

        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.current_track().unwrap().fx_chain.is_empty());
        assert!(
            app.drain_mixer_commands()
                .iter()
                .any(|c| matches!(c, MixerCommand::RemoveFx { slot: 0, .. })),
            "the audio thread kept the effect",
        );
    }

    /// The chain is the same feature on a bus and on the master: same list,
    /// same keys, same commands, addressed at the strip the cursor is on.
    #[test]
    fn the_chain_works_on_a_bus_and_on_the_master() {
        // A return's row has no name of its own until it is given one.
        for name in ["rvb", "master"] {
            let mut app = chain_app();
            let index = (0..app.nav.tracks.len())
                .find(|&i| app.nav.strip_name(i) == name)
                .unwrap_or_else(|| panic!("no {name} track"));
            app.nav.track_cursor = index;
            // Send A already carries the plate a new session ships with, so
            // the EQ lands ahead of it: the canonical order is tone before
            // time, and adding an effect inserts at its place rather than
            // appending.
            let before = app.nav.tracks[index].fx_chain.len();
            app.nav.add_fx(FxType::Eq);
            let _ = app.drain_mixer_commands();

            assert_eq!(
                app.nav.tracks[index].fx_chain.len(),
                before + 1,
                "no slot on {name}"
            );
            assert_eq!(app.nav.tracks[index].fx_chain[0].fx_type, FxType::Eq);
            app.nav.clip_view.fx_cursor = 0;
            press(&mut app, KeyCode::Char('b'));
            assert!(app.nav.tracks[index].fx_chain[0].bypass, "bypass did not reach {name}");
            assert!(
                app.drain_mixer_commands()
                    .iter()
                    .any(|c| matches!(c, MixerCommand::SetFxBypass { .. })),
                "the audio thread was not told about {name}",
            );
        }
    }

    // ── The EQ panel ──

    /// The curve takes every row the pane can spare — a taller window is a
    /// taller curve, with no cap — and goes before the numbers do on the
    /// smallest one, because a player can mix off numbers and cannot mix off
    /// a picture.
    #[test]
    fn the_curve_grows_with_the_pane_and_the_numbers_stay() {
        // How tall the curve is drawn: the rows from its +12 gridline to its
        // −12 one.
        let span = |text: &str| {
            let row = |label: &str| text.lines().position(|l| l.contains(&format!("{label}  \u{2508}")));
            row("-12").zip(row("+12")).map_or(0, |(low, high)| low.saturating_sub(high))
        };
        let tall = screen(&eq_app(), 120, 40);
        assert!(tall.contains("+12") && tall.contains("-12"), "no gridlines:\n{tall}");
        assert!(tall.contains("100") && tall.contains("10k"), "no decade ticks:\n{tall}");
        let taller = screen(&eq_app(), 120, 60);
        assert!(span(&taller) > span(&tall), "the curve stopped growing:\n{taller}");
        assert!(span(&tall) > 10, "the curve is still capped:\n{tall}");

        for (w, h) in [(120, 40), (80, 24), (60, 16)] {
            let text = screen(&eq_app(), w, h);
            assert!(text.contains("hpf 30"), "the band strip went at {w}x{h}:\n{text}");
            assert!(text.contains("band 1"), "the readout went at {w}x{h}:\n{text}");
        }
    }

    /// A gain edit moves the number and the curve together. The curve is
    /// drawn from the EQ's own response, so if they ever disagree it is the
    /// drawing that is wrong.
    #[test]
    fn a_gain_edit_moves_the_number_and_the_curve() {
        let mut app = eq_app();
        // Band 5 — the 2.5 kHz bell — held, and its gain.
        press(&mut app, KeyCode::Char('5'));
        let before = screen(&app, 120, 40);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.clip_view.fx.locked);
        press(&mut app, KeyCode::Char('j')); // the frequency, then the gain
        assert_eq!(app.nav.clip_view.fx.control, 2, "not on the gain");
        // Four coarse presses: +12 dB.
        for _ in 0..4 {
            press_shift(&mut app, KeyCode::Char('L'));
        }

        assert_eq!(params(&app)[4 * FxView::CONTROLS + 2], 12.0, "the gain did not land on +12");
        let after = screen(&app, 120, 40);
        assert!(after.contains("+12.0"), "the number is not on the screen:\n{after}");
        assert_ne!(before, after, "nothing moved");
        // ...and the curve itself changed, not only the number.
        let braille = |text: &str| {
            text.chars().filter(|c| ('\u{2801}'..='\u{28FF}').contains(c)).count()
        };
        assert!(braille(&after) > 0);
        let curve_before: String = before.lines().filter(|l| l.contains('\u{2800}') || braille(l) > 0).collect();
        let curve_after: String = after.lines().filter(|l| l.contains('\u{2800}') || braille(l) > 0).collect();
        assert_ne!(curve_before, curve_after, "the curve did not move with the number");

        // ...and the audio thread got the same value.
        assert!(
            app.drain_mixer_commands().iter().any(|c| matches!(
                c,
                MixerCommand::SetFxParam { param, value, .. }
                    if *param == 4 * FxView::CONTROLS + 2 && (*value - 12.0).abs() < 1e-6
            )),
            "the filter was never told",
        );
    }

    /// A control the band type does not use is greyed, and refuses to move.
    /// The two are the same fact: the panel greys what the key handler
    /// refuses, both from the band type's own answer.
    #[test]
    fn a_control_the_band_does_not_use_refuses_to_move() {
        let mut app = eq_app();
        // Band 1 is the high-pass: no gain to turn once it is held.
        press(&mut app, KeyCode::Char('1'));
        let before = params(&app);
        press(&mut app, KeyCode::Enter);
        // Held on the frequency; one row down is the gain.
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.fx.control, 2);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(params(&app), before, "a greyed control moved");
        assert!(
            app.drain_mixer_commands().is_empty(),
            "a greyed control reached the audio thread",
        );
        assert!(
            screen(&app, 120, 40).contains('\u{2014}'),
            "a control that does nothing is not drawn as such",
        );
    }

    /// Frequencies walk the ISO centres, so the readout is always a number an
    /// EQ says out loud.
    #[test]
    fn frequencies_walk_the_iso_centres() {
        let mut app = eq_app();
        press(&mut app, KeyCode::Char('5'));
        assert_eq!(app.nav.clip_view.fx.control, 1, "the panel does not open on the frequency");
        assert_eq!(params(&app)[4 * FxView::CONTROLS + 1], 2500.0);

        // `h`/`l` turn the band's frequency without holding it.
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(params(&app)[4 * FxView::CONTROLS + 1], 2800.0, "not an ISO centre");
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(params(&app)[4 * FxView::CONTROLS + 1], 2500.0);

        // Held on it, a stride is an octave of them.
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, KeyCode::Char('L'));
        assert_eq!(params(&app)[4 * FxView::CONTROLS + 1], 5000.0);
        assert!(screen(&app, 120, 40).contains("5k"), "the readout is not in kilohertz");
    }

    /// The keys are the same at every width: `j`/`k` walk the bands and
    /// `h`/`l` move the band's frequency, whatever the window. They used to
    /// trade places when the window narrowed.
    #[test]
    fn the_keys_are_the_same_at_every_width() {
        for (w, h) in [(160, 45), (80, 24), (60, 16)] {
            let mut app = eq_app();
            let _ = screen(&app, w, h);
            press(&mut app, KeyCode::Char('j'));
            assert_eq!(app.nav.clip_view.fx.band, 1, "j did not walk to the next band at {w}x{h}");
            let freq = params(&app)[FxView::CONTROLS + 1];
            press(&mut app, KeyCode::Char('l'));
            assert!(params(&app)[FxView::CONTROLS + 1] > freq, "l did not raise the frequency at {w}x{h}");
            press(&mut app, KeyCode::Char('k'));
            assert_eq!(app.nav.clip_view.fx.band, 0, "k did not walk back at {w}x{h}");
        }
    }

    /// Esc walks back out: release the control, then leave the panel for the
    /// chain it was opened from.
    #[test]
    fn escape_releases_then_leaves() {
        let mut app = eq_app();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.clip_view.fx.locked);

        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.clip_view.fx.locked);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx, "esc left the panel too");

        press(&mut app, KeyCode::Esc);
        assert!(app.nav.clip_view.fx.slot.is_none());
        assert_eq!(app.nav.clip_view.focus, ClipViewFocus::FxPanel, "not back on the chain");
    }

    /// A held control takes the keys that would otherwise leave.
    #[test]
    fn a_held_control_swallows_tab_and_undo() {
        let mut app = eq_app();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx, "tab left a held control");
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.clip_view.fx.locked, "undo ran from inside a held control");
    }

    /// The band on switch, and the trim at the end of the strip.
    #[test]
    fn the_band_switch_and_the_trim_are_reachable() {
        let mut app = eq_app();
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(params(&app)[FxView::CONTROLS + 5], 1.0);
        // Held, the last of the band's controls is its switch.
        press(&mut app, KeyCode::Enter);
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.clip_view.fx.control, 5);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(params(&app)[FxView::CONTROLS + 5], 0.0, "h did not switch the band off");
        press(&mut app, KeyCode::Esc);

        // Off the end of the eight bands is the output trim, and `l` turns it.
        for _ in 0..8 {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.clip_view.fx.band, FxView::TRIM);
        press(&mut app, KeyCode::Char('l'));
        assert!(params(&app)[phosphor_dsp::fx::eq::PARAM_COUNT - 1] > 0.0, "the trim did not move");
        assert!(screen(&app, 120, 40).contains("trim"));
    }

    /// The selected band's own contribution is drawn on top of the
    /// composite, so a player can see which hump is the one they are turning.
    ///
    /// Read as "the trace is not all one colour" rather than against a named
    /// colour: the palette can be cycled by another test in the same binary
    /// between the render and the read, and what is being asserted is that
    /// the highlight exists, not which amber it is.
    #[test]
    fn the_selected_bands_trace_is_highlighted() {
        let mut app = eq_app();
        press(&mut app, KeyCode::Char('5'));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('j'));
        for _ in 0..4 {
            press_shift(&mut app, KeyCode::Char('L'));
        }
        press(&mut app, KeyCode::Esc);

        // The highlight is a style, not a character, so this reads colours.
        let backend = ratatui::backend::TestBackend::new(120, 40);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal
            .draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, None))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();

        let mut colours: Vec<String> = Vec::new();
        for y in 0..40u16 {
            for x in 0..120u16 {
                let cell = &buffer[(x, y)];
                let braille = cell
                    .symbol()
                    .chars()
                    .next()
                    .is_some_and(|c| ('\u{2801}'..='\u{28FF}').contains(&c));
                if braille {
                    colours.push(format!("{:?}", cell.fg));
                }
            }
        }
        assert!(!colours.is_empty(), "no curve was drawn at all");
        colours.sort();
        colours.dedup();
        assert!(
            colours.len() > 1,
            "the whole curve is one colour \u{2014} the band being turned has no trace of its own",
        );
    }

    /// Every theme, one panel. The curve, the gridlines and the greyed
    /// controls all come from the palette.
    #[test]
    fn the_panel_belongs_to_the_theme() {
        let app = eq_app();
        let first = screen(&app, 120, 40);
        for index in 0..crate::theme::THEME_COUNT {
            crate::theme::set_theme(index);
            assert_eq!(
                screen(&app, 120, 40),
                first,
                "the eq panel drew different characters in theme {}",
                crate::theme::theme_name(),
            );
        }
        crate::theme::set_theme(0);
        for (file, text) in [
            ("ui/fx/mod.rs", include_str!("ui/fx/mod.rs")),
            ("ui/fx/eq.rs", include_str!("ui/fx/eq.rs")),
            ("ui/fx/comp.rs", include_str!("ui/fx/comp.rs")),
            ("ui/fx/delay.rs", include_str!("ui/fx/delay.rs")),
            ("ui/fx/reverb.rs", include_str!("ui/fx/reverb.rs")),
            ("ui/fx/tape.rs", include_str!("ui/fx/tape.rs")),
            ("ui/fx/vintage.rs", include_str!("ui/fx/vintage.rs")),
            ("ui/device/face.rs", include_str!("ui/device/face.rs")),
            ("ui/device/inst.rs", include_str!("ui/device/inst.rs")),
            ("ui/device/chain.rs", include_str!("ui/device/chain.rs")),
            ("ui/device/fm.rs", include_str!("ui/device/fm.rs")),
        ] {
            let code = text.split("#[cfg(test)]").next().unwrap_or(text);
            assert!(!code.contains("Color::Rgb"), "{file} names a colour instead of asking the theme for one");
        }
    }


    // ── The reverb panel ──

    /// The panel draws what it is: the algorithm, the twelve controls, and
    /// the readout line that always survives.
    #[test]
    fn the_reverb_panel_lists_its_controls() {
        let app = reverb_app();
        let text = screen(&app, 120, 40);
        assert!(text.contains("rvb"), "the panel does not name itself:\n{text}");
        assert!(text.contains("plate"), "the algorithm is not on the panel:\n{text}");
        for name in [
            "alg", "predly", "decay", "size", "damp", "locut", "early", "diff", "mrate",
            "mdepth", "width", "mix",
        ] {
            assert!(text.contains(name), "the {name} control is not drawn:\n{text}");
        }
        // The values, in the units a person reads them in.
        assert!(text.contains("20 ms"), "the predelay does not read in milliseconds");
        assert!(text.contains("1.8 s"), "the decay does not read in seconds");
        assert!(text.contains("25%"), "the mix does not read as a percentage");
        assert!(text.contains("6k Hz"), "the damping does not read in hertz:\n{text}");
        assert!(text.contains("j/k picks"), "the hint bar is missing:\n{text}");
    }

    /// **The readout moves when the knob does.** `j`/`k` picks a control and
    /// `h`/`l` turns it, both on the screen and in the signal path.
    #[test]
    fn turning_the_decay_moves_the_readout_and_the_signal_path() {
        let mut app = reverb_app();
        // Down two, to `decay`.
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.fx.band, 2);
        assert!(screen(&app, 120, 40).contains("1.8 s"));

        let _ = app.drain_mixer_commands();
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('l'));
        }
        let decay = app.nav.current_track().unwrap().fx_chain[0].params[2];
        assert!(decay > 2.3 && decay < 2.6, "four fine presses gave {decay} s");
        assert!(
            screen(&app, 120, 40).contains("2.4 s"),
            "the readout did not follow the knob:\n{}",
            screen(&app, 120, 40)
        );
        assert!(
            app.drain_mixer_commands()
                .iter()
                .any(|c| matches!(c, MixerCommand::SetFxParam { param: 2, .. })),
            "the audio thread was never told about the decay"
        );

        // A shifted press is a bigger one, in the same direction.
        press_shift(&mut app, KeyCode::Char('L'));
        let coarse = app.nav.current_track().unwrap().fx_chain[0].params[2];
        assert!(coarse > decay * 1.4, "H/L did not stride: {decay} -> {coarse}");
    }

    /// Enter holds the control and `j`/`k` stop moving; escape lets go.
    #[test]
    fn holding_a_reverb_control_pins_the_cursor() {
        let mut app = reverb_app();
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.fx.band, 1);

        press(&mut app, KeyCode::Enter);
        assert!(app.nav.clip_view.fx.locked);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.fx.band, 1, "j moved the cursor while held");
        // ...and h/l still adjusts, which is the fader's contract.
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[1], 21.0);

        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.clip_view.fx.locked, "escape did not let go");
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx, "escape closed the panel too");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::InstConfig, "escape did not close it");
    }

    /// **A control that does nothing on this algorithm is greyed, and the
    /// keys refuse to move it.** The spring's input stage is its dispersion
    /// chain, so there are no diffuser coefficients for `diff` to scale.
    #[test]
    fn a_control_the_algorithm_does_not_use_is_refused() {
        let mut app = reverb_app();
        // Walk the algorithm to the spring.
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[0], 3.0);
        assert!(screen(&app, 120, 40).contains("spring"));

        // Down to `diff`, and it will not move.
        for _ in 0..7 {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.clip_view.fx.band, 7);
        let before = app.nav.current_track().unwrap().fx_chain[0].params[7];
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(
            app.nav.current_track().unwrap().fx_chain[0].params[7],
            before,
            "a control the spring does not use was moved anyway"
        );
        let status = app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("no diff control"), "the panel said {status:?}");
        assert!(
            screen(&app, 120, 40).contains("no effect on the spring"),
            "the panel does not say the control is inert"
        );
    }

    /// **Choosing a hall brings its early reflections with it — once.**
    ///
    /// A bare eight-line hall says nothing at all for 125 ms, so it needs an
    /// early-reflection section where a plate needs none. The algorithm knob
    /// moves the `early` control to the incoming algorithm's suggestion, on
    /// screen, in the same keystroke — and stops doing so the moment a player
    /// has set `early` themselves.
    #[test]
    fn the_algorithm_selector_brings_the_early_reflections_it_needs() {
        let mut app = reverb_app();
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[6], 0.0);

        // Plate -> room.
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[0], 1.0);
        assert_eq!(
            app.nav.current_track().unwrap().fx_chain[0].params[6], 50.0,
            "the room arrived with no early reflections"
        );

        // A player who sets it themselves owns it from then on.
        for _ in 0..6 {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.clip_view.fx.band, 6);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[6], 51.0);
        for _ in 0..6 {
            press(&mut app, KeyCode::Char('k'));
        }
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[0], 0.0);
        assert_eq!(
            app.nav.current_track().unwrap().fx_chain[0].params[6], 51.0,
            "going back to the plate overwrote the level the player set"
        );
    }

    /// The panel survives an eighty-column terminal: the columns collapse to
    /// one and the readout and the hint bar stay.
    #[test]
    fn the_reverb_panel_survives_a_narrow_terminal() {
        let app = reverb_app();
        let text = screen(&app, 80, 24);
        assert!(text.contains("rvb"), "the panel lost its name:\n{text}");
        assert!(text.contains("decay"), "the panel lost its controls:\n{text}");
        assert!(text.contains("1.8 s"), "the panel lost its numbers:\n{text}");
    }

    /// Every control can be reached and read, at every algorithm — which is
    /// the test that a control added to the reverb cannot be invisible.
    #[test]
    fn every_reverb_control_can_be_seen_at_every_algorithm() {
        for algorithm in 0..4 {
            let mut app = reverb_app();
            for _ in 0..algorithm {
                press(&mut app, KeyCode::Char('l'));
            }
            for control in 0..phosphor_dsp::fx::reverb::PARAM_COUNT {
                while app.nav.clip_view.fx.band < control {
                    press(&mut app, KeyCode::Char('j'));
                }
                assert_eq!(app.nav.clip_view.fx.band, control);
                let name = phosphor_dsp::fx::reverb::param_name(control);
                let text = screen(&app, 120, 40);
                assert!(
                    text.contains(name),
                    "algorithm {algorithm}: control {name} is not on the screen"
                );
            }
            // ...and the cursor stops at the end rather than running off it.
            for _ in 0..4 {
                press(&mut app, KeyCode::Char('j'));
            }
            assert_eq!(
                app.nav.clip_view.fx.band,
                phosphor_dsp::fx::reverb::PARAM_COUNT - 1
            );
        }
    }

    /// The bus row is named after what is in it. Send A ships with the plate,
    /// so it reads `rvb` before anyone touches anything; an emptied bus goes
    /// back to its letter; and whatever ends up first in the chain is what
    /// the strip says, because "the reverb" is what a player calls that bus.
    #[test]
    fn a_bus_is_labelled_by_its_first_effect() {
        let mut app = chain_app();
        assert!(
            screen(&app, 120, 40).contains("rvb"),
            "Send A did not ship with the plate"
        );

        let index = app.nav.tracks.iter().position(|t| t.return_slot().is_some()).unwrap();
        app.nav.tracks[index].fx_chain.clear();
        assert!(screen(&app, 120, 40).contains("ret a"), "an empty return lost its label");

        app.nav.track_cursor = index;
        app.nav.add_fx(FxType::Eq);
        let text = screen(&app, 120, 40);
        assert!(text.contains("eq"), "the bus is not named after its effect:\n{text}");
    }

    /// The panel is a tab while it is open, and stops being one when it is
    /// not: a tab for a panel with no effect behind it shows nothing.
    #[test]
    fn the_panel_is_a_tab_only_while_it_is_open() {
        let app = chain_app();
        assert!(!screen(&app, 120, 40).contains("[fx]"), "a tab with nothing behind it");

        let mut app = eq_app();
        assert!(screen(&app, 120, 40).contains("[fx]"), "the open panel is not a tab");
        press(&mut app, KeyCode::Esc);
        assert!(!screen(&app, 120, 40).contains("[fx]"), "the tab outlived the panel");
    }

    // ── The strip ──

    /// Pan and the two sends are cells on the track row, they lock like the
    /// fader, and they reach the audio thread.
    #[test]
    fn pan_and_sends_are_reachable_from_the_strip() {
        let mut app = chain_app();
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Pan;
        let _ = app.drain_mixer_commands();

        press(&mut app, KeyCode::Enter);
        assert!(app.nav.element_locked, "pan did not lock");
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert!(app.nav.current_track().unwrap().pan > 0.0);
        assert!(app.live_status().unwrap_or_default().starts_with("pan: R"));
        assert!(
            app.drain_mixer_commands()
                .iter()
                .any(|c| matches!(c, MixerCommand::SetPan { .. })),
            "the mixer was not told about the pan",
        );

        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('l')); // → send A
        assert_eq!(app.nav.track_element, TrackElement::SendA);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('l'));
        assert!(
            app.nav.current_track().unwrap().send(ReturnSlot::at(0)) > 0.0,
            "the send did not open",
        );
        assert!(
            app.drain_mixer_commands()
                .iter()
                .any(|c| matches!(c, MixerCommand::SetSends { gains, .. } if gains[0] > 0.0)),
            "the mixer was not told about the send",
        );

        // ...and all three read on the row.
        let text = screen(&app, 120, 40);
        assert!(text.contains('R'), "the pan does not read on the strip:\n{text}");
    }

    /// The safety limiter's reduction reaches the top bar, and stays off it
    /// while there is nothing to report.
    ///
    /// **Through the shared widget**, in its compact width: the master's
    /// reduction and a track compressor's are the same quantity, and they are
    /// now the same picture of it. The number used to be spelled out here by
    /// hand and had no bar at all.
    #[test]
    fn the_limiter_readout_is_the_real_meter() {
        let app = chain_app();
        assert!(!screen(&app, 120, 40).contains("lim"), "an idle limiter is on the screen");

        // What the audio thread publishes is what the bar shows. Published
        // through the ballistics the audio thread runs, rather than poked in
        // behind them, so the number on the bar is one the mixer could
        // actually produce.
        let mut ballistics = phosphor_core::fx::GrBallistics::new();
        ballistics.publish(&app.nav.limiter_gr, 0.676, 512, 48_000.0);
        let (shown, held) = app.nav.limiter_gr.get();
        assert!(shown < -3.0 && shown > -3.8, "the meter read {shown}");

        let text = screen(&app, 120, 40);
        let width = crate::ui::meters::GR_COMPACT_WIDTH;
        let wanted = format!(
            "lim \u{2595}{}\u{258F} {} dB",
            crate::ui::meters::gr_bar_text(shown, held, width),
            crate::ui::meters::gr_readout(shown),
        );
        assert!(
            text.contains(&wanted),
            "the top bar does not draw the shared meter ({wanted}):\n{text}",
        );
        // ...and the bar really is a bar: three and a half decibels is a
        // quarter of the compact width lit.
        assert_eq!(crate::ui::meters::gr_cells(shown, width), 3);
    }


    // ── The delay panel ──

    /// The panel draws what it is: the mode, the routing, the sixteen
    /// controls, and the readout line that always survives.
    #[test]
    fn the_delay_panel_lists_its_controls() {
        let app = delay_app();
        let text = screen(&app, 120, 40);
        assert!(text.contains("dly"), "the panel does not name itself:\n{text}");
        assert!(text.contains("digital"), "the mode is not on the panel:\n{text}");
        assert!(text.contains("stereo"), "the routing is not on the panel:\n{text}");
        for name in [
            "mode", "route", "sync", "div", "time", "offset", "tmode", "fb", "freeze", "locut",
            "hicut", "duck", "width", "heads", "wander", "mix",
        ] {
            assert!(text.contains(name), "the {name} control is not drawn:\n{text}");
        }
        // The house defaults, in the units a person reads them in.
        assert!(text.contains("1/8D"), "the division does not read as a division:\n{text}");
        assert!(text.contains("200 Hz"), "the loop low cut is not shown:\n{text}");
        assert!(text.contains("6k Hz"), "the loop high cut is not shown:\n{text}");
        assert!(text.contains("22%"), "the insert wet/dry is not 22%:\n{text}");
        assert!(text.contains("j/k picks"), "the hint bar is missing:\n{text}");
        // At 120 bpm a dotted eighth is 375 ms, and the panel says so rather
        // than making the player do the arithmetic.
        assert!(text.contains("375"), "the panel does not say what the division is worth:\n{text}");
        // The derived repeat count sits next to the feedback.
        assert!(text.contains("rpts"), "the repeat count is not shown:\n{text}");
    }

    /// **The readout moves when the knob does**, on the screen and in the
    /// signal path.
    #[test]
    fn turning_the_delay_division_moves_the_readout_and_the_signal_path() {
        let mut app = delay_app();
        to_delay_control(&mut app, 3);
        assert!(screen(&app, 120, 40).contains("1/8D"));

        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[3], 8.0);
        let text = screen(&app, 120, 40);
        assert!(text.contains("1/4T"), "the readout did not follow the knob:\n{text}");
        assert!(
            app.drain_mixer_commands()
                .iter()
                .any(|c| matches!(c, MixerCommand::SetFxParam { param: 3, .. })),
            "the audio thread was never told about the division"
        );

        // Feedback past unity is drawn as what it is.
        to_delay_control(&mut app, 7);
        for _ in 0..8 {
            press_shift(&mut app, KeyCode::Char('L'));
        }
        let fb = app.nav.current_track().unwrap().fx_chain[0].params[7];
        assert!(fb > 100.0, "eight strides did not get past unity: {fb}");
        assert!(
            screen(&app, 120, 40).contains("sings"),
            "a self-oscillating feedback setting does not say so"
        );
    }

    /// **A control the mode does not use is greyed, and the keys refuse to
    /// move it.** The heads belong to the tape and the wander to the bucket
    /// brigade, and neither belongs to a digital delay.
    #[test]
    fn a_delay_control_the_mode_does_not_use_is_refused() {
        let mut app = delay_app();
        // `heads`, in digital mode.
        to_delay_control(&mut app, 13);
        let before = app.nav.current_track().unwrap().fx_chain[0].params[13];
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(
            app.nav.current_track().unwrap().fx_chain[0].params[13], before,
            "the heads moved on a digital delay"
        );
        let status = app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("only the tape"), "the panel said {status:?}");
        assert!(
            screen(&app, 120, 40).contains("only the tape"),
            "the panel does not say the control is inert"
        );

        // In tape mode it moves.
        to_delay_control(&mut app, 0);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[0], 2.0);
        assert!(screen(&app, 120, 40).contains("tape"));
        to_delay_control(&mut app, 13);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[13], 1.0);

        // ...and `wander` is the other way round: live on the bbd only.
        to_delay_control(&mut app, 14);
        let before = app.nav.current_track().unwrap().fx_chain[0].params[14];
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(
            app.nav.current_track().unwrap().fx_chain[0].params[14], before,
            "the wander moved on a tape delay"
        );
        assert!(app.live_status().unwrap_or_default().contains("only the bbd"));
        to_delay_control(&mut app, 0);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[0], 1.0);
        to_delay_control(&mut app, 14);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[14], before - 1.0);
    }

    /// **The two halves of the clock grey each other out**, and switching
    /// between them carries the time over rather than jumping to a hidden
    /// value the player cannot see.
    #[test]
    fn the_sync_switch_greys_the_other_clock_and_carries_the_time_over() {
        let mut app = delay_app();
        // Synced: the free time will not move.
        to_delay_control(&mut app, 4);
        let before = app.nav.current_track().unwrap().fx_chain[0].params[4];
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[4], before);
        assert!(app.live_status().unwrap_or_default().contains("following the tempo"));

        // Turn sync off: the time carries over from the division that was in
        // force — a dotted eighth at 120 bpm, which is 375 ms.
        to_delay_control(&mut app, 2);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[2], 0.0);
        let carried = app.nav.current_track().unwrap().fx_chain[0].params[4];
        assert!((carried - 375.0).abs() < 1.0, "the time did not carry over: {carried} ms");
        let status = app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("carried over"), "the switch said {status:?}");

        // Now the free time moves and the division does not.
        to_delay_control(&mut app, 4);
        press_shift(&mut app, KeyCode::Char('L'));
        let longer = app.nav.current_track().unwrap().fx_chain[0].params[4];
        assert!(longer > carried * 1.1, "a stride did not lengthen the time: {longer}");
        to_delay_control(&mut app, 3);
        let division = app.nav.current_track().unwrap().fx_chain[0].params[3];
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[3], division);
        assert!(app.live_status().unwrap_or_default().contains("free-running"));

        // And back: the division nearest what was dialled in.
        to_delay_control(&mut app, 2);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[2], 1.0);
        let landed = app.nav.current_track().unwrap().fx_chain[0].params[3] as usize;
        let (seconds, _) = phosphor_dsp::fx::delay::synced_seconds(landed, 120.0);
        assert!(
            (seconds * 1000.0 / f64::from(longer)).ln().abs() < 0.2,
            "{} ms landed on {} ({:.0} ms)",
            longer,
            phosphor_dsp::fx::delay::SYNC_LABELS[landed],
            seconds * 1000.0
        );
        assert!(app.live_status().unwrap_or_default().contains("synced"));
    }

    /// **The clamp is announced.** A whole note at 40 BPM is six seconds, the
    /// line is five, and the panel says which half of it is playing.
    #[test]
    fn a_clamped_division_says_so_on_the_panel() {
        let mut app = delay_app();
        app.nav.tempo_bpm = 40.0;
        to_delay_control(&mut app, 3);
        // Walk to the whole note, the last entry in the list.
        for _ in 0..16 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[3], 15.0);
        let text = screen(&app, 120, 40);
        assert!(text.contains("clamped"), "a folded division does not say so:\n{text}");
        assert!(text.contains("3.00 s"), "the panel does not say what it folded to:\n{text}");

        // At a tempo where it fits, it says nothing of the kind.
        app.nav.tempo_bpm = 120.0;
        let text = screen(&app, 120, 40);
        assert!(!text.contains("clamped"), "a division that fits was called clamped:\n{text}");
        assert!(text.contains("2.00 s"), "the whole note does not read as two seconds:\n{text}");
    }

    /// Enter holds the control and `j`/`k` stop moving; escape lets go, then
    /// closes.
    #[test]
    fn holding_a_delay_control_pins_the_cursor() {
        let mut app = delay_app();
        to_delay_control(&mut app, 7);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.clip_view.fx.locked);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.fx.band, 7, "j moved the cursor while held");
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params[7], 31.0);

        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.clip_view.fx.locked, "escape did not let go");
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx, "escape closed the panel too");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::InstConfig, "escape did not close it");
    }

    /// The panel survives an eighty-column terminal: the columns collapse to
    /// one, the list scrolls under the cursor, and the readout and the hint
    /// bar stay.
    #[test]
    fn the_delay_panel_survives_a_narrow_terminal() {
        let mut app = delay_app();
        let text = screen(&app, 80, 24);
        assert!(text.contains("dly"), "the panel lost its name:\n{text}");
        assert!(text.contains("mode"), "the panel lost its controls:\n{text}");
        assert!(text.contains("1/8D"), "the panel lost its numbers:\n{text}");
        assert!(text.contains("j/k picks"), "the panel lost its hint bar:\n{text}");

        // A control past the bottom of a short list is reached by walking to
        // it: the rows scroll under the cursor rather than being cut off.
        to_delay_control(&mut app, 7);
        let text = screen(&app, 80, 24);
        assert!(text.contains("fb"), "the cursor walked off the drawn list:\n{text}");
        assert!(text.contains("30%"), "the feedback does not read as a percentage:\n{text}");
    }

    /// Every control can be reached and read, in every mode — which is the
    /// test that a control added to the delay cannot be invisible.
    #[test]
    fn every_delay_control_can_be_seen_in_every_mode() {
        for mode in 0..3 {
            let mut app = delay_app();
            to_delay_control(&mut app, 0);
            for _ in 0..mode {
                press(&mut app, KeyCode::Char('l'));
            }
            for control in 0..phosphor_dsp::fx::delay::PARAM_COUNT {
                to_delay_control(&mut app, control);
                let name = phosphor_dsp::fx::delay::param_name(control);
                let text = screen(&app, 120, 40);
                assert!(text.contains(name), "mode {mode}: control {name} is not on the screen");
            }
            // ...and the cursor stops at the end rather than running off it.
            for _ in 0..4 {
                press(&mut app, KeyCode::Char('j'));
            }
            assert_eq!(
                app.nav.clip_view.fx.band,
                phosphor_dsp::fx::delay::PARAM_COUNT - 1
            );
        }
    }

    // ── The compressor's panel ──

    /// A track with a compressor in it, the panel open on it, and a second
    /// track for the key selector to point at.
    fn comp_app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false);
        app.create_instrument_track(InstrumentType::Juno60);
        app.create_instrument_track(InstrumentType::Juno60);
        app.nav.tracks[0].name = "Kick".to_string();
        app.nav.track_cursor = 1;
        let outcome = app.nav.add_fx(FxType::Compressor);
        app.apply_fx_add(outcome);
        on_panels(&mut app);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
        app
    }

    /// The cursor walked to a named row, in the order the panel lists its
    /// rows — the sidechain's together at the end, its filter last.
    fn to_comp_row(app: &mut App, row: usize) {
        use crate::ui::fx::COMP_LIST_ORDER;
        let place = COMP_LIST_ORDER.place(row);
        while COMP_LIST_ORDER.place(app.nav.clip_view.fx.band) < place {
            press(app, KeyCode::Char('j'));
        }
        while COMP_LIST_ORDER.place(app.nav.clip_view.fx.band) > place {
            press(app, KeyCode::Char('k'));
        }
        assert_eq!(app.nav.clip_view.fx.band, row);
    }

    /// **Every row can be reached and every row can be read.**
    #[test]
    fn every_compressor_row_can_be_seen() {
        use crate::ui::fx::{comp_row_name, COMP_ROWS};
        let mut app = comp_app();
        for row in 0..COMP_ROWS {
            to_comp_row(&mut app, row);
            let text = screen(&app, 140, 44);
            assert!(
                text.contains(comp_row_name(row)),
                "row {} is not on the screen:\n{text}",
                comp_row_name(row)
            );
        }
        // ...and the cursor stops at the end rather than running off it: the
        // last row listed, the sidechain's filter.
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.clip_view.fx.band, crate::ui::fx::COMP_LIST_ORDER.row(COMP_ROWS - 1));
    }

    /// **The ratio turns in slope and strides between printed ratios.**
    #[test]
    fn the_ratio_turns_in_slope_and_strides_between_printed_ratios() {
        use phosphor_dsp::fx::compressor::{percent_to_ratio, PARAM_RATIO};
        let mut app = comp_app();
        to_comp_row(&mut app, PARAM_RATIO);

        // A stride lands on the next number a manual would print.
        press_shift(&mut app, KeyCode::Char('L'));
        assert!((percent_to_ratio(params(&app)[PARAM_RATIO]) - 4.0).abs() < 0.01);
        press_shift(&mut app, KeyCode::Char('L'));
        assert!((percent_to_ratio(params(&app)[PARAM_RATIO]) - 5.0).abs() < 0.01);
        press_shift(&mut app, KeyCode::Char('H'));
        assert!((percent_to_ratio(params(&app)[PARAM_RATIO]) - 4.0).abs() < 0.01);

        // The two ends are exact, and reachable.
        for _ in 0..12 {
            press_shift(&mut app, KeyCode::Char('L'));
        }
        assert_eq!(params(&app)[PARAM_RATIO], 100.0, "the top of the travel is not a limiter");
        assert!(percent_to_ratio(params(&app)[PARAM_RATIO]).is_infinite());
        assert!(screen(&app, 140, 44).contains("\u{221e}:1"));
        for _ in 0..12 {
            press_shift(&mut app, KeyCode::Char('H'));
        }
        assert_eq!(params(&app)[PARAM_RATIO], 0.0, "the bottom of the travel is not 1:1");

        // A fine press is one point of slope, which is linear in effect.
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(params(&app)[PARAM_RATIO], 1.0);
    }

    /// **Turning a greyed control takes it back.**
    ///
    /// The two automatics on this panel grey the knob they have taken over,
    /// and reaching for it hands it back rather than refusing — seeded with
    /// the value the automatic was already producing, so the level does not
    /// jump.
    #[test]
    fn turning_an_automatics_knob_takes_it_back() {
        use phosphor_dsp::fx::compressor::{
            uses, PARAM_AUTO_MAKEUP, PARAM_AUTO_RELEASE, PARAM_MAKEUP_DB, PARAM_RELEASE_MS,
        };
        let mut app = comp_app();

        // The makeup ships greyed, because the automatic ships on.
        assert!(!uses(&params(&app), PARAM_MAKEUP_DB));
        to_comp_row(&mut app, PARAM_MAKEUP_DB);
        press(&mut app, KeyCode::Char('l'));
        let after = params(&app);
        assert_eq!(after[PARAM_AUTO_MAKEUP], 0.0, "the automatic did not let go");
        // −18 dB at 3:1 is +6.0 dB, which is what the automatic was producing.
        assert!(
            (after[PARAM_MAKEUP_DB] - 6.0).abs() < 0.05,
            "the knob was seeded with {} rather than what the automatic had",
            after[PARAM_MAKEUP_DB]
        );
        assert!(uses(&after, PARAM_MAKEUP_DB), "the knob is still greyed");
        // ...and now it turns.
        press(&mut app, KeyCode::Char('l'));
        assert!(params(&app)[PARAM_MAKEUP_DB] > after[PARAM_MAKEUP_DB]);

        // The same for the release, whose automatic has to be switched on
        // first because it ships off.
        to_comp_row(&mut app, PARAM_AUTO_RELEASE);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(params(&app)[PARAM_AUTO_RELEASE], 1.0);
        assert!(!uses(&params(&app), PARAM_RELEASE_MS));
        to_comp_row(&mut app, PARAM_RELEASE_MS);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(params(&app)[PARAM_AUTO_RELEASE], 0.0, "the automatic release did not let go");
        assert!(uses(&params(&app), PARAM_RELEASE_MS));
    }

    /// **The character knob writes all twelve controls**, because a macro
    /// that only moved its own selector would be a selector that lies.
    #[test]
    fn the_character_knob_recalls_a_whole_parameter_set() {
        use phosphor_dsp::fx::compressor::{
            character_params, matches_character, PARAM_CHARACTER, PARAM_COUNT,
        };
        let mut app = comp_app();
        to_comp_row(&mut app, PARAM_CHARACTER);
        assert!(matches_character(&params(&app)), "the factory setting is not character zero");

        press(&mut app, KeyCode::Char('l'));
        let after = params(&app);
        assert_eq!(after[PARAM_CHARACTER], 1.0);
        assert_eq!(after.len(), PARAM_COUNT);
        assert_eq!(after, character_params(1).to_vec(), "the whole set did not arrive");
        assert!(matches_character(&after));
        assert!(screen(&app, 140, 44).contains("bus glue"));

        // ...and the audio thread was told about every one of them.
        let commands = app.drain_mixer_commands();
        let written: Vec<usize> = commands
            .iter()
            .filter_map(|c| match c {
                MixerCommand::SetFxParam { param, .. } => Some(*param),
                _ => None,
            })
            .collect();
        for control in 0..PARAM_COUNT {
            assert!(written.contains(&control), "control {control} never reached the mixer");
        }

        // Touching a control makes the selector stop claiming to be that
        // character, which is the whole of the honesty measure.
        to_comp_row(&mut app, phosphor_dsp::fx::compressor::PARAM_THRESHOLD_DB);
        press(&mut app, KeyCode::Char('l'));
        assert!(!matches_character(&params(&app)));
        assert!(screen(&app, 140, 44).contains("edited"));
    }

    /// **The detector high-pass has an `off` one press below its travel**, and
    /// comes back on from it.
    #[test]
    fn the_detector_highpass_switches_off_at_the_bottom_of_its_travel() {
        use phosphor_dsp::fx::compressor::{PARAM_SC_HPF_HZ, SC_HPF_MAX_HZ, SC_HPF_MIN_HZ};
        let mut app = comp_app();
        to_comp_row(&mut app, PARAM_SC_HPF_HZ);
        assert_eq!(params(&app)[PARAM_SC_HPF_HZ], 0.0, "the filter does not ship off");
        assert!(screen(&app, 140, 44).contains("off"));

        press(&mut app, KeyCode::Char('l'));
        assert_eq!(params(&app)[PARAM_SC_HPF_HZ], SC_HPF_MIN_HZ, "one press up is 20 Hz");
        for _ in 0..60 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(params(&app)[PARAM_SC_HPF_HZ], SC_HPF_MAX_HZ, "the top is SSL's 300 Hz");
        for _ in 0..60 {
            press(&mut app, KeyCode::Char('h'));
        }
        assert_eq!(params(&app)[PARAM_SC_HPF_HZ], 0.0, "it could not be switched off again");
    }

    /// **The key selector walks the track list**, internal first, and stores
    /// the track's identity rather than its position.
    #[test]
    fn the_key_selector_walks_the_track_list() {
        use crate::ui::fx::{comp_key_label, COMP_ROW_KEY};
        let mut app = comp_app();
        to_comp_row(&mut app, COMP_ROW_KEY);
        assert_eq!(comp_key_label(&app.nav), "off");

        // The key is the compressor's own, on its slot.
        let key_of = |app: &App| app.nav.current_track().unwrap().fx_chain[0].key.source;
        press(&mut app, KeyCode::Char('l'));
        let source = app.nav.tracks[0].mixer_id;
        assert_eq!(key_of(&app), source);
        assert_eq!(comp_key_label(&app.nav), "Kick");
        assert!(screen(&app, 140, 44).contains("Kick"));

        // The audio thread was told, by identity.
        let commands = app.drain_mixer_commands();
        assert!(
            commands.iter().any(|c| matches!(
                c,
                MixerCommand::SetKeySource { source: Some(id), .. } if Some(*id) == source
            )),
            "the key never reached the audio thread"
        );

        // The end of the list is the end of the list: there is one other
        // track, and a track cannot key off itself.
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(key_of(&app), source);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(key_of(&app), None);
        assert_eq!(comp_key_label(&app.nav), "off");
    }

    /// **Key listen arms from the panel, and leaving the panel disarms it.**
    ///
    /// Three behaviours, and the third is the one that matters: there is one
    /// rule — the compressor that armed it has to still be open — and every
    /// way out of the panel is covered by it.
    #[test]
    fn key_listen_arms_from_the_panel_and_leaves_with_it() {
        use crate::ui::fx::COMP_ROW_KEY_LISTEN;
        let mut app = comp_app();
        // The compressor's slot is what is listened to.
        let here = app.nav.current_track().unwrap().mixer_id.map(|track| phosphor_core::fx::KeyListen { track, slot: 0 });
        to_comp_row(&mut app, COMP_ROW_KEY_LISTEN);
        assert_eq!(app.nav.key_listen, None);

        // `enter` is the switch on this row rather than the hold: holding a
        // two-position control so that h/l can turn it is a keystroke spent
        // on nothing.
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.key_listen, here);
        assert!(!app.nav.clip_view.fx.locked, "the switch row locked instead of switching");
        assert!(app.nav.is_key_listening(app.nav.track_cursor));
        let text = screen(&app, 140, 44);
        assert!(text.contains("KEY LISTEN"), "the status bar does not warn:\n{text}");
        assert!(
            text.contains("playing its sidechain key"),
            "the status bar does not say which track:\n{text}"
        );

        // The audio thread was told.
        assert!(
            app.drain_mixer_commands()
                .iter()
                .any(|c| matches!(c, MixerCommand::SetKeyListen { listen } if *listen == here)),
            "the key listen never reached the audio thread"
        );

        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.key_listen, None, "the switch does not switch back");

        // Armed again, then out of the panel: the rule runs every frame.
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.key_listen, here);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.key_listen, None, "leaving the panel left it armed");

        // ...and the frame-by-frame rule catches the ways out that are not a
        // keystroke on this panel at all.
        app.nav.clip_view.fx.open(0);
        app.set_key_listen(here);
        assert_eq!(app.nav.key_listen, here);
        app.nav.track_cursor = 0;
        app.enforce_key_listen();
        assert_eq!(app.nav.key_listen, None, "switching tracks left it armed");
    }

    /// **The hint bar says what this panel's keys do**, which is not what the
    /// EQ's grid does with the same ones.
    #[test]
    fn the_compressor_panel_has_its_own_hints() {
        let mut app = comp_app();
        // The message that opening the panel put up takes the bar for a few
        // seconds; what is under test is what is underneath it.
        app.status_message = None;
        let text = screen(&app, 140, 44);
        assert!(text.contains("jk"), "no hints at all:\n{text}");
        assert!(text.contains("knob"), "the hints are the EQ's, which say `band`:\n{text}");
        assert!(text.contains("adjust"), "{text}");
        assert!(!text.contains("band"), "the EQ's hints are on a compressor:\n{text}");
    }
}
