//! The take editor the way a player uses it: Enter on a sung take's panel,
//! the take listened to, its notes moved with the keys and the mouse,
//! corrected with the card, cut, joined, copied, put back — each one undo
//! step, the clip singing the moves once their render lands, at every size.

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_dsp::sung::{melody, sing, CLEAN};
    use phosphor_plugin::sample::SamplePcm;

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{frame_at, mouse, spot};
    use crate::test_support::{press, press_ctrl, press_shift, screen, settle_stretch, wait_until};
    use crate::ui::hit::Target;

    pub(crate) const RATE: u32 = 48_000;
    const BAR: i64 = Transport::PPQ * 4;

    /// A man's phrase of twelve notes in C major, sung a little off, as a
    /// take.
    pub(crate) fn sung_take() -> Arc<SamplePcm> {
        let sung = sing(&melody(48.0), CLEAN, f64::from(RATE), 7);
        Arc::new(SamplePcm { data: sung.x, channels: 1, sample_rate: RATE as f32 })
    }

    /// An app with an audio track holding the take as a four-bar clip, its
    /// panel open in the clip view with the keys on it.
    fn app() -> (App, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        app.create_audio_track();
        let track = app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
        let take = AudioTake { path: PathBuf::from("vox.wav"), pcm: Some(sung_take()), skip: 0 };
        app.place_clip(track, Clip::of_audio(0, BAR * 4, AudioClip::of_take(take)));
        app.nav.track_cursor = track;
        app.nav.open_clip_view(track, 0);
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        let _ = app.drain_mixer_commands();
        (app, track)
    }

    /// Enter, and the take listened to as the frame loop polls it.
    pub(crate) fn open(app: &mut App) {
        press(app, KeyCode::Enter);
        wait_until("the take was never listened to", || {
            app.poll_pitch();
            app.pitch_listen.is_none()
        });
    }

    fn notes(app: &App, track: usize) -> Option<phosphor_app::retune::TakeNotes> {
        app.nav.tracks[track].clips[0].audio.as_ref()?.take_notes().cloned()
    }

    fn status(app: &App) -> String {
        app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default()
    }

    #[test]
    fn enter_listens_to_the_take_and_shows_its_notes_at_every_size() {
        let (mut app, _) = app();
        press(&mut app, KeyCode::Enter);
        assert!(app.pitch_listen.is_some(), "Enter did not listen to the take");
        assert!(status(&app).contains("listening to the take"), "{}", status(&app));
        wait_until("the take was never listened to", || {
            app.poll_pitch();
            app.pitch_listen.is_none()
        });
        assert!(status(&app).starts_with("12 notes"), "{}", status(&app));
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("-- PITCH --") && shown.contains("PITCH clip 1") && shown.contains("12 notes"), "{shown}");
        assert!(shown.contains("sounds in C major"), "the take's key was not offered: {shown}");
        assert!(shown.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)), "no pitch line drawn");
        for (w, h) in [(60, 16), (61, 17), (80, 24), (20, 5), (200, 60)] {
            let small = screen(&app, w, h);
            if std::env::var("SHOW_PITCH").is_ok() {
                eprintln!("{small}");
            }
            if (w, h) == (60, 16) {
                assert!(small.contains("-- PITCH --"), "the mode tag went at 60x16: {small}");
            }
        }
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.pitch.open.is_none());
        assert!(screen(&app, 140, 40).contains("take 1 of 1"), "Esc did not go back to the panel");
        // Heard once: a second Enter opens at once.
        press(&mut app, KeyCode::Enter);
        assert!(app.pitch_listen.is_none() && app.nav.pitch.open.is_some());
    }

    #[test]
    fn esc_while_listening_keeps_nothing() {
        // A take of its own, so no other test has heard it already.
        let (mut app, track) = app();
        let own = Arc::new(SamplePcm { data: sung_take().data.iter().map(|v| v * 0.5).collect(), channels: 1, sample_rate: RATE as f32 });
        app.nav.tracks[track].clips[0].audio.as_mut().unwrap().takes[0].pcm = Some(Arc::clone(&own));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.pitch.open.is_none(), "Esc did not leave");
        wait_until("the listening never stopped", || {
            app.poll_pitch();
            app.pitch_listen.is_none()
        });
        assert!(notes(&app, track).is_none() && !app.nav.undo_stack.is_changed(), "a listening stopped kept something");
        assert!(phosphor_app::retune::analyses::known(&own).is_none(), "a listening stopped was kept");
    }

    #[test]
    fn keys_move_notes_one_undo_a_run() {
        let (mut app, track) = app();
        open(&mut app);
        assert!(notes(&app, track).is_none(), "listening wrote to the clip");
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('k'));
        }
        assert_eq!(notes(&app, track).unwrap().notes[0].cents, 300.0);
        assert!(status(&app).contains('\u{2192}'), "no readout: {}", status(&app));
        press(&mut app, KeyCode::Char('u'));
        assert!(notes(&app, track).is_none_or(|n| !n.is_moved()), "a held run of k was more than one step");
        press_ctrl(&mut app, 'r');
        assert_eq!(notes(&app, track).unwrap().notes[0].cents, 300.0);
        // The next note, down, finely, an octave; the first as it was.
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char(','));
        press(&mut app, KeyCode::Char('}'));
        let n = notes(&app, track).unwrap();
        assert_eq!((n.notes[0].cents, n.notes[1].cents), (300.0, 1_095.0));
        // Widen to three notes, all up a semitone together.
        press_shift(&mut app, 'L');
        press_shift(&mut app, 'L');
        press(&mut app, KeyCode::Char('k'));
        let n = notes(&app, track).unwrap();
        assert_eq!((n.notes[1].cents, n.notes[2].cents, n.notes[3].cents), (1_195.0, 100.0, 100.0));
        press(&mut app, KeyCode::Backspace);
        let n = notes(&app, track).unwrap();
        assert!(!n.notes[1].is_moved() && !n.notes[3].is_moved() && n.notes[0].is_moved(), "Backspace did not put the picked back");
        // X asks, then every note goes back.
        press_shift(&mut app, 'X');
        assert!(app.nav.confirm_modal.open);
        press(&mut app, KeyCode::Char('y'));
        assert!(!notes(&app, track).unwrap().is_moved());
    }

    #[test]
    fn the_correct_card_moves_every_note_amount_of_the_way_and_esc_puts_them_back() {
        let (mut app, track) = app();
        app.nav.chords = app.nav.chords.clone().keyed(Some(phosphor_app::chords::SongKey::C_MAJOR));
        app.push_chord_map();
        open(&mut app);
        press_shift(&mut app, 'Q');
        assert_eq!(crate::ui::mode_tag(&app.nav).0, "-- CORRECT --");
        // amount 100 → 80: four steps left on its row.
        press(&mut app, KeyCode::Char('j'));
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('h'));
        }
        assert_eq!(app.nav.pitch.correction.amount, 80);
        assert!(notes(&app, track).is_some_and(|n| n.is_moved()), "the card did not play what it would do");
        // u with the card up undoes nothing: the card's notes are not a
        // step yet, and Esc would put back what the undo took.
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.pitch.open.as_ref().unwrap().card.is_some(), "u closed the card");
        assert!(status(&app).contains("esc puts the notes back"), "{}", status(&app));
        press(&mut app, KeyCode::Esc);
        assert!(notes(&app, track).is_none_or(|n| !n.is_moved()), "Esc did not put the notes back");
        assert!(!app.nav.undo_stack.is_changed(), "a card put back left an undo step");
        press_shift(&mut app, 'Q');
        press(&mut app, KeyCode::Enter);
        let n = notes(&app, track).unwrap();
        for note in &n.notes {
            let to = note.centre.round();
            let left = (note.pitch() - to) * 100.0;
            let sung = (note.centre - to) * 100.0;
            assert!((left - 0.2 * sung).abs() < 0.02, "a note sung {sung:+.1}c was left {left:+.1}c");
        }
        press(&mut app, KeyCode::Char('u'));
        assert!(notes(&app, track).is_none_or(|n| !n.is_moved()), "the correction was more than one step");
    }

    #[test]
    fn drift_formant_cut_join_and_paste() {
        let (mut app, track) = app();
        open(&mut app);
        // The long sixth note: drift flat, formant moving.
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('l'));
        }
        press(&mut app, KeyCode::Char('~'));
        press(&mut app, KeyCode::Char('~'));
        press(&mut app, KeyCode::Char('o'));
        let n = notes(&app, track).unwrap().notes[5];
        assert_eq!((n.drift, n.formant), (0.0, false));
        // Copy it, paste onto the seventh; P carries the move too.
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('y'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('p'));
        let n = notes(&app, track).unwrap().notes[6];
        assert_eq!((n.cents, n.drift, n.formant), (0.0, 0.0, false));
        press_shift(&mut app, 'P');
        assert_eq!(notes(&app, track).unwrap().notes[6].cents, 100.0);
        // Cut the seventh in two, then join it back.
        press(&mut app, KeyCode::Char('t'));
        assert_eq!(crate::ui::mode_tag(&app.nav).0, "-- SPLIT --");
        assert!(screen(&app, 140, 40).contains("\u{2502}"), "the cut is not drawn");
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(notes(&app, track).unwrap().notes.len(), 13, "{}", status(&app));
        press(&mut app, KeyCode::Char('g'));
        assert_eq!(notes(&app, track).unwrap().notes.len(), 12);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(notes(&app, track).unwrap().notes.len(), 13, "the join was not one step");
    }

    /// The moves land as a render of the take, which the engine is handed;
    /// the take is never touched, and a note put back plays the take.
    #[test]
    fn the_clip_sings_its_moved_notes_once_the_render_lands() {
        let (mut app, track) = app();
        let take = Arc::clone(app.nav.tracks[track].clips[0].audio.as_ref().unwrap().takes[0].pcm.as_ref().unwrap());
        let before = take.data.clone();
        open(&mut app);
        press(&mut app, KeyCode::Char('k'));
        let _ = app.drain_mixer_commands();
        settle_stretch(&mut app);
        let sent: Vec<Arc<SamplePcm>> = app
            .drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                phosphor_core::mixer::MixerCommand::SetClipAudio { audio: Some(a), .. } => Some(a.pcm),
                _ => None,
            })
            .collect();
        let sung = sent.last().expect("the engine was never handed the sung take");
        assert!(!Arc::ptr_eq(sung, &take) && sung.frames() == take.frames(), "the engine still plays the take");
        assert_eq!(take.data, before, "the take itself changed");
        assert!(screen(&app, 140, 40).contains("1\u{2248}"), "no mark on the clip on the lanes");
        // Put back, the take plays again.
        press(&mut app, KeyCode::Backspace);
        let plays = app.nav.tracks[track].clips[0].audio.as_ref().unwrap().engine().unwrap().pcm;
        assert!(Arc::ptr_eq(&plays, &take), "a note put back did not play the take");
    }

    /// A frozen track asks before a note moves, from a key or the mouse.
    #[test]
    fn a_frozen_track_asks_first() {
        let (mut app, track) = app();
        open(&mut app);
        app.nav.tracks[track].frozen = Some(phosphor_app::freeze::Frozen {
            path: "song.samples/freeze/vox.wav".into(),
            pcm: None,
            map: Arc::new(phosphor_core::tempo_map::TempoMap::default()),
            chords: None,
            sounds_until: 0.0,
            keys: None,
            keys_changed: false,
        });
        press(&mut app, KeyCode::Char('k'));
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.message.contains("frozen"), "{}", app.nav.confirm_modal.message);
        assert!(notes(&app, track).is_none());
    }

    /// A drag on a note moves it a semitone a row, the whole drag one step.
    #[test]
    fn a_note_dragged_up_moves_by_rows() {
        let (mut app, track) = app();
        open(&mut app);
        frame_at(&mut app, 140, 40);
        let at = spot(&app, Target::PitchNote(2));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        assert_eq!(app.nav.pitch.open.as_ref().unwrap().cursor, 2, "the press did not pick the note");
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (at.0, at.1 - 1), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (at.0, at.1 - 2), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (at.0, at.1 - 2), KeyModifiers::NONE);
        assert_eq!(notes(&app, track).unwrap().notes[2].cents, 200.0);
        press(&mut app, KeyCode::Char('u'));
        assert!(notes(&app, track).is_none_or(|n| !n.is_moved()), "the drag was more than one step");
    }

    /// The view as it is moved through, the state each picture shows, for
    /// the window's pictures too.
    pub(crate) fn scene(step: &str) -> App {
        let (mut app, _) = app();
        app.nav.chords = app.nav.chords.clone().keyed(Some(phosphor_app::chords::SongKey::C_MAJOR));
        app.push_chord_map();
        open(&mut app);
        if step == "opened" {
            return app;
        }
        press_shift(&mut app, 'Q');
        press(&mut app, KeyCode::Char('j'));
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('h'));
        }
        if step == "card" {
            return app;
        }
        press(&mut app, KeyCode::Enter);
        for _ in 0..2 {
            press(&mut app, KeyCode::Char('l'));
        }
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('k'));
        if step == "split" {
            press(&mut app, KeyCode::Char('t'));
        }
        app
    }

    /// The pictures for the owner, when `PHOS_SHOTS` names a folder. Run by
    /// hand: `PHOS_SHOTS=dir cargo test -p phosphor-tui pitch_pictures -- --ignored`.
    #[test]
    #[ignore = "writes pictures for review when asked"]
    fn pitch_pictures() {
        let Some(dir) = std::env::var_os("PHOS_SHOTS").map(PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        for step in ["opened", "card", "moved", "split"] {
            let app = scene(step);
            for (w, h) in [(140u16, 40u16), (60, 16)] {
                let bytes = crate::test_support::screen_ansi(&app, w, h);
                std::fs::write(dir.join(format!("pitch-{step}-{w}x{h}.ans")), bytes).unwrap();
            }
        }
    }

    /// A take of chords moves whole, and says why nothing else works.
    #[test]
    fn a_take_of_chords_moves_only_whole() {
        let (mut app, track) = app();
        let hz = [261.63, 329.63, 392.0];
        let data: Vec<f32> = (0..RATE as usize * 3)
            .map(|n| {
                let t = n as f64 / f64::from(RATE);
                (hz.iter().map(|f| (1..=10).map(|k| (std::f64::consts::TAU * f * k as f64 * t).sin() / k as f64).sum::<f64>()).sum::<f64>() * 0.1) as f32
            })
            .collect();
        app.nav.tracks[track].clips[0].audio.as_mut().unwrap().takes[0].pcm = Some(Arc::new(SamplePcm { data, channels: 1, sample_rate: RATE as f32 }));
        open(&mut app);
        assert!(status(&app).contains("plays chords"), "{}", status(&app));
        assert!(screen(&app, 140, 40).contains("can't be pulled apart"));
        press(&mut app, KeyCode::Char('k'));
        let n = notes(&app, track).unwrap();
        assert!(n.chords && n.notes.len() == 1 && n.notes[0].cents == 100.0);
        press_shift(&mut app, 'Q');
        assert!(app.nav.pitch.open.as_ref().unwrap().card.is_none(), "the card opened on chords");
        assert!(status(&app).contains("whole take"), "{}", status(&app));
    }
}
