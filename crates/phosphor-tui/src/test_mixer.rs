//! The mixer (Space 4) and the channel EQ, driven the way a player drives
//! them: the keys, every control's cell clicked, dragged and wheeled, what
//! the engine is told, what a song keeps, and what the screen shows at the
//! smallest size and a big one.

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{double_click, frame_at, mouse, spot};
    use crate::test_support::{press, press_ctrl, press_shift, screen};
    use crate::ui::hit::{MixHit, Target};
    use phosphor_app::state::channel_eq::EqKnob;
    use phosphor_app::state::mixer_view::MixControl;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::fx::channel_eq::EqSettings;

    /// Two synth tracks and the song's two returns, the mixer open on the
    /// first track.
    fn app() -> App {
        let mut app = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_cursor = 0;
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('4'));
        app
    }

    fn control(app: &mut App, c: MixControl) {
        app.nav.mixer.control = Some(c);
    }

    /// Every channel EQ the engine was told of since the last look, as the
    /// settings it holds after each: an install, or a full set of its six
    /// controls.
    fn eq_commands(app: &mut App) -> Vec<EqSettings> {
        use phosphor_app::fx::channel_eq::PARAM_COUNT;
        let read = |eq: &mut EqSettings, param: usize, value: f32| match param {
            0 => eq.on = value >= 0.5,
            1 => eq.low_cut = value >= 0.5,
            2 => eq.low_db = value,
            3 => eq.mid_db = value,
            4 => eq.mid_hz = value,
            _ => eq.high_db = value,
        };
        let mut told = Vec::new();
        let mut now = EqSettings::FLAT;
        for command in app.drain_mixer_commands() {
            match command {
                MixerCommand::AddChannel { effect, .. } | MixerCommand::InstallChannel { effect, .. } => {
                    (0..PARAM_COUNT).for_each(|p| read(&mut now, p, effect.get_parameter(p)));
                    told.push(now);
                }
                MixerCommand::SetChannelParam { param, value, .. } => {
                    read(&mut now, param, value);
                    if param + 1 == PARAM_COUNT {
                        told.push(now);
                    }
                }
                _ => {}
            }
        }
        told
    }

    /// Space 4 opens the mixer on the track the cursor was on, with its
    /// mode tag; Esc leaves it on the strip it moved to; Space 4 again
    /// closes it too.
    #[test]
    fn space_4_opens_the_mixer_and_esc_leaves_it() {
        let mut app = app();
        assert!(app.nav.mixer.open);
        assert!(screen(&app, 140, 40).contains("-- MIXER --"));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_cursor, 1, "l did not move to the next strip");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.mixer.open);
        assert_eq!(app.nav.track_cursor, 1, "the tracks pane lost the strip the mixer was on");
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('4'));
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('4'));
        assert!(!app.nav.mixer.open, "Space 4 did not close the mixer");
    }

    /// HIGH held and turned: half a decibel a press, three a stride, said
    /// on the bar, told to the engine, and one undo step for the ride;
    /// Backspace puts it back to 0 dB.
    #[test]
    fn a_knob_turns_says_so_reaches_the_engine_and_undoes_in_one() {
        let mut app = app();
        control(&mut app, MixControl::Eq(EqKnob::High));
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.mixer.held);
        assert!(screen(&app, 140, 40).contains("-- MIXER \u{b7} HOLD --"));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('k'));
        press_shift(&mut app, 'L');
        assert_eq!(app.nav.tracks[0].eq.high_db, 4.0);
        assert!(app.live_status().is_some_and(|s| s.contains("HIGH +4.0 dB")), "{:?}", app.live_status());
        assert_eq!(eq_commands(&mut app).last().map(|e| e.high_db), Some(4.0), "the engine was not told");
        // One u takes the whole ride back: the presses were one step.
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks[0].eq, EqSettings::FLAT, "u did not take the whole ride back");
        assert_eq!(eq_commands(&mut app).last(), Some(&EqSettings::FLAT), "the undo did not reach the engine");
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.nav.tracks[0].eq.high_db, 0.0, "Backspace did not reset the knob");
        // The mid's frequency sweeps by sixths of an octave.
        press(&mut app, KeyCode::Esc);
        control(&mut app, MixControl::Eq(EqKnob::Freq));
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, 'K');
        assert!((app.nav.tracks[0].eq.mid_hz - 2_000.0).abs() < 1.0);
    }

    /// j and k walk a strip's controls top to bottom; the control stays
    /// as h/l walk across, and falls to the nearest on a strip that lacks
    /// it; switches throw on Enter.
    #[test]
    fn the_cursor_walks_the_strip_and_switches_throw() {
        let mut app = app();
        control(&mut app, MixControl::EqIn);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.mix_control(), MixControl::LowCut);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.tracks[0].eq.low_cut, "Enter did not throw the low cut");
        press(&mut app, KeyCode::Char('e'));
        assert!(!app.nav.tracks[0].eq.on, "e did not take the EQ out");
        assert!(eq_commands(&mut app).last().is_some_and(|e| !e.on && e.low_cut));
        control(&mut app, MixControl::Arm);
        let armed = app.nav.tracks[0].armed;
        press(&mut app, KeyCode::Enter);
        assert_ne!(app.nav.tracks[0].armed, armed, "Enter did not throw the arm");
        let ret = app.nav.return_row(phosphor_core::fx::ReturnSlot::at(0)).unwrap();
        app.nav.track_cursor = ret;
        assert_eq!(app.nav.mix_control(), MixControl::Fader, "a return's nearest to arm is not its fader");
        press(&mut app, KeyCode::Char('m'));
        assert!(app.nav.tracks[ret].muted, "m did not mute the return");
        press(&mut app, KeyCode::Char('s'));
        assert!(app.live_status().is_some_and(|s| s.contains("always heard")), "a return took a solo");
    }

    /// A send, the pan and the fader held and turned through the tracks
    /// pane's own roads.
    #[test]
    fn sends_pan_and_the_fader_turn() {
        let mut app = app();
        control(&mut app, MixControl::Send(0));
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, 'L');
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[0].send(phosphor_core::fx::ReturnSlot::at(0))).round(), 10.0);
        press(&mut app, KeyCode::Esc);
        control(&mut app, MixControl::Pan);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('h'));
        assert!(app.nav.tracks[0].pan < 0.0);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.nav.tracks[0].pan, 0.0);
        press(&mut app, KeyCode::Esc);
        control(&mut app, MixControl::Fader);
        let before = app.nav.tracks[0].volume;
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('k'));
        assert!(app.nav.tracks[0].volume > before);
        press(&mut app, KeyCode::Delete);
        assert_eq!(app.nav.tracks[0].volume, phosphor_core::project::TrackConfig::DEFAULT_VOLUME);
    }

    /// y copies a strip's EQ and p puts it on another, one undo step.
    #[test]
    fn y_and_p_copy_an_eq_between_strips() {
        let mut app = app();
        app.nav.tracks[0].eq = EqSettings { low_db: 3.0, low_cut: true, ..EqSettings::FLAT };
        press(&mut app, KeyCode::Char('y'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(app.nav.tracks[1].eq, app.nav.tracks[0].eq);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks[1].eq, EqSettings::FLAT);
    }

    /// A song keeps every strip's EQ — a track's, a return's — and an old
    /// song, or a flat one, opens flat and tells the engine nothing of it.
    #[test]
    fn the_eq_is_saved_and_old_songs_open_flat() {
        let dir = std::env::temp_dir().join(format!("phosphor-mixer-eq-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("eq.phos");
        let mut app = app();
        let ret = app.nav.return_row(phosphor_core::fx::ReturnSlot::at(1)).unwrap();
        app.nav.tracks[0].eq = EqSettings { mid_db: -6.0, mid_hz: 500.0, ..EqSettings::FLAT };
        app.nav.tracks[ret].eq = EqSettings { on: false, high_db: 2.5, ..EqSettings::FLAT };
        assert!(app.do_save(&path.display().to_string()));
        let mut back = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        back.do_load(&path.display().to_string());
        assert_eq!(back.nav.tracks[0].eq, app.nav.tracks[0].eq);
        let ret_back = back.nav.return_row(phosphor_core::fx::ReturnSlot::at(1)).unwrap();
        assert_eq!(back.nav.tracks[ret_back].eq, app.nav.tracks[ret].eq);
        assert_eq!(eq_commands(&mut back).len(), 2, "the open did not tell the engine both EQs");

        let old = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../phosphor-app/tests/fixtures/v0_3_155_sends.phos");
        let mut old_song = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        old_song.do_load(&old.display().to_string());
        assert!(old_song.nav.tracks.iter().all(|t| t.eq == EqSettings::FLAT), "an old song opened with an EQ turned");
        assert!(eq_commands(&mut old_song).is_empty(), "an old song told the engine of an EQ");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every control of every strip in sight is drawn and registered, at
    /// 140×40 and at the smallest screen, and a click on each puts the
    /// cursor on it; a switch's click throws it.
    #[test]
    fn every_control_is_on_the_screen_and_a_click_reaches_it() {
        for (w, h) in [(140, 40), (60, 16), (200, 50), (100, 24)] {
            let mut app = app();
            frame_at(&mut app, w, h);
            let fit = app.nav.mixer.fit;
            let master = app.nav.tracks.iter().position(TrackState::is_master).unwrap();
            let shown: Vec<usize> = (0..app.nav.tracks.len()).filter(|&r| r < fit || r == master).collect();
            for row in shown {
                let controls: Vec<MixControl> = app.nav.mix_controls(row).collect();
                for c in controls {
                    let target = Target::Mixer(MixHit::Control(row, c));
                    // A folded sends row shows the send under the cursor.
                    if let MixControl::Send(_) = c {
                        app.nav.track_cursor = row;
                        app.nav.mixer.control = Some(c);
                        frame_at(&mut app, w, h);
                    }
                    let Some(_) = app.mouse.hits.find(target) else { panic!("{w}x{h}: {c:?} of strip {row} is not drawn") };
                    let was = app.mix_switch_on(row, c);
                    let at = spot(&app, target);
                    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
                    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
                    frame_at(&mut app, w, h);
                    assert_eq!((app.nav.track_cursor, app.nav.mix_control()), (row, c), "{w}x{h}: a click on {c:?} went elsewhere");
                    if c.is_switch() && c != MixControl::Solo {
                        assert_ne!(app.mix_switch_on(row, c), was, "{w}x{h}: a click did not throw {c:?}");
                    }
                    // Wait out the double-click window's pairing.
                    app.nav.mixer.held = false;
                    let header = spot(&app, Target::Mixer(MixHit::Strip(row)));
                    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), header, KeyModifiers::NONE);
                    frame_at(&mut app, w, h);
                }
            }
        }
    }

    /// A drag up a knob turns it, a key's worth a row, one undo step; a
    /// double click puts it back; the wheel turns the picked control and
    /// scrolls the strips elsewhere.
    #[test]
    fn a_drag_turns_a_double_click_resets_and_the_wheel_scrolls() {
        let mut app = app();
        for _ in 0..12 {
            app.create_instrument_track(InstrumentType::Synth);
        }
        app.nav.track_cursor = 0;
        app.nav.keep_strip_in_view();
        frame_at(&mut app, 140, 40);
        let high = Target::Mixer(MixHit::Control(0, MixControl::Eq(EqKnob::High)));
        // The ring itself, left of its label: pressed on its bottom row,
        // dragged to its top.
        let label = app.mouse.hits.find(high).unwrap();
        let (x, y) = (label.x - 5, label.y);
        assert_eq!(app.mouse.hits.at(x, y + 2).map(|h| h.1), Some(high), "the ring is not where it is drawn");
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (x, y + 2), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (x, y), KeyModifiers::NONE);
        app.settle_grab();
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (x, y), KeyModifiers::NONE);
        app.settle_grab();
        assert_eq!(app.nav.tracks[0].eq.high_db, 1.0, "a drag of two rows up did not turn HIGH two steps");
        assert!(!app.nav.mixer.held, "the drag left the knob held");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks[0].eq.high_db, 0.0, "one u did not take the whole drag back");
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.tracks[0].eq.high_db, 1.0, "Ctrl+R did not put the drag back");
        frame_at(&mut app, 140, 40);
        double_click(&mut app, high);
        assert_eq!(app.nav.tracks[0].eq.high_db, 0.0, "a double click did not reset HIGH");
        // The wheel on the picked knob turns it. (The double click drew
        // its frame at the mouse suite's size; back to this one.)
        frame_at(&mut app, 140, 40);
        let at = spot(&app, high);
        mouse(&mut app, MouseEventKind::ScrollUp, at, KeyModifiers::NONE);
        assert_eq!(app.nav.tracks[0].eq.high_db, 0.5, "the wheel did not turn the picked knob");
        // Over the room, it scrolls the strips.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let room = spot(&app, Target::Mixer(MixHit::Strip(1)));
        let first = app.nav.mixer.first;
        mouse(&mut app, MouseEventKind::ScrollRight, room, KeyModifiers::NONE);
        assert_eq!(app.nav.mixer.first, first + 1, "a sideways wheel did not scroll the strips");
        frame_at(&mut app, 140, 40);
        assert!(app.mouse.hits.find(Target::Mixer(MixHit::Scroll(false))).is_some(), "no cue for the strips scrolled off");
    }

    /// A right-click on a strip's control opens the strip's menu there, and
    /// its items run as the mixer's keys: EQ out by `e`, back to default.
    #[test]
    fn a_right_click_opens_the_strips_menu() {
        let mut app = app();
        app.nav.tracks[1].eq.low_db = 6.0;
        frame_at(&mut app, 140, 40);
        let low = Target::Mixer(MixHit::Control(1, MixControl::Eq(EqKnob::Low)));
        let at = spot(&app, low);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
        let menu = app.nav.context_menu.as_ref().expect("no menu");
        assert_eq!(menu.scope, phosphor_app::state::context_menu::Scope::Mixer);
        assert_eq!((app.nav.track_cursor, app.nav.mix_control()), (1, MixControl::Eq(EqKnob::Low)));
        press(&mut app, KeyCode::Char('e'));
        assert!(!app.nav.tracks[1].eq.on, "the menu's e did not take the EQ out");
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[1].eq.low_db, 0.0, "back to default did not reset LOW");
        assert!(app.nav.mixer.open, "the menu closed the mixer");
    }

    /// The master's page points at the mixer, and a click on the line opens
    /// it; so does the master's right-click menu.
    #[test]
    fn the_master_page_and_menu_open_the_mixer() {
        use crate::state::SpaceAction;
        let mut app = app();
        press(&mut app, KeyCode::Esc);
        let m = app.nav.tracks.iter().position(TrackState::is_master).unwrap();
        // An effect in its rack, so Enter opens the rack rather than the
        // add menu.
        app.nav.tracks[m].fx_chain = vec![FxInstance::new(FxType::Eq, phosphor_app::fx::default_params(FxType::Eq))];
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_cursor = m;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Fx;
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Tab);
        assert!(app.nav.master_page_shown());
        for (w, h) in [(140, 40), (60, 16)] {
            assert!(screen(&app, w, h).contains("the whole mixer"), "{w}x{h}: no pointer to the mixer on the master's page");
        }
        frame_at(&mut app, 140, 40);
        let at = spot(&app, Target::Action(SpaceAction::Mixer));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        assert!(app.nav.mixer.open, "the line did not open the mixer: {at:?} {:?} {:?}", app.mouse.hits.at(at.0, at.1), app.live_status());
        press(&mut app, KeyCode::Esc);
        frame_at(&mut app, 140, 40);
        let header = app.mouse.hits.tallest(Target::Track(m, TrackElement::Label)).unwrap();
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), (header.x, header.y), KeyModifiers::NONE);
        let line = app.nav.context_menu.as_ref().unwrap().lines().iter().position(|l| {
            matches!(l, phosphor_app::state::context_menu::Line::Item { action: phosphor_app::state::context_menu::MenuAction::OpenMixer, .. })
        });
        app.run_context_line(line.expect("no open the mixer on the master's menu"));
        assert!(app.nav.mixer.open, "the menu did not open the mixer");
    }

    /// The meters follow the levels: a loud strip lights its columns, a
    /// silent one does not; the clip light latches.
    #[test]
    fn the_meters_follow_the_levels() {
        let mut app = app();
        let lit = |app: &App| {
            let text = screen(app, 140, 40);
            text.lines().filter(|l| l.contains('\u{2588}')).count()
        };
        let quiet = lit(&app);
        let handle = app.nav.tracks[0].handle.clone().unwrap();
        let release = phosphor_core::engine::vu_release(256, 48_000.0);
        handle.vu.publish(1.2, 0.9, release);
        app.nav.meters.update(&app.nav.tracks, true, 0);
        let loud = lit(&app);
        assert!(loud > quiet + 5, "a loud strip lit {loud} rows, a quiet one {quiet}");
        assert!(app.nav.meters.at(0).clipped);
        assert!(screen(&app, 140, 40).contains('\u{25CF}'), "no clip light");
    }

    /// The smallest screen has every strip's meter and fader, and nothing
    /// draws past its edge; a big one draws the knob rings.
    #[test]
    fn the_mixer_fits_60_by_16_and_rings_at_140_by_40() {
        let app = app();
        let small = screen(&app, 60, 16);
        // A new track's fader: −2 dB exactly since it went on the grid.
        assert!(small.contains("H    0") && small.contains("-2.0"), "{small}");
        let big = screen(&app, 140, 40);
        for word in ["HIGH", "MID", "LOW", "PAN", "1k", "EQ", "LC", "LUFS"] {
            assert!(big.contains(word), "no {word} at 140x40:\n{big}");
        }
        assert!(big.chars().any(|c| ('\u{2800}'..='\u{28FF}').contains(&c)), "no knob rings at 140x40");
        for (w, h) in [(60, 16), (61, 17), (99, 30), (100, 16), (140, 40), (300, 80)] {
            let _ = screen(&app, w, h);
        }
    }

    /// With strips scrolled off to the right, their count stands in the
    /// master's rule and the master's words keep a column away from it —
    /// at 61×17 the count and `LUFS` ran together as `2LUFS`.
    #[test]
    fn the_hidden_strips_count_keeps_clear_of_the_masters_words() {
        let mut app = app();
        for _ in 0..6 {
            app.create_instrument_track(InstrumentType::Synth);
        }
        app.nav.track_cursor = 0;
        for (w, h) in [(61, 17), (60, 16), (80, 24)] {
            app.follow_layout(w, h);
            let text = screen(&app, w, h);
            assert!(text.contains('\u{25B8}'), "{w}x{h}: no strips are off to the right, so this proves nothing:\n{text}");
            let line = text.lines().find(|l| l.contains("LUFS")).unwrap_or_else(|| panic!("{w}x{h}: no LUFS:\n{text}"));
            let before = line[..line.find("LUFS").unwrap()].chars().last();
            assert!(before.is_some_and(|c| !c.is_ascii_digit()), "{w}x{h}: the count runs into LUFS: {line}");
        }
    }
}
