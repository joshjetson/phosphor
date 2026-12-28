//! The wingman, driven the way the front end drives it: added from the
//! menu, pointed, retargeted, switched, copied, undone, saved, its source
//! deleted and brought back — and what it lights, as heard.

#[cfg(test)]
mod tests {
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::{Transport, TransportSnapshot};
    use phosphor_core::EngineConfig;
    use phosphor_dsp::fx::pitch::{PARAM_MIX, PARAM_SEMI};

    use crate::app::App;
    use crate::state::{Clip, ConfirmKind, FxInstance, FxType, InstrumentType, MidiFxType};

    const BAR: i64 = Transport::PPQ * 4;

    fn bits(pitches: &[u8]) -> u128 {
        pitches.iter().fold(0, |b, &p| b | 1u128 << p)
    }

    /// Am7 for a bar, then D9 for a bar.
    const AM7: [u8; 4] = [57, 60, 64, 67];
    const D9: [u8; 5] = [50, 54, 57, 60, 64];

    /// A song of two tracks: chords with Am7 then D9, and a bass with an
    /// empty clip, open in the roll.
    fn song() -> (App, usize, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        let chords = app.nav.track_cursor;
        app.nav.tracks[chords].name = "Chords".into();
        let notes = AM7
            .iter()
            .map(|&p| NoteSnapshot::new(p, 100, 0, BAR))
            .chain(D9.iter().map(|&p| NoteSnapshot::new(p, 100, BAR, BAR)))
            .collect();
        app.nav.tracks[chords].clips.push(Clip::of_notes(0, 2 * BAR, notes));
        app.create_instrument_track(InstrumentType::Synth);
        let bass = app.nav.track_cursor;
        app.nav.tracks[bass].name = "Bass".into();
        app.nav.tracks[bass].clips.push(Clip::of_notes(0, 2 * BAR, Vec::new()));
        app.nav.open_clip_view(bass, 0);
        // Every oscillator at the key, so both sound where they are written
        // and these tests are about what else moves the keys.
        for ti in [chords, bass] {
            for osc in 0..4 {
                app.nav.tracks[ti].synth_params[phosphor_dsp::synth::P_A_TUNE + osc * phosphor_dsp::synth::P_OSC_STRIDE] =
                    phosphor_dsp::synth::tune_knob(0);
            }
        }
        (app, chords, bass)
    }

    fn at(app: &App, tick: i64) -> TransportSnapshot {
        TransportSnapshot { playing: true, position_ticks: tick, ..app.engine.transport.snapshot() }
    }

    /// The wingman's reading at `tick`, the song playing.
    fn read(app: &mut App, tick: i64) -> phosphor_app::wingman::View {
        let snap = at(app, tick);
        app.follow_wingman(&snap);
        app.nav.wingman.view().clone()
    }

    fn source_name(app: &App, ti: usize) -> Option<String> {
        phosphor_app::wingman::sources::of_track(&app.nav.tracks[ti]).map(|s| s.name.clone())
    }

    fn index_of(app: &App, name: &str) -> usize {
        app.nav.tracks.iter().position(|t| t.name == name).unwrap()
    }

    fn shifter(semi: f32) -> FxInstance {
        let mut params = phosphor_app::fx::default_params(FxType::PitchShifter);
        params[PARAM_SEMI] = semi;
        params[PARAM_MIX] = 100.0;
        FxInstance::new(FxType::PitchShifter, params)
    }

    /// From the add menu, the wingman lands last in the rack, pointed at
    /// the chords above, as one undo step that redo brings back pointed.
    #[test]
    fn the_menu_adds_it_aimed_at_the_chords() {
        let (mut app, _, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Arp);
        app.nav.fx_menu.cursor = FxType::ALL.len() + MidiFxType::ALL.iter().position(|&t| t == MidiFxType::Wingman).unwrap();
        app.nav.fx_menu.midi = true;
        app.fx_menu_choose();
        let rack: Vec<MidiFxType> = app.nav.tracks[bass].midi_fx.iter().map(|s| s.fx_type).collect();
        assert_eq!(rack, vec![MidiFxType::Arp, MidiFxType::Wingman], "the wingman is not last");
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"));
        app.perform_undo();
        assert_eq!(app.nav.tracks[bass].midi_fx.len(), 1, "undo left the wingman");
        app.perform_redo();
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"), "redo lost the source");
        // A second one is refused: one a track.
        app.add_midi_fx(bass, MidiFxType::Wingman);
        assert_eq!(app.nav.tracks[bass].midi_fx.len(), 2);
    }

    /// Playing, the keys are the chord's, named, with the next one named a
    /// beat before it comes and not sooner.
    #[test]
    fn it_lights_the_chord_and_names_the_next() {
        let (mut app, _, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        let view = read(&mut app, 100);
        assert!(view.lit);
        assert_eq!(view.keys, bits(&AM7));
        assert_eq!(view.chord.as_deref(), Some("Am7"));
        assert_eq!(view.next, None, "the next chord was named a bar early");
        let view = read(&mut app, BAR - Transport::PPQ / 2);
        assert_eq!(view.next.as_deref(), Some("D9"));
        let view = read(&mut app, BAR + 10);
        assert_eq!(view.keys, bits(&D9));
        assert_eq!(view.chord.as_deref(), Some("D9"));
        let view = read(&mut app, 3 * BAR);
        assert_eq!((view.keys, view.chord), (0, None), "silence lit something");
    }

    /// A pitch shifter up three on the chords moves the keys and the name
    /// up three; the same shifter on the bass moves them back, so the keys
    /// are the keys to press.
    #[test]
    fn it_lights_what_is_heard() {
        let (mut app, chords, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.nav.tracks[chords].fx_chain.push(shifter(3.0));
        let view = read(&mut app, 100);
        assert_eq!(view.keys, bits(&AM7) << 3);
        assert_eq!(view.chord.as_deref(), Some("Cm7"));
        app.nav.tracks[bass].fx_chain.push(shifter(3.0));
        let view = read(&mut app, 100);
        assert_eq!(view.keys, bits(&AM7), "the bass's own shift was not taken back");
        assert_eq!(view.chord.as_deref(), Some("Cm7"), "the name is the chord heard");
        app.nav.tracks[chords].fx_chain[0].bypass = true;
        assert_eq!(read(&mut app, 100).keys, bits(&AM7) >> 3);
    }

    /// A lane on the chords' shifter stepping from +3 to −2 at bar 2 moves
    /// the lit keys and the name with it, and the next-chord hint is
    /// named as it will be heard when it comes.
    #[test]
    fn an_automated_shift_moves_the_keys_mid_song() {
        use phosphor_app::envelope::{Lane, Param};
        use phosphor_core::modulation::Target;
        let (mut app, chords, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.nav.tracks[chords].fx_chain.push(shifter(0.0));
        let target = Target::Effect { slot: 0, param: PARAM_SEMI };
        let mut lane = Lane::on(&app.nav.tracks[chords], Param::Control(target));
        let place = |st: f32| (st + 12.0) / 24.0;
        lane.write(0, place(3.0));
        lane.write(BAR - 1, place(3.0));
        lane.write(BAR, place(-2.0));
        app.nav.tracks[chords].automation.add(lane);
        let view = read(&mut app, 100);
        assert_eq!((view.keys, view.chord.as_deref()), (bits(&AM7) << 3, Some("Cm7")));
        let view = read(&mut app, BAR - Transport::PPQ / 2);
        assert_eq!(view.next.as_deref(), Some("C9"), "the hint was not named as it will be heard");
        let view = read(&mut app, BAR + 10);
        assert_eq!((view.keys, view.chord.as_deref()), (bits(&D9) >> 2, Some("C9")));
    }

    /// An arpeggiated chord track: the arp's one key at a time lights
    /// bright, but the name is the chord played, steady through the bar,
    /// and its other tones are the soft ones — not "A → C → E" four times
    /// a beat.
    #[test]
    fn an_arpeggiated_chord_is_named_as_the_chord() {
        let (mut app, chords, bass) = song();
        app.add_midi_fx(chords, MidiFxType::Arp);
        app.add_midi_fx(bass, MidiFxType::Wingman);
        let mut names = std::collections::BTreeSet::new();
        let mut lit = std::collections::BTreeSet::new();
        for tick in (10..BAR - 10).step_by(60) {
            let view = read(&mut app, tick);
            names.insert(view.chord.clone());
            lit.insert(view.keys);
            assert_eq!(view.classes, 1 << 9 | 1 | 1 << 4 | 1 << 7, "the soft tones are not the chord's at {tick}");
            assert!(view.keys.count_ones() <= 2, "the arp's single notes did not light as played");
        }
        assert_eq!(names.into_iter().collect::<Vec<_>>(), vec![Some("Am7".to_string())], "the name flickered with the arp");
        assert!(lit.len() > 2, "the bright key did not move with the arp");
    }

    /// The source follows the clips as they change, and the switch hides
    /// the lights.
    #[test]
    fn it_follows_edits_and_its_switch() {
        let (mut app, chords, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        assert_eq!(read(&mut app, 100).keys, bits(&AM7));
        let before = app.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx: chords });
        app.nav.tracks[chords].clips[0].notes.retain(|n| n.note != 67);
        app.nav.commit_undo(before, "edit");
        assert_eq!(read(&mut app, 100).keys, bits(&[57, 60, 64]), "an edit was not seen");
        app.set_midi_fx_bypass(bass, 0, true);
        assert!(!read(&mut app, 100).lit, "a switched-off wingman lit keys");
    }

    /// h/l steps the source through the instrument tracks it can light —
    /// never the bass itself, never an audio track — as an undo step.
    #[test]
    fn the_source_steps_and_undoes() {
        let (mut app, _, bass) = song();
        app.create_instrument_track(InstrumentType::Synth);
        let lead = app.nav.track_cursor;
        app.nav.tracks[lead].name = "Lead".into();
        app.create_audio_track();
        app.nav.track_cursor = bass;
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.step_wingman_source(0, 1);
        assert_eq!(source_name(&app, bass).as_deref(), Some("Lead"));
        app.step_wingman_source(0, 1);
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"), "it should wrap, skipping audio and itself");
        app.perform_undo();
        assert_eq!(source_name(&app, bass).as_deref(), Some("Lead"), "undo did not take the step back");
    }

    /// Copied and pasted, it keeps its source; pasted onto its own source
    /// it picks another rather than light its own keys.
    #[test]
    fn a_pasted_wingman_keeps_or_repicks_its_source() {
        let (mut app, chords, bass) = song();
        app.create_instrument_track(InstrumentType::Synth);
        let lead = app.nav.track_cursor;
        app.nav.track_cursor = bass;
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.copy_midi_fx(0);
        app.nav.track_cursor = lead;
        app.paste_midi_fx();
        assert_eq!(source_name(&app, lead).as_deref(), Some("Chords"));
        app.nav.track_cursor = chords;
        app.paste_midi_fx();
        assert_ne!(source_name(&app, chords).as_deref(), Some("Chords"), "it lights its own track");
    }

    /// The source deleted, the wingman says so and lights nothing; undo
    /// brings the track back and the wingman finds it again.
    #[test]
    fn a_deleted_source_is_missing_until_undo_brings_it_back() {
        let (mut app, chords, _) = song();
        let bass = index_of(&app, "Bass");
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.nav.track_cursor = chords;
        app.nav.confirm_modal.kind = ConfirmKind::DeleteTrack;
        app.execute_delete(ConfirmKind::DeleteTrack);
        let bass = index_of(&app, "Bass");
        app.nav.open_clip_view(bass, 0);
        assert!(!read(&mut app, 100).lit);
        let source = phosphor_app::wingman::sources::of_track(&app.nav.tracks[bass]).cloned().unwrap();
        assert_eq!(app.source_label(&source), "Chords (missing)");
        app.perform_undo();
        let bass = index_of(&app, "Bass");
        app.nav.open_clip_view(bass, 0);
        let view = read(&mut app, 100);
        assert!(view.lit, "undo did not find the source again");
        assert_eq!(view.keys, bits(&AM7));
    }

    /// Saved and opened, the wingman points at the same track.
    #[test]
    fn the_source_survives_a_save() {
        let (mut app, _, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        let dir = std::env::temp_dir().join(format!("phosphor-wingman-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.phos");
        app.do_save(path.to_str().unwrap());
        let mut opened = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        opened.do_load(path.to_str().unwrap());
        let bass = index_of(&opened, "Bass");
        assert_eq!(source_name(&opened, bass).as_deref(), Some("Chords"));
        opened.nav.open_clip_view(bass, 0);
        assert_eq!(read(&mut opened, 100).keys, bits(&AM7));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The mouse event a terminal's SGR report `ESC [ < cb ; x ; y M|m`
    /// reads as — the bytes iTerm2 sends for the left button, 1-based —
    /// as crossterm makes it.
    fn sgr(report: &str) -> crossterm::event::Event {
        use crossterm::event::{Event, MouseButton, MouseEvent, MouseEventKind};
        let body = report.strip_prefix("\x1b[<").expect("an SGR report");
        let (fields, up) = (&body[..body.len() - 1], body.ends_with('m'));
        let n: Vec<u16> = fields.split(';').map(|f| f.parse().unwrap()).collect();
        assert_eq!(n[0], 0, "the left button");
        let kind = if up { MouseEventKind::Up(MouseButton::Left) } else { MouseEventKind::Down(MouseButton::Left) };
        Event::Mouse(MouseEvent { kind, column: n[1] - 1, row: n[2] - 1, modifiers: crossterm::event::KeyModifiers::NONE })
    }

    /// The wingman's panel open in the wide pane, as Enter on its rack row
    /// opens it.
    fn open_panel(app: &mut App, bass: usize) {
        app.nav.side_picker = None;
        app.nav.track_cursor = bass;
        app.nav.focused_pane = crate::state::Pane::ClipView;
        app.nav.clip_view.focus = crate::state::ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = crate::state::FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        crate::test_support::press(app, crossterm::event::KeyCode::Enter);
        assert_eq!(app.open_wingman_slot(), Some(0), "the panel did not open");
    }

    fn song_state(app: &App) -> String {
        format!("{:?}", app.nav.tracks.iter().map(|t| (&t.name, &t.midi_fx, &t.clips, t.fx_chain.len())).collect::<Vec<_>>())
    }

    /// Keys and clicks together: raw SGR clicks on every cell of the open
    /// panel, at the usual size and the smallest, through the real loop's
    /// door. A click on the source row opens the list Enter opens; no
    /// click anywhere else on the panel — its keyboard, its words — changes
    /// the song or panics.
    #[test]
    fn every_panel_cell_answers_a_click_safely() {
        use crate::ui::hit::{Control, Target};
        for (w, h) in [(140u16, 40u16), (60, 16)] {
            let (mut app, _, bass) = song();
            app.add_midi_fx(bass, MidiFxType::Wingman);
            open_panel(&mut app, bass);
            crate::test_mouse::frame_at(&mut app, w, h);
            let row = app.mouse.hits.find(Target::Control(Control::Fx(0))).expect("the source row is not clickable");
            let before = song_state(&app);
            let (mut opened, mut cells) = (0, 0);
            for y in row.y.saturating_sub(2)..h - 1 {
                for x in row.x..w {
                    open_panel(&mut app, bass);
                    crate::test_mouse::frame_at(&mut app, w, h);
                    for report in [format!("\x1b[<0;{};{}M", x + 1, y + 1), format!("\x1b[<0;{};{}m", x + 1, y + 1)] {
                        let mut one = Some(sgr(&report));
                        app.drain_input((w, h), || one.take());
                        crate::test_mouse::frame_at(&mut app, w, h);
                    }
                    cells += 1;
                    if app.nav.side_picker.as_ref().is_some_and(|p| p.wingman == Some(0)) {
                        assert_eq!(y, row.y, "a click off the source row at {x},{y} opened the list");
                        opened += 1;
                    }
                    assert_eq!(song_state(&app), before, "a click at {x},{y} on {w}x{h} changed the song");
                }
            }
            assert_eq!(opened, usize::from(row.width), "at {w}x{h} {opened} of the source row's {} cells opened the list ({cells} cells clicked)", row.width);
        }
    }

    /// The list picks a source with j/k and Enter as one undo step; Esc
    /// backs out with nothing changed.
    #[test]
    fn the_list_picks_a_source() {
        use crossterm::event::KeyCode;
        let (mut app, _, bass) = song();
        app.create_instrument_track(InstrumentType::Synth);
        let lead = app.nav.track_cursor;
        app.nav.tracks[lead].name = "Lead".into();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        open_panel(&mut app, bass);
        crate::test_support::press(&mut app, KeyCode::Enter);
        let picker = app.nav.side_picker.clone().expect("Enter did not open the list");
        assert_eq!(picker.choices.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), vec!["Chords", "Lead"]);
        assert_eq!(picker.cursor, 0, "the cursor is not on the source in force");
        crate::test_support::press(&mut app, KeyCode::Char('j'));
        crate::test_support::press(&mut app, KeyCode::Esc);
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"), "Esc changed the source");
        crate::test_support::press(&mut app, KeyCode::Enter);
        crate::test_support::press(&mut app, KeyCode::Char('j'));
        crate::test_support::press(&mut app, KeyCode::Enter);
        assert!(app.nav.side_picker.is_none());
        assert_eq!(source_name(&app, bass).as_deref(), Some("Lead"));
        app.perform_undo();
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"), "the pick was not one undo step");
    }

    /// An empty roll opens on the keys the wingman lights, not on the
    /// octave it last sat on.
    #[test]
    fn an_empty_roll_frames_the_lit_keys() {
        let (mut app, _, bass) = song();
        app.nav.clip_view.piano_roll.view_bottom_note = 96;
        app.add_midi_fx(bass, MidiFxType::Wingman);
        let pr = &app.nav.clip_view.piano_roll;
        let shown: Vec<u8> = pr.window(usize::from(pr.view_height)).collect();
        for p in D9.iter().chain(&AM7) {
            assert!(shown.contains(p), "{p} is off the roll: {shown:?}");
        }
    }

    /// The screen as text, at `w` × `h`.
    fn screen(app: &mut App, w: u16, h: u16) -> String {
        crate::test_mouse::frame_at(app, w, h);
        let backend = ratatui::backend::TestBackend::new(w, h);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal.draw(|f| crate::ui::render(f, &snapshot, &app.nav, None)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..h).map(|y| (0..w).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n").collect()
    }

    /// Found driving the song: the roll's settings tab said the roll's
    /// keys in the hint bar, and another track's effect panel was headed
    /// with the roll's clip. Each now says what it is.
    #[test]
    fn the_settings_hints_and_the_panel_header_say_what_is_open() {
        let (mut app, chords, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.nav.open_clip_view(chords, 0);
        open_panel(&mut app, bass);
        let text = screen(&mut app, 140, 40);
        assert!(!text.contains("CHORDS \u{00b7} clip"), "the bass's panel is headed with the chords' clip:\n{text}");
        assert!(text.contains(" BASS"), "the panel's header does not name its track");
        app.nav.clip_view.clip_tab = crate::state::ClipTab::Settings;
        let text = screen(&mut app, 140, 40);
        let bar = text.lines().last().unwrap_or_default().to_string();
        assert!(bar.contains("setting") && !bar.contains("zoom"), "the settings tab's hint bar: {bar}");
    }

    /// A step sequencer playing a pitched instrument is a source like any
    /// other: its pattern's notes light where the song plays them, every
    /// time round; stopped, it lights nothing.
    #[test]
    fn a_playing_pattern_lights_its_notes() {
        use phosphor_app::sequencer::ops::SeqOp;
        let (mut app, _, bass) = song();
        app.create_instrument_track(InstrumentType::Sequencer);
        let seq = app.nav.track_cursor;
        // A pitched child: the pattern's rows are notes, not drums.
        app.nav.tracks[seq].instrument_type = Some(InstrumentType::Synth);
        app.sequencer_op(SeqOp::SelectStep(0));
        app.sequencer_op(SeqOp::ToggleStep);
        let row = app.nav.tracks[seq].sequencer.as_deref().unwrap().pattern_at(0).lanes[0].note;
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.set_wingman_source(bass, 0, seq);
        app.nav.open_clip_view(bass, 0);
        assert_eq!(read(&mut app, 10).keys & 1u128 << row, 1u128 << row, "the pattern's first step did not light");
        assert_eq!(read(&mut app, 4 * BAR + 10).keys & 1u128 << row, 1u128 << row, "the pattern did not light the next time round");
    }

    /// A drum kit's rows are sounds: no wingman there.
    #[test]
    fn a_drum_kit_refuses_it() {
        let (mut app, _, _) = song();
        app.create_instrument_track(InstrumentType::DrumRack);
        let drums = app.nav.track_cursor;
        app.add_midi_fx(drums, MidiFxType::Wingman);
        assert!(app.nav.tracks[drums].midi_fx.is_empty());
    }
}
