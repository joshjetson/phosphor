//! Device faces and the grouped instrument panel, driven the way a player
//! drives them: keys in through `handle_event`, the screen read back.

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use phosphor_app::device::FaceDevice;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{ClipTab, ClipViewFocus, FxPanelTab, FxType, FxView, InstrumentType, Pane};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false)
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
        let status = app.live_status();
        terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, status)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn braille(text: &str) -> usize {
        text.chars().filter(|c| ('\u{2801}'..='\u{28FF}').contains(c)).count()
    }

    /// A track playing `instrument`, its `[inst]` tab in front with the keys.
    fn inst_app(instrument: InstrumentType) -> App {
        let mut app = app();
        app.create_instrument_track(instrument);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = 0;
        let _ = app.drain_mixer_commands();
        app
    }

    /// A Juno track with `effects` in its chain, the first one open.
    fn fx_app(effects: &[FxType]) -> App {
        let mut app = inst_app(InstrumentType::Juno60);
        for &fx in effects {
            let outcome = app.nav.add_fx(fx);
            app.apply_fx_add(outcome);
        }
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
        let _ = app.drain_mixer_commands();
        app
    }

    fn params(app: &App) -> Vec<f32> {
        app.nav.current_track().unwrap().synth_params.clone()
    }

    fn fx_params(app: &App, slot: usize) -> Vec<f32> {
        app.nav.current_track().unwrap().fx_chain[slot].params.clone()
    }

    // ── Faces ──

    /// Every device with a face opens on it, draws a picture and a page of
    /// knobs, and names its mode — at the biggest size, the smallest, and
    /// sizes in between that are neither, in every theme.
    #[test]
    fn every_face_draws_at_every_size_in_every_theme() {
        let instruments = [
            InstrumentType::Synth,
            InstrumentType::Juno60,
            InstrumentType::Jupiter8,
            InstrumentType::Odyssey,
            InstrumentType::LittlePhatty,
            InstrumentType::Prophet6,
            InstrumentType::Teo5,
            InstrumentType::DX7,
        ];
        let mut apps: Vec<App> = instruments.iter().map(|&i| inst_app(i)).collect();
        for fx in [FxType::Eq, FxType::Compressor, FxType::Reverb, FxType::Delay] {
            apps.push(fx_app(&[fx]));
        }
        for app in &apps {
            assert!(app.nav.face_here().is_some(), "{:?} did not open on its face", app.nav.face_device_here());
        }
        for theme in 0..crate::theme::THEME_COUNT {
            crate::theme::set_theme(theme);
            for app in &apps {
                for (w, h) in [(160, 45), (60, 16), (200, 60), (61, 17), (97, 23), (73, 31)] {
                    let text = screen(app, w, h);
                    assert!(text.contains("-- FACE --"), "{:?} at {w}x{h} does not name its mode:\n{text}", app.nav.face_device_here());
                }
                let big = screen(app, 160, 45);
                assert!(braille(&big) > 20, "{:?} drew no picture at 160x45:\n{big}", app.nav.face_device_here());
            }
        }
        crate::theme::set_theme(0);
    }

    /// On a face `h`/`l` pick the knob and `j`/`k` turn it; the turn reaches
    /// the audio thread and undoes.
    #[test]
    fn a_face_turns_with_j_and_k() {
        use phosphor_dsp::juno::{P_CUTOFF, P_RESO};
        let mut app = inst_app(InstrumentType::Juno60);
        app.nav.clip_view.synth_param_cursor = P_CUTOFF;
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.clip_view.synth_param_cursor, P_RESO, "l did not pick the next knob");
        let before = params(&app)[P_RESO];
        press(&mut app, KeyCode::Char('k'));
        assert!(params(&app)[P_RESO] > before, "k did not turn the knob up");
        assert!(
            app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetParameter { param_index, .. } if *param_index == P_RESO)),
            "the audio thread was never told",
        );
        press(&mut app, KeyCode::Char('K'));
        let strode = params(&app)[P_RESO];
        assert!(strode - before > 0.2, "K was not a stride: {before} → {strode}");
        press(&mut app, KeyCode::Char('j'));
        assert!(params(&app)[P_RESO] < strode, "j did not turn it down");
        press(&mut app, KeyCode::Char('u'));
        assert!((params(&app)[P_RESO] - before).abs() < 1e-6, "one u did not take the sweep back");
    }

    /// `[`/`]` turn the page: the cursor lands on the next section's first
    /// knob, and the page row says which page it is.
    #[test]
    fn brackets_turn_the_page() {
        let mut app = inst_app(InstrumentType::Juno60);
        let sections = phosphor_app::device::sections::sections(InstrumentType::Juno60);
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(app.nav.clip_view.synth_param_cursor, sections[1].start);
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(app.nav.clip_view.synth_param_cursor, sections[2].start);
        let text = screen(&app, 160, 45);
        assert!(text.contains(" DCO "), "the page row does not show the page:\n{text}");
        press(&mut app, KeyCode::Char('['));
        assert_eq!(app.nav.clip_view.synth_param_cursor, sections[1].start);
    }

    /// `v` swaps face and panel, and back; the panel is the grouped one,
    /// its pictures above.
    #[test]
    fn v_swaps_face_and_panel() {
        let mut app = inst_app(InstrumentType::Juno60);
        assert!(app.nav.face_here().is_some());
        press(&mut app, KeyCode::Char('v'));
        assert!(app.nav.face_here().is_none(), "v did not show the panel");
        assert!(!app.nav.device_views.shows_face(FaceDevice::Juno60));
        let text = screen(&app, 160, 45);
        for section in ["DCO", "FILTER", "ENV", "CHORUS"] {
            assert!(text.contains(section), "the panel lost its {section} box:\n{text}");
        }
        assert!(braille(&text) > 20, "the panel has no pictures:\n{text}");
        press(&mut app, KeyCode::Char('v'));
        assert!(app.nav.face_here().is_some(), "v did not bring the face back");
    }

    /// `{`/`}` walk the chain: the instrument, then each effect, and back.
    #[test]
    fn braces_walk_the_chain() {
        let mut app = fx_app(&[FxType::Eq, FxType::Compressor]);
        assert_eq!(app.nav.clip_view.fx.slot, Some(0));
        press(&mut app, KeyCode::Char('}'));
        assert_eq!(app.nav.clip_view.fx.slot, Some(1), "}} did not open the next effect");
        press(&mut app, KeyCode::Char('}'));
        assert_eq!(app.nav.clip_view.fx.slot, Some(1), "}} walked off the end");
        press(&mut app, KeyCode::Char('{'));
        press(&mut app, KeyCode::Char('{'));
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::InstConfig, "{{ did not reach the instrument");
        assert_eq!(app.nav.clip_view.focus, ClipViewFocus::PianoRoll, "the keys did not go with it");
    }

    /// The EQ's face: the gain knob turns the band's gain, half a decibel
    /// a press, and the band knob walks the bands.
    #[test]
    fn the_eq_face_turns_the_band() {
        let mut app = fx_app(&[FxType::Eq]);
        // The band knob, then up to band 5, the 2.5 kHz bell.
        while app.nav.clip_view.fx.face_knob > 0 {
            press(&mut app, KeyCode::Char('h'));
        }
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('k'));
        }
        assert_eq!(app.nav.clip_view.fx.band, 4);
        // Over to the gain knob, and up a press.
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.clip_view.fx.face_knob, 3);
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(fx_params(&app, 0)[4 * FxView::CONTROLS + 2], 0.5, "the gain knob did not turn the gain");
        assert!(screen(&app, 160, 45).contains("+0.5"), "the knob does not read its new value");
    }

    /// A list effect's face pages through its rows eight at a time.
    #[test]
    fn a_list_face_pages_its_rows() {
        let mut app = fx_app(&[FxType::Delay]);
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(app.nav.clip_view.fx.band, 8, "] did not reach the second page");
        let text = screen(&app, 160, 45);
        assert!(text.contains(" TONE "), "the page row does not show the page:\n{text}");
        press(&mut app, KeyCode::Char('['));
        assert_eq!(app.nav.clip_view.fx.band, 0);
    }

    /// Enter on a face types a value: a word picks a patch by name, a number
    /// lands where its reading is nearest, a frequency reads in kilohertz.
    #[test]
    fn enter_types_a_value() {
        let mut app = inst_app(InstrumentType::Juno60);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.input_modal.open, "enter did not ask for a value");
        type_text(&mut app, "brass");
        press(&mut app, KeyCode::Enter);
        let patch = crate::ui::selector_label(&app.nav, Some(InstrumentType::Juno60), &params(&app), 0).unwrap();
        assert!(patch.to_lowercase().contains("brass"), "brass found {patch}");

        let mut app = fx_app(&[FxType::Eq]);
        // The freq knob of band 1.
        assert_eq!(app.nav.clip_view.fx.face_knob, 2);
        press(&mut app, KeyCode::Enter);
        type_text(&mut app, "2.5k");
        press(&mut app, KeyCode::Enter);
        assert_eq!(fx_params(&app, 0)[1], 2500.0, "2.5k did not land on 2500 Hz");
        press(&mut app, KeyCode::Char('u'));
        assert_ne!(fx_params(&app, 0)[1], 2500.0, "the typed value does not undo");
    }

    // ── The grouped panel ──

    /// The panel's own keys: `H`/`L` stride, `[`/`]` jump a section, Enter
    /// holds — and a held control keeps `j`/`k` and Tab from walking off.
    #[test]
    fn the_panel_strides_jumps_and_holds() {
        use phosphor_dsp::juno::P_CUTOFF;
        let mut app = inst_app(InstrumentType::Juno60);
        app.nav.device_views.set_face(FaceDevice::Juno60, false);
        app.nav.clip_view.synth_param_cursor = P_CUTOFF;
        let before = params(&app)[P_CUTOFF];
        press(&mut app, KeyCode::Char('H'));
        assert!((before - params(&app)[P_CUTOFF] - 0.25).abs() < 1e-4 || params(&app)[P_CUTOFF] == 0.0, "H was not a quarter of the travel");
        press(&mut app, KeyCode::Char(']'));
        let sections = phosphor_app::device::sections::sections(InstrumentType::Juno60);
        let filter = sections.iter().position(|s| s.name == "FILTER").unwrap();
        assert_eq!(app.nav.clip_view.synth_param_cursor, sections[filter + 1].start, "] did not jump to the next section");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.clip_view.synth_locked);
        let held = app.nav.clip_view.synth_param_cursor;
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.nav.clip_view.synth_param_cursor, held, "j walked off a held control");
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::InstConfig, "tab left a held control");
        assert!(screen(&app, 160, 45).contains("-- HOLD --"));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.clip_view.synth_locked, "esc did not let go");
    }

    /// While the `[inst]` tab shows the controls, the narrow column is their
    /// index — not a second copy — and `j` jumps a section there.
    #[test]
    fn the_narrow_column_is_the_index_beside_the_panel() {
        let mut app = inst_app(InstrumentType::Juno60);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
        let text = screen(&app, 160, 45);
        assert!(text.contains("sections"), "the column is not the index:\n{text}");
        press(&mut app, KeyCode::Char('j'));
        let sections = phosphor_app::device::sections::sections(InstrumentType::Juno60);
        assert_eq!(app.nav.clip_view.synth_param_cursor, sections[1].start, "j did not jump a section");
        // Beside the piano roll it is the whole list again.
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        let text = screen(&app, 160, 45);
        assert!(text.contains("lfo rate") && text.contains("chorus"), "the list did not come back beside the roll:\n{text}");
    }

    /// The LFO's panel draws its wave.
    #[test]
    fn the_lfo_panel_draws_its_wave() {
        let mut app = inst_app(InstrumentType::Juno60);
        app.nav.clip_view.synth_param_cursor = phosphor_dsp::juno::P_CUTOFF;
        press(&mut app, KeyCode::Char('~'));
        press(&mut app, KeyCode::Char('~'));
        assert!(app.nav.lfo.open.is_some(), "the LFO panel did not open");
        let text = screen(&app, 160, 45);
        let panel: String = text.lines().take(16).collect();
        assert!(braille(&panel) > 10, "no wave in the LFO panel:\n{text}");
    }
}
