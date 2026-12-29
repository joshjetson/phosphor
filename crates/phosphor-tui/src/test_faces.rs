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
            InstrumentType::Juno106,
            InstrumentType::Jupiter8,
            InstrumentType::Odyssey,
            InstrumentType::LittlePhatty,
            InstrumentType::Prophet6,
            InstrumentType::Teo5,
            InstrumentType::DX7,
            InstrumentType::Wavetable,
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

    /// A face keeps the panel's grammar: `j`/`k` pick the knob, `h`/`l`
    /// turn it, `H`/`L` stride; the turn reaches the audio thread and
    /// undoes.
    #[test]
    fn a_face_picks_with_j_and_k_and_turns_with_h_and_l() {
        use phosphor_dsp::juno::{P_CUTOFF, P_RESO};
        let mut app = inst_app(InstrumentType::Juno60);
        app.nav.clip_view.synth_param_cursor = P_CUTOFF;
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.synth_param_cursor, P_RESO, "j did not pick the next knob");
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(app.nav.clip_view.synth_param_cursor, P_CUTOFF, "k did not pick the knob before");
        press(&mut app, KeyCode::Char('j'));
        let before = params(&app)[P_RESO];
        press(&mut app, KeyCode::Char('l'));
        assert!(params(&app)[P_RESO] > before, "l did not turn the knob up");
        assert!(
            app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetParameter { param_index, .. } if *param_index == P_RESO)),
            "the audio thread was never told",
        );
        press(&mut app, KeyCode::Char('L'));
        let strode = params(&app)[P_RESO];
        assert!(strode - before > 0.2, "L was not a stride: {before} → {strode}");
        press(&mut app, KeyCode::Char('h'));
        assert!(params(&app)[P_RESO] < strode, "h did not turn it down");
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
            press(&mut app, KeyCode::Char('k'));
        }
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.clip_view.fx.band, 4);
        // On to the gain knob, and up a press.
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('j'));
        }
        assert_eq!(app.nav.clip_view.fx.face_knob, 3);
        press(&mut app, KeyCode::Char('l'));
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

    /// A word typed on the EQ face's type knob changes the band's type and
    /// nothing else — the knob the cursor shows, not the panel's own row.
    #[test]
    fn a_type_typed_on_the_eq_face_lands_on_the_type() {
        use phosphor_dsp::fx::eq::BandType;
        let mut app = fx_app(&[FxType::Eq]);
        // Band 5, the bell, then the type knob.
        app.nav.clip_view.fx.band = 4;
        app.nav.clip_view.fx.face_knob = 1;
        let before = fx_params(&app, 0);
        press(&mut app, KeyCode::Enter);
        type_text(&mut app, "notch");
        press(&mut app, KeyCode::Enter);
        let after = fx_params(&app, 0);
        let notch = BandType::ALL.iter().position(|&t| t == BandType::Notch).unwrap() as f32;
        assert_eq!(after[4 * FxView::CONTROLS], notch, "the type did not become a notch");
        for (index, (was, now)) in before.iter().zip(&after).enumerate() {
            if index != 4 * FxView::CONTROLS {
                assert_eq!(was, now, "typing a type moved parameter {index} too");
            }
        }
    }

    /// `~` on a face puts the LFO on the knob under the cursor: on the
    /// EQ's face, the band's gain where the gain knob is.
    #[test]
    fn tilde_on_a_face_wobbles_the_knob_under_the_cursor() {
        use phosphor_app::lfo::Target;
        let mut app = fx_app(&[FxType::Eq]);
        app.nav.clip_view.fx.band = 4;
        app.nav.clip_view.fx.face_knob = 3;
        press(&mut app, KeyCode::Char('~'));
        let gain = Target::Effect { slot: 0, param: 4 * FxView::CONTROLS + 2 };
        assert!(app.nav.current_track().unwrap().lfos.slot_of(gain).is_some(), "the LFO is not on the gain");
    }

    /// `{`/`}` away from a compressor puts its key listen back, as every
    /// other way out does.
    #[test]
    fn leaving_a_compressor_by_brace_ends_its_key_listen() {
        let mut app = fx_app(&[FxType::Eq, FxType::Compressor]);
        let comp = app.nav.current_track().unwrap().fx_chain.iter().position(|fx| fx.fx_type == FxType::Compressor).unwrap();
        app.open_fx_panel(comp);
        let id = app.nav.current_track().unwrap().mixer_id.map(|track| phosphor_core::fx::KeyListen { track, slot: comp });
        app.set_key_listen(id);
        assert!(app.nav.key_listen.is_some());
        press(&mut app, KeyCode::Char('{'));
        assert_ne!(app.nav.open_fx_type(), Some(FxType::Compressor), "{{ did not leave the compressor");
        assert_eq!(app.nav.key_listen, None, "the key listen outlived the compressor");
    }

    /// `M` on the sections' index learns nothing: its rows are places to
    /// go, not controls. On the panel itself it learns the control.
    #[test]
    fn the_index_column_teaches_no_controller() {
        let mut app = inst_app(InstrumentType::Juno60);
        assert!(app.learn_target_here().is_some(), "the face's knob cannot be learned");
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
        assert!(app.nav.synth_column_is_index());
        assert!(app.learn_target_here().is_none(), "M on the index would learn a control");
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

    /// A held control's value typed and Entered lets the control go: `j`
    /// walks on again, as it does from a control nobody holds.
    #[test]
    fn a_value_typed_into_a_held_control_lets_it_go() {
        use phosphor_dsp::juno::P_CUTOFF;
        let mut app = inst_app(InstrumentType::Juno60);
        app.nav.device_views.set_face(FaceDevice::Juno60, false);
        app.nav.clip_view.synth_param_cursor = P_CUTOFF;
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.clip_view.synth_locked);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.input_modal.open, "Enter on a held control did not ask for a value");
        let before = params(&app)[P_CUTOFF];
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Enter);
        let typed = params(&app)[P_CUTOFF];
        assert_ne!(typed, before, "the typed value did not land");
        assert!(!app.nav.clip_view.synth_locked, "the control is still held after its value was typed");
        assert!(!screen(&app, 160, 45).contains("-- HOLD --"), "the mode tag still says HOLD");
        press(&mut app, KeyCode::Char('j'));
        assert_ne!(app.nav.clip_view.synth_param_cursor, P_CUTOFF, "j is still pinned to the control");
        assert_eq!(params(&app)[P_CUTOFF], typed);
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
        // Beside the piano roll it is the whole list again — the bank row
        // over the patch first, so the list's last row on this screen is
        // the envelope's release.
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        let text = screen(&app, 160, 45);
        assert!(text.contains("lfo rate") && text.contains("release"), "the list did not come back beside the roll:\n{text}");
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
