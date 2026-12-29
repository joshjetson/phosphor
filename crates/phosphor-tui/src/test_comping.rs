//! Comping, the way a player does it: `e` on a held audio clip with its
//! takes, a row each under the track; a swipe with the keys and with the
//! mouse; the brace; a whole take; hearing one alone; printing the comp;
//! deleting a take — each one undo step, the engine told, at every size.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    use phosphor_app::envelope::rows::PaneRow;
    use phosphor_app::state::comp::Comp;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::SamplePcm;

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{frame_at, mouse};
    use crate::test_support::{press, press_shift, screen};
    use crate::ui::hit::Target;

    const BAR: i64 = Transport::PPQ * 4;
    const RATE: f32 = 44_100.0;

    fn status(app: &App) -> String {
        app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default()
    }

    /// A take of `seconds`, every sample `level`, named after it.
    fn take(level: f32) -> AudioTake {
        let pcm = Arc::new(SamplePcm { data: vec![level; (20.0 * RATE) as usize], channels: 1, sample_rate: RATE });
        AudioTake { path: PathBuf::from(format!("take-{level}.wav")), pcm: Some(pcm), skip: 0 }
    }

    /// An app with an audio track holding one four-bar clip of three
    /// takes, the newest playing, the clip held.
    fn app() -> (App, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.create_audio_track();
        let track = app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
        let mut audio = AudioClip::of_take(take(0.1));
        let map = Arc::clone(&app.nav.tempo);
        audio.stack(take(0.2), 0, 0, &map);
        audio.stack(take(0.3), 0, 0, &map);
        app.place_clip(track, Clip::of_audio(0, BAR * 4, audio));
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = track;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        let _ = app.drain_mixer_commands();
        (app, track)
    }

    fn plays(app: &App, track: usize) -> Vec<(i64, i64, usize)> {
        let clips = &app.nav.tracks[track].clips;
        let comp = Comp::of(clips, 0, &app.nav.tempo).unwrap();
        comp.stretches(clips).into_iter().map(|s| (s.from, s.to, s.take)).collect()
    }

    /// The cursor walked to `bar` (from 0) with the lanes' bar keys.
    fn to_bar(app: &mut App, bar: i64) {
        while app.nav.take_lanes.cursor > bar * BAR {
            press_shift(app, 'H');
        }
        while app.nav.take_lanes.cursor < bar * BAR {
            press_shift(app, 'L');
        }
    }

    #[test]
    fn e_opens_a_row_for_each_take_newest_on_top_and_esc_shuts_them() {
        let (mut app, track) = app();
        press(&mut app, KeyCode::Char('e'));
        assert!(app.nav.take_lanes.is_open(), "{}", status(&app));
        assert_eq!(app.nav.take_rows(track), 3);
        let rows = app.nav.pane_rows();
        let at = rows.iter().position(|&r| r == PaneRow::Track(track)).unwrap();
        assert_eq!(&rows[at + 1..at + 4], [PaneRow::Take(track, 2), PaneRow::Take(track, 1), PaneRow::Take(track, 0)]);
        assert_eq!(app.nav.cursor_row(), PaneRow::Take(track, 2), "the cursor is not on the take that plays");
        for (w, h) in [(140, 40), (60, 16)] {
            let text = screen(&app, w, h);
            assert!(text.contains("-- TAKES --"), "{w}x{h}: no mode tag\n{text}");
            assert!(text.contains("take 3"), "{w}x{h}: no take row\n{text}");
        }
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.take_lanes.is_open());
        assert!(!app.nav.pane_rows().iter().any(|r| matches!(r, PaneRow::Take(..))));
    }

    #[test]
    fn a_swipe_with_the_keys_plays_a_take_over_a_stretch_in_one_undo_step() {
        let (mut app, track) = app();
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.take_lanes.row, 1);
        to_bar(&mut app, 1);
        press(&mut app, KeyCode::Enter);
        assert!(screen(&app, 140, 40).contains("-- SWIPE --"));
        to_bar(&mut app, 2);
        press(&mut app, KeyCode::Enter);
        assert_eq!(plays(&app, track), [(0, BAR, 2), (BAR, BAR * 2, 1), (BAR * 2, BAR * 4, 2)]);
        assert!(status(&app).starts_with("take 2 plays"), "{}", status(&app));
        // The engine has the three pieces.
        let made = app.drain_mixer_commands().iter().filter(|c| matches!(c, MixerCommand::CreateClip { .. })).count();
        assert_eq!(made, 3, "the engine was not given the comp");
        // One undo takes the swipe back; redo puts it again.
        app.perform_undo();
        assert_eq!(plays(&app, track), [(0, BAR * 4, 2)]);
        app.perform_redo();
        assert_eq!(plays(&app, track).len(), 3);
        // The same swipe again changes nothing and makes no step.
        let steps = app.nav.undo_stack.done().len();
        to_bar(&mut app, 1);
        press(&mut app, KeyCode::Enter);
        to_bar(&mut app, 2);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.undo_stack.done().len(), steps, "a swipe that changed nothing is an undo step");
        assert!(status(&app).contains("already plays"), "{}", status(&app));
        // Esc mid-swipe calls it off and changes nothing.
        press(&mut app, KeyCode::Enter);
        to_bar(&mut app, 3);
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.take_lanes.is_open() && app.nav.take_lanes.swipe.is_none());
        assert_eq!(plays(&app, track).len(), 3);
    }

    #[test]
    fn t_plays_the_take_over_the_brace_and_brackets_play_a_whole_take() {
        let (mut app, track) = app();
        app.brace_span(BAR * 2, BAR * 3);
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('t'));
        assert_eq!(plays(&app, track), [(0, BAR * 2, 2), (BAR * 2, BAR * 3, 0), (BAR * 3, BAR * 4, 2)]);
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(plays(&app, track), [(0, BAR * 4, 1)], "] did not play the next take whole");
        assert_eq!(app.nav.take_lanes.row, 1);
        assert_eq!(app.nav.tracks[track].clips.len(), 1, "a whole take left pieces");
    }

    #[test]
    fn hearing_a_take_alone_tells_only_the_engine_and_s_again_brings_the_comp_back() {
        let (mut app, track) = app();
        press(&mut app, KeyCode::Char('e'));
        to_bar(&mut app, 1);
        press(&mut app, KeyCode::Enter);
        to_bar(&mut app, 2);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        let comp = plays(&app, track);
        let steps = app.nav.undo_stack.done().len();
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('s'));
        let oldest = app.nav.tracks[track].clips[0].audio.as_ref().unwrap().takes[1].pcm.clone().unwrap();
        let heard: Vec<_> = app
            .drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetClipAudio { audio: Some(a), .. } => Some(a),
                _ => None,
            })
            .collect();
        assert_eq!(heard.len(), 3);
        assert!(heard.iter().all(|a| Arc::ptr_eq(&a.pcm, &oldest)), "a piece played another take");
        assert!(heard.iter().all(|a| !a.fades.crosses()), "one take crossfaded with itself");
        assert_eq!(plays(&app, track), comp, "hearing a take changed the comp");
        assert_eq!(app.nav.undo_stack.done().len(), steps, "hearing a take is an undo step");
        assert!(screen(&app, 140, 40).contains('\u{266A}'), "the heard take is not marked");
        press(&mut app, KeyCode::Char('s'));
        assert!(app.nav.take_lanes.hear.is_none());
        let back = app.drain_mixer_commands().into_iter().filter(|c| matches!(c, MixerCommand::SetClipAudio { .. })).count();
        assert_eq!(back, 3, "the comp was not given back to the engine");
    }

    #[test]
    fn a_print_lands_on_top_of_the_takes_and_undo_takes_it_back() {
        let (mut app, track) = app();
        press(&mut app, KeyCode::Char('e'));
        to_bar(&mut app, 1);
        press(&mut app, KeyCode::Enter);
        to_bar(&mut app, 2);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('c'));
        assert!(app.print_job.is_some(), "the print did not run on its own thread");
        assert!(status(&app).starts_with("printing the comp"), "{}", status(&app));
        finish_print(&mut app);
        assert!(status(&app).starts_with("comp printed as take 4"), "{}", status(&app));
        let clips = &app.nav.tracks[track].clips;
        assert_eq!(clips.len(), 1);
        let audio = clips[0].audio.as_ref().unwrap();
        assert_eq!((audio.takes.len(), audio.active), (4, 3));
        let file = audio.takes[3].path.clone();
        assert!(file.exists(), "the print was not written: {}", file.display());
        // Heard where the second take played, and the third elsewhere.
        let pcm = audio.takes[3].pcm.clone().unwrap();
        let at = |tick: i64| pcm.data[(audio.engine().unwrap().source_start + frames_between(&app.nav.tempo, 0, tick, RATE)) as usize];
        assert!((at(BAR + BAR / 2) - 0.2).abs() < 1e-4 && (at(BAR * 3) - 0.3).abs() < 1e-4);
        app.perform_undo();
        assert_eq!(plays(&app, track).len(), 3, "undo did not give the comp back");
        let _ = std::fs::remove_file(file);
    }

    /// The print's thread run out, as the frame loop polls it.
    fn finish_print(app: &mut App) {
        for _ in 0..2000 {
            app.poll_print();
            if app.print_job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the print never finished");
    }

    /// Esc while it renders: nothing lands and no file is left; a frozen
    /// track asks before anything is written.
    #[test]
    fn a_print_cancelled_with_esc_changes_nothing_and_writes_nothing() {
        let (mut app, track) = app();
        // A song of its own, so its folder holds only what this print does.
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-comp-print-cancel");
        assert!(app.do_save(&dir.join("song.phos").display().to_string()));
        let folder = app.recordings_folder();
        // Long enough — two minutes — that Esc comes while it renders.
        app.nav.tracks[track].clips[0].length_ticks = BAR * 60;
        let files = || std::fs::read_dir(&folder).map(|d| d.count()).unwrap_or(0);
        let before = files();
        press(&mut app, KeyCode::Char('e'));
        let song = app.nav.tracks[track].clips.clone();
        press(&mut app, KeyCode::Char('c'));
        press(&mut app, KeyCode::Esc);
        finish_print(&mut app);
        assert!(status(&app).starts_with("print cancelled"), "{}", status(&app));
        assert_eq!(app.nav.tracks[track].clips, song, "a cancelled print changed the comp");
        assert!(app.nav.take_lanes.is_open(), "Esc for the print shut the lanes too");
        assert_eq!(files(), before, "a cancelled print left a file");

        app.nav.tracks[track].frozen = Some(phosphor_app::freeze::Frozen {
            path: "song.samples/freeze/vox.wav".into(),
            pcm: None,
            map: Arc::new(phosphor_core::tempo_map::TempoMap::default()),
            chords: None,
            sounds_until: 0.0,
            keys: None,
            keys_changed: false,
        });
        press(&mut app, KeyCode::Char('c'));
        assert!(app.print_job.is_none() && app.nav.confirm_modal.open, "a frozen track printed without asking");
        assert_eq!(files(), before, "a print wrote before the frozen track was asked about");
    }

    #[test]
    fn deleting_a_take_asks_and_its_stretches_fall_to_the_newest() {
        let (mut app, track) = app();
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.message.contains("y/n"));
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.take_rows(track), 3, "n deleted");
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.nav.take_rows(track), 2);
        // Down to one: the lanes shut.
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert!(!app.nav.take_lanes.is_open(), "one take left and the lanes stayed");
        app.perform_undo();
        app.perform_undo();
        assert_eq!(app.nav.tracks[track].clips[0].audio.as_ref().unwrap().takes.len(), 3);
    }

    /// The bytes iTerm2 sends for the left button, `ESC [ < 0 ; x ; y M`
    /// pressed and `m` let go, 1-based, as crossterm reads them; `32` is
    /// the button held moving.
    fn sgr(cb: u16, x: u16, y: u16, up: bool) -> Event {
        let report = format!("\x1b[<{cb};{};{}{}", x + 1, y + 1, if up { 'm' } else { 'M' });
        let body = report.strip_prefix("\x1b[<").unwrap();
        let n: Vec<u16> = body[..body.len() - 1].split(';').map(|f| f.parse().unwrap()).collect();
        let kind = match (n[0], up) {
            (_, true) => MouseEventKind::Up(MouseButton::Left),
            (32, false) => MouseEventKind::Drag(MouseButton::Left),
            _ => MouseEventKind::Down(MouseButton::Left),
        };
        Event::Mouse(MouseEvent { kind, column: n[1] - 1, row: n[2] - 1, modifiers: KeyModifiers::NONE })
    }

    fn feed(app: &mut App, (w, h): (u16, u16), events: Vec<Event>) {
        for event in events {
            let mut one = Some(event);
            app.drain_input((w, h), || one.take());
            frame_at(app, w, h);
        }
    }

    /// Every cell of every take's row at both sizes: a click on its name
    /// plays that take whole, a press on its lane puts the cursor there,
    /// and a drag along it swipes — the raw bytes through the real loop.
    #[test]
    fn every_cell_of_the_take_rows_answers_the_mouse() {
        for size @ (w, h) in [(140u16, 40u16), (60, 16)] {
            let (mut app, track) = app();
            press(&mut app, KeyCode::Char('e'));
            frame_at(&mut app, w, h);
            let mut tried = 0;
            for take in 0..3 {
                // Scrolled to the take, as j and k would.
                app.nav.take_lanes.row = take;
                app.nav.keep_cursor_in_view();
                frame_at(&mut app, w, h);
                let head = app.mouse.hits.find(Target::TakeHead(track, take)).unwrap_or_else(|| panic!("{w}x{h}: take {take} has no name"));
                for y in head.y..head.bottom() {
                    for x in head.x..head.right() {
                        feed(&mut app, size, vec![sgr(0, x, y, false), sgr(0, x, y, true)]);
                        assert!(app.nav.take_lanes.is_open(), "{w}x{h}: a click on take {take}'s name at {x},{y} shut the lanes");
                        assert_eq!(plays(&app, track), [(0, BAR * 4, take)], "{w}x{h}: name of {take} at {x},{y}");
                        tried += 1;
                    }
                }
                let lane = app.mouse.hits.find(Target::TakeLane(track, take)).unwrap();
                for y in lane.y..lane.bottom() {
                    for x in lane.x..lane.right() {
                        let target = app.mouse.hits.at(x, y).map(|(_, t)| t);
                        assert_eq!(target, Some(Target::TakeLane(track, take)), "{w}x{h}: {x},{y} is not take {take}'s lane");
                        feed(&mut app, size, vec![sgr(0, x, y, false), sgr(0, x, y, true)]);
                        assert_eq!(app.nav.take_lanes.row, take, "{w}x{h}: a press at {x},{y} missed take {take}");
                        tried += 1;
                    }
                }
            }
            assert!(tried > 100, "{w}x{h}: only {tried} cells");
            // A drag along the oldest take's lane from bar 2 to bar 3: that
            // take plays there, one undo step.
            app.nav.take_lanes.row = 0;
            press(&mut app, KeyCode::Char(']'));
            press(&mut app, KeyCode::Char(']'));
            app.nav.take_lanes.row = 0;
            app.nav.keep_cursor_in_view();
            frame_at(&mut app, w, h);
            let lane = app.mouse.hits.find(Target::TakeLane(track, 0)).unwrap();
            let column = |tick: i64| {
                (lane.x..lane.right()).find(|&x| app.lane_tick(x).is_some_and(|t| t >= tick)).unwrap()
            };
            let (a, b) = (column(BAR), column(BAR * 2));
            let steps = app.nav.undo_stack.done().len();
            feed(&mut app, size, vec![sgr(0, a, lane.y, false), sgr(32, (a + b) / 2, lane.y, false), sgr(32, b, lane.y, false), sgr(0, b, lane.y, true)]);
            let s = plays(&app, track);
            assert!(s.iter().any(|&(from, to, t)| t == 0 && from <= BAR + BAR / 4 && to >= BAR * 2 - BAR / 4), "{w}x{h}: the drag did not swipe: {s:?}");
            assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "{w}x{h}: a drag is one step");
        }
    }

    /// A synth track under the cursor, the punch on bar 5 with the loop
    /// off, a bar of pre-roll.
    fn punched() -> App {
        let mut app = crate::test_mouse::app();
        app.brace_span(BAR * 4, BAR * 5);
        app.nav.loop_editor.enabled = false;
        app.sync_loop_to_transport();
        app.step_punch(true);
        app.nav.focused_pane = Pane::Tracks;
        app
    }

    #[test]
    fn r_with_the_punch_plays_from_the_pre_roll_and_leaves_the_loop_alone() {
        let mut app = punched();
        let t = app.engine.transport.clone();
        press_shift(&mut app, 'R');
        assert!(t.is_playing() && t.is_recording(), "R did not roll the punch");
        assert!(!t.is_looping(), "R turned the loop on under a punch");
        assert_eq!(t.position_ticks(), BAR * 3, "not a bar of pre-roll before the brace");
        assert!(t.is_punching());
        assert!(status(&app).starts_with("punch 5"), "{}", status(&app));
        assert!(screen(&app, 140, 40).contains("\u{25B6} PUNCH"), "the pre-roll does not say so");
        // R again stops it, as it stops a loop take.
        press_shift(&mut app, 'R');
        assert!(!t.is_playing() && !t.is_recording());

        // Past the brace with the loop off: nothing to record, said.
        t.set_position(BAR * 6);
        t.play();
        press_shift(&mut app, 'R');
        assert!(!t.is_recording(), "R recorded past the punch");
        assert!(status(&app).starts_with("past the punch"), "{}", status(&app));
        t.pause();

        // With a count-in, the count comes first and Esc calls both off.
        t.set_count_in_bars(1);
        press_shift(&mut app, 'R');
        assert!(t.is_counting_in() && t.is_recording());
        assert_eq!(t.position_ticks(), BAR * 3);
        press(&mut app, KeyCode::Esc);
        assert!(!t.is_counting_in() && !t.is_recording(), "the punch's record switch outlived its count");
    }

    #[test]
    fn re_record_with_the_punch_clears_only_the_brace_and_one_undo_brings_it_back() {
        let mut app = punched();
        let track = app.nav.track_cursor;
        let notes = vec![
            phosphor_core::clip::NoteSnapshot::new(60, 100, BAR * 3, BAR * 2),
            phosphor_core::clip::NoteSnapshot::new(62, 100, BAR * 4 + 10, 100),
            phosphor_core::clip::NoteSnapshot::new(64, 100, BAR * 6, 100),
        ];
        app.nav.tracks[track].clips = vec![Clip::of_notes(0, BAR * 8, notes)];
        app.nav.record_replace = true;
        press_shift(&mut app, 'R');
        let kept: Vec<(u8, i64, i64)> =
            app.nav.tracks[track].clips[0].notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks)).collect();
        assert_eq!(kept, [(60, BAR * 3, BAR), (64, BAR * 6, 100)], "the clear reached past the punch");
        press_shift(&mut app, 'R');
        app.perform_undo();
        assert_eq!(app.nav.tracks[track].clips[0].notes.len(), 3, "one undo did not give the notes back");
    }

    #[test]
    fn the_punch_cell_steps_and_shows_in_red_and_the_brace_marks_its_edges() {
        let mut app = crate::test_mouse::app();
        for (w, h) in [(140u16, 40u16), (60, 16)] {
            app.nav.punch = phosphor_app::state::punch::Punch::Off;
            app.engine.transport.set_punch(false);
            app.nav.focused_pane = Pane::Transport;
            app.nav.transport_ui.element = TransportElement::Punch;
            frame_at(&mut app, w, h);
            let cell = app.mouse.hits.find(Target::Transport(TransportElement::Punch)).unwrap_or_else(|| panic!("{w}x{h}: no punch cell"));
            for x in cell.x..cell.right() {
                app.nav.punch = phosphor_app::state::punch::Punch::Off;
                frame_at(&mut app, w, h);
                mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (x, cell.y), KeyModifiers::NONE);
                mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (x, cell.y), KeyModifiers::NONE);
                assert_eq!(app.nav.punch, phosphor_app::state::punch::Punch::On { pre_roll: 1 }, "{w}x{h} at column {x}");
                assert!(app.engine.transport.is_punching());
            }
        }
        // Right-click steps back; Space | steps on.
        app.nav.punch = phosphor_app::state::punch::Punch::Off;
        frame_at(&mut app, 140, 40);
        let cell = app.mouse.hits.find(Target::Transport(TransportElement::Punch)).unwrap();
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), (cell.x, cell.y), KeyModifiers::NONE);
        assert_eq!(app.nav.punch, phosphor_app::state::punch::Punch::On { pre_roll: 0 });
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('|'));
        assert_eq!(app.nav.punch, phosphor_app::state::punch::Punch::Off);
        assert!(!app.engine.transport.is_punching());
    }
}
