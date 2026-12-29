//! Fades and crossfades on audio clips, the way a player makes them: `f`
//! on a held clip and the mode's keys, `F` to the playhead, `x` across a
//! seam, the engine told each time, one undo step a visit, and a broken
//! join settling back to a plain fade.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use crossterm::event::{KeyCode, KeyModifiers};

    use phosphor_core::fade::{Fade, FadeShape};
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::SamplePcm;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_shift, press_with, screen};

    const BEAT: i64 = Transport::PPQ;
    const RATE: f32 = 44_100.0;

    fn status(app: &App) -> String {
        app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default()
    }

    fn pcm(seconds: f32) -> Arc<SamplePcm> {
        Arc::new(SamplePcm { data: vec![0.3; (seconds * RATE) as usize], channels: 1, sample_rate: RATE })
    }

    /// An app with an audio track holding `clips` (start beat, beats, skip
    /// frames) of one take, the cursor on the first, nothing held.
    fn app_with(clips: &[(i64, i64, i64)]) -> (App, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.create_audio_track();
        let track = app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
        let take = pcm(20.0);
        for &(at, beats, skip) in clips {
            let audio = AudioClip::of_take(AudioTake { path: PathBuf::from("t.wav"), pcm: Some(Arc::clone(&take)), skip });
            app.place_clip(track, Clip::of_audio(at * BEAT, beats * BEAT, audio));
        }
        app.nav.track_cursor = track;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        let _ = app.drain_mixer_commands();
        (app, track)
    }

    fn fades(app: &App, track: usize, clip: usize) -> phosphor_core::fade::ClipFades {
        app.nav.tracks[track].clips[clip].audio.as_ref().unwrap().fades
    }

    /// What the engine was last told the clip's fades are.
    fn sent_fades(app: &mut App, clip: usize) -> Option<phosphor_core::fade::ClipFades> {
        app.drain_mixer_commands().into_iter().rev().find_map(|c| match c {
            MixerCommand::SetClipAudio { clip_index, audio: Some(a), .. } if clip_index == clip => Some(a.fades),
            _ => None,
        })
    }

    #[test]
    fn the_fades_mode_sets_both_ends_and_their_shapes_as_one_undo_step() {
        let (mut app, track) = app_with(&[(0, 8, 0)]);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        assert!(app.nav.fade_mode.is_some());
        assert!(screen(&app, 140, 40).contains("-- FADES --"), "no mode tag");
        let step = app.key_place(0, 1);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(fades(&app, track, 0).fade_in.ticks, app.key_place(step, 1));
        assert!(status(&app).starts_with("fade in "), "{}", status(&app));
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(fades(&app, track, 0).fade_in.shape, FadeShape::EqualPower);
        press_shift(&mut app, 'H');
        let end = 8 * BEAT;
        assert_eq!(fades(&app, track, 0).fade_out.ticks, end - app.key_place(end, -1));
        // j/k now turn the end H moved.
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(fades(&app, track, 0).fade_out.shape, FadeShape::SCurve);
        assert_eq!(sent_fades(&mut app, 0), Some(fades(&app, track, 0)), "the engine was not told");
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.fade_mode.is_none() && app.nav.element_locked, "Esc let go of the clip too");
        // The whole visit is one step.
        app.perform_undo();
        assert!(!fades(&app, track, 0).any(), "one undo did not take the visit back");
        app.perform_redo();
        assert_eq!(fades(&app, track, 0).fade_out.shape, FadeShape::SCurve);
    }

    #[test]
    fn a_fade_never_goes_past_the_other_and_backspace_clears_it() {
        let (mut app, track) = app_with(&[(0, 2, 0)]);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press_shift(&mut app, 'H');
        let out = fades(&app, track, 0).fade_out.ticks;
        for _ in 0..200 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(fades(&app, track, 0).fade_in.ticks, 2 * BEAT - out, "the fade-in ran over the fade-out");
        // l put the focus on the fade-in: Backspace clears that one.
        press(&mut app, KeyCode::Backspace);
        assert!(!fades(&app, track, 0).fade_in.is_on());
        assert_eq!(fades(&app, track, 0).fade_out.ticks, out, "Backspace cleared the end not in focus");
        // Shortened to nothing, and once more: it says how to make one.
        for _ in 0..50 {
            press_shift(&mut app, 'L');
        }
        assert!(!fades(&app, track, 0).fade_out.is_on());
        assert!(status(&app).contains("H lengthens"), "{}", status(&app));
    }

    /// Two pieces of one take with room on both sides: `x` crosses them,
    /// equal power, centred; the left clip's fade-out end is that same
    /// crossfade; pulled apart, it is a plain fade-in again.
    #[test]
    fn x_crosses_two_clips_and_pulling_them_apart_leaves_a_fade_in() {
        // The right piece moved a beat later in the take: not seamless.
        let (mut app, track) = app_with(&[(0, 4, 0), (4, 4, 5 * 22_050)]);
        app.nav.track_element = TrackElement::Clip(1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('x'));
        let f = fades(&app, track, 1);
        assert!(f.cross && f.fade_in == Fade { ticks: BEAT, shape: FadeShape::EqualPower }, "{f:?}");
        assert!(status(&app).starts_with("crossfade 1 beat"), "{}", status(&app));
        assert!(sent_fades(&mut app, 1).is_some_and(|f| f.cross), "the engine was not told");
        // Lengthened from the left clip's fade-out end: H.
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press_shift(&mut app, 'H');
        assert!(fades(&app, track, 1).fade_in.ticks > BEAT, "H did not lengthen the crossfade");
        assert!(!fades(&app, track, 0).fade_out.is_on(), "the crossfade was written as a fade-out");
        press(&mut app, KeyCode::Esc);
        // The right clip moved away and let go: its crossfade is a fade-in
        // again.
        press(&mut app, KeyCode::Esc);
        app.nav.track_element = TrackElement::Clip(1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Esc);
        let f = fades(&app, track, 1);
        assert!(!f.cross && f.fade_in.is_on(), "{f:?}");
        assert!(sent_fades(&mut app, 1).is_some_and(|f| !f.cross), "the engine still crosses");
    }

    /// A crossfade grows only as far as the audio hidden past the two
    /// clips' edges reaches — here four beats each side — and says so when
    /// it is held there; its length never reads past it.
    #[test]
    fn a_crossfade_stops_where_the_hidden_audio_does() {
        let (mut app, track) = app_with(&[(0, 4, 0), (4, 4, 5 * 22_050)]);
        app.nav.track_element = TrackElement::Clip(1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('x'));
        for _ in 0..64 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(fades(&app, track, 1).fade_in.ticks, 8 * BEAT, "the crossfade ran past its hidden audio");
        assert_eq!(status(&app), "longest fade \u{b7} no more hidden audio under the clips");
        press(&mut app, KeyCode::Char('h'));
        assert!(status(&app).starts_with("crossfade 1 bar 3"), "{}", status(&app));
        assert!(status(&app).chars().count() <= 60);
    }

    #[test]
    fn x_says_why_when_it_cannot_cross() {
        // The razor's two halves, untouched.
        let (mut app, _) = app_with(&[(0, 4, 0), (4, 4, 4 * 22_050)]);
        app.nav.track_element = TrackElement::Clip(1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(status(&app), "these pieces already join seamlessly");
        // And the first clip's start has nothing before it.
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(status(&app), "no clip ends where this one starts");
    }

    #[test]
    fn shift_f_fades_to_the_playhead_from_the_nearer_end() {
        let (mut app, track) = app_with(&[(0, 8, 0)]);
        press(&mut app, KeyCode::Enter);
        app.engine.transport.set_position(BEAT * 3 / 2);
        press_shift(&mut app, 'F');
        assert_eq!(fades(&app, track, 0).fade_in.ticks, BEAT * 3 / 2);
        app.engine.transport.set_position(BEAT * 7);
        press_shift(&mut app, 'F');
        assert_eq!(fades(&app, track, 0).fade_out.ticks, BEAT);
        app.engine.transport.set_position(BEAT * 9);
        press_shift(&mut app, 'F');
        assert_eq!(status(&app), "put the playhead inside the clip first");
    }

    /// Several clips selected: one fade length on all of them.
    #[test]
    fn a_fade_set_on_one_of_several_selected_is_set_on_all() {
        let (mut app, track) = app_with(&[(0, 4, 0), (8, 4, 0), (16, 4, 0)]);
        app.nav.mark_clips(&[(track, 1), (track, 2)]);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('l'));
        let ticks = fades(&app, track, 0).fade_in.ticks;
        assert!(ticks > 0);
        assert!((1..3).all(|c| fades(&app, track, c).fade_in.ticks == ticks), "the others did not take it");
        app.perform_undo();
        assert!((0..3).all(|c| !fades(&app, track, c).any()), "one undo did not take back all three");
    }

    /// A fade on a clip of notes is said to be for audio, and the mode
    /// never opens.
    #[test]
    fn a_clip_of_notes_has_no_fades() {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.tracks.iter().position(|t| !t.is_bus()).unwrap();
        app.place_clip(track, Clip::of_notes(0, 4 * BEAT, vec![phosphor_core::clip::NoteSnapshot::new(60, 100, 0, BEAT)]));
        app.nav.track_cursor = track;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        assert!(app.nav.fade_mode.is_none());
        assert_eq!(status(&app), "fades are for audio clips");
    }

    /// The fade-in's handle is the clip's top-left cell: dragged two beats
    /// along, the fade-in is two beats — what `l` twice on a beat grid
    /// makes — as one undo step; then its handle sits at the knee, and the
    /// fade-out's handle dragged in from the top-right corner.
    #[test]
    fn dragging_the_fade_handles_sets_their_lengths() {
        use crate::test_mouse::{frame, mouse};
        use crate::test_mouse_edit::beats_along;
        use crate::ui::hit::{Edge, Target};
        use crossterm::event::{MouseButton, MouseEventKind};
        let (mut app, track) = app_with(&[(0, 16, 0)]);
        // Held for editing: a clip with no fades shows its handles only then.
        press(&mut app, KeyCode::Enter);
        frame(&mut app);
        let handle = |app: &App, edge| app.mouse.hits.find(Target::FadeHandle(track, 0, edge)).expect("no fade handle");
        let at = handle(&app, Edge::Left);
        let body = app.mouse.hits.find(Target::Track(track, TrackElement::Clip(0))).unwrap();
        assert_eq!((at.x, at.y), (body.x, body.y), "the fade-in's handle is not the top-left cell");
        let to = beats_along(&app, at.x, 2);
        let steps = crate::test_mouse_edit::steps(&app);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (at.x, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (at.x + 1, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (to, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (to, at.y), KeyModifiers::NONE);
        frame(&mut app);
        assert_eq!(fades(&app, track, 0).fade_in.ticks, 2 * BEAT);
        assert_eq!(crate::test_mouse_edit::steps(&app), steps + 1, "the drag was not one step");
        assert!(handle(&app, Edge::Left).x > at.x, "the handle did not move to the knee");
        let out = handle(&app, Edge::Right);
        let from = beats_along(&app, out.x, -3);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (out.x, out.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (from, out.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (from, out.y), KeyModifiers::NONE);
        assert!(fades(&app, track, 0).fade_out.ticks >= 2 * BEAT, "{:?}", fades(&app, track, 0));
        app.perform_undo();
        assert!(!fades(&app, track, 0).fade_out.is_on());
        // Esc mid-drag takes the drag back.
        frame(&mut app);
        let at = handle(&app, Edge::Right);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (at.x, at.y), KeyModifiers::NONE);
        let to = beats_along(&app, at.x, -4);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (to, at.y), KeyModifiers::NONE);
        assert!(fades(&app, track, 0).fade_out.is_on());
        press(&mut app, KeyCode::Esc);
        assert!(!fades(&app, track, 0).fade_out.is_on(), "Esc did not call the drag off");
    }

    /// A razor cut tells the engine the run its pieces play in, and moving
    /// a piece away tells it the run is gone — the audio thread reads runs,
    /// never walks them.
    #[test]
    fn the_engine_is_told_each_run_when_the_clips_change() {
        let (mut app, _) = app_with(&[(0, 8, 0)]);
        press(&mut app, KeyCode::Enter);
        app.engine.transport.set_position(4 * BEAT);
        press_shift(&mut app, 'S');
        let runs = |sent: Vec<MixerCommand>| -> Vec<(usize, bool)> {
            sent.into_iter()
                .filter_map(|c| match c {
                    MixerCommand::SetClipRun { clip_index, run, .. } => Some((clip_index, run.is_some())),
                    _ => None,
                })
                .collect()
        };
        let told = runs(app.drain_mixer_commands());
        assert!(told.contains(&(0, true)) && told.contains(&(1, true)), "the cut's pieces were not told their run: {told:?}");
        // The right piece moved off: both alone again.
        press(&mut app, KeyCode::Esc);
        app.nav.track_element = TrackElement::Clip(1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('l'));
        let told = runs(app.drain_mixer_commands());
        assert!(told.contains(&(0, false)) && told.contains(&(1, false)), "the broken run was not taken back: {told:?}");
    }

    /// The mouse only adds: a clip with no fades, not held, has no fade
    /// handles, and its top corners move it as they always did. Held, it
    /// shows them; with a fade, the fade keeps its handle at its knee.
    #[test]
    fn an_unheld_clip_without_fades_moves_by_its_corners_as_before() {
        use crate::test_mouse::{frame, mouse};
        use crate::test_mouse_edit::beats_along;
        use crate::ui::hit::{Edge, Target};
        use crossterm::event::{MouseButton, MouseEventKind};
        let (mut app, track) = app_with(&[(0, 8, 0)]);
        frame(&mut app);
        for edge in [Edge::Left, Edge::Right] {
            assert!(app.mouse.hits.find(Target::FadeHandle(track, 0, edge)).is_none(), "a handle on an unfaded clip");
        }
        let body = app.mouse.hits.find(Target::Track(track, TrackElement::Clip(0))).unwrap();
        let to = beats_along(&app, body.x, 2);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (body.x, body.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (to, body.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (to, body.y), KeyModifiers::NONE);
        assert_eq!(app.nav.tracks[track].clips[0].start_tick, 2 * BEAT, "the top corner no longer moves the clip");
        assert!(!fades(&app, track, 0).any(), "the top corner faded");
        app.perform_undo();
        // Held: both handles, at the corners.
        press(&mut app, KeyCode::Enter);
        frame(&mut app);
        let at = app.mouse.hits.find(Target::FadeHandle(track, 0, Edge::Left)).expect("no handle on the held clip");
        assert_eq!((at.x, at.y), (body.x, body.y));
        assert!(app.mouse.hits.find(Target::FadeHandle(track, 0, Edge::Right)).is_some());
        // A fade-out made, let go: its handle stays, at its knee, not the
        // corner; the fade-in's corner moves the clip again.
        press(&mut app, KeyCode::Char('f'));
        press_shift(&mut app, 'H');
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        frame(&mut app);
        assert!(app.mouse.hits.find(Target::FadeHandle(track, 0, Edge::Left)).is_none());
        let knee = app.mouse.hits.find(Target::FadeHandle(track, 0, Edge::Right)).expect("the fade lost its handle");
        assert!(knee.x < body.right() - 1, "the handle is at the corner, not the knee");
    }

    /// One drag that takes a clip off its crossfade and back again keeps
    /// it, and so does a held run of keys.
    #[test]
    fn away_and_back_in_one_gesture_keeps_the_crossfade() {
        use crate::test_mouse::{frame, mouse};
        use crate::test_mouse_edit::beats_along;
        use crate::ui::hit::Target;
        use crossterm::event::{MouseButton, MouseEventKind};
        let (mut app, track) = app_with(&[(0, 8, 0), (8, 8, 10 * 22_050)]);
        app.nav.track_element = TrackElement::Clip(1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        // Keys: off a beat, back a beat, let go.
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Esc);
        assert!(fades(&app, track, 1).cross, "a run of keys lost the crossfade");
        // The mouse: carried two beats off and back in one drag.
        app.nav.track_selected = false;
        frame(&mut app);
        let body = app.mouse.hits.find(Target::Track(track, TrackElement::Clip(1))).unwrap();
        let grab = (body.x + 3, body.y + 1);
        let away = beats_along(&app, grab.0, 2);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), grab, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (away, grab.1), KeyModifiers::NONE);
        frame(&mut app);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), grab, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), grab, KeyModifiers::NONE);
        assert_eq!(app.nav.tracks[track].clips[1].start_tick, 8 * BEAT);
        assert!(fades(&app, track, 1).cross, "a drag away and back lost the crossfade");
        // Let go apart, it is a fade-in.
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Esc);
        assert!(!fades(&app, track, 1).cross);
    }

    /// The held audio clip's words say both its fades and its sync, at the
    /// smallest screen and wider.
    #[test]
    fn the_held_clip_names_fades_and_sync_at_sixty_columns() {
        let (mut app, _) = app_with(&[(0, 8, 0)]);
        press(&mut app, KeyCode::Enter);
        let said = status(&app);
        assert!(said.contains("f fades") && said.contains("w sync") && said.chars().count() <= 60, "{said}");
        app.status_message = None;
        for (w, h) in [(60, 16), (140, 40)] {
            let bar = screen(&app, w, h);
            let last = bar.lines().last().unwrap_or_default();
            assert!(last.contains("f\u{b7}fades") && last.contains("w\u{b7}sync"), "{w}x{h}: {last}");
        }
    }

    /// A crossfade's handle is the seam's top cell, and widens both ways.
    #[test]
    fn dragging_a_crossfades_handle_widens_it_both_ways() {
        use crate::test_mouse::{frame, mouse};
        use crate::test_mouse_edit::beats_along;
        use crate::ui::hit::{Edge, Target};
        use crossterm::event::{MouseButton, MouseEventKind};
        let (mut app, track) = app_with(&[(0, 8, 0), (8, 8, 10 * 22_050)]);
        app.nav.track_element = TrackElement::Clip(1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        frame(&mut app);
        assert!(app.mouse.hits.find(Target::FadeHandle(track, 0, Edge::Right)).is_none(), "the left clip has a handle of its own on a crossfade");
        let at = app.mouse.hits.find(Target::FadeHandle(track, 1, Edge::Left)).unwrap();
        let to = beats_along(&app, at.x, 2);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (at.x, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (to, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (to, at.y), KeyModifiers::NONE);
        // From the beat it had, two beats along widen it two each way.
        let f = fades(&app, track, 1);
        assert!(f.cross && f.fade_in.ticks == 5 * BEAT, "{f:?}");
        // Dragged back past where it was pressed, through nothing, it stays
        // a crossfade's drag and comes back the same.
        let to_left = beats_along(&app, at.x, -1);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (at.x, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (to_left, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (at.x, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (at.x, at.y), KeyModifiers::NONE);
        let f = fades(&app, track, 1);
        assert!(f.cross && f.fade_in.ticks == 5 * BEAT, "{f:?}");
    }

    /// A clip running past the right of the lanes: pressing its crossfade
    /// handle selects it without turning the lanes to show all of it, so
    /// the handle stays under the pointer and the drag means what it shows.
    #[test]
    fn a_long_clips_handle_stays_under_the_pointer() {
        use crate::test_mouse::{frame, mouse};
        use crate::test_mouse_edit::beats_along;
        use crate::ui::hit::{Edge, Target};
        use crossterm::event::{MouseButton, MouseEventKind};
        let (mut app, track) = app_with(&[(0, 8, 0), (8, 200, 10 * 22_050)]);
        let take_crossing = |app: &mut App| {
            let a = app.nav.tracks[track].clips[1].audio.as_mut().unwrap();
            a.fades.cross = true;
            a.fades.fade_in = Fade { ticks: BEAT, shape: FadeShape::EqualPower };
        };
        take_crossing(&mut app);
        app.nav.track_selected = false;
        frame(&mut app);
        let at = app.mouse.hits.find(Target::FadeHandle(track, 1, Edge::Left)).expect("no seam handle");
        let first = app.nav.timeline;
        // A whole bar along: on the grid at any zoom this one shows.
        let to = beats_along(&app, at.x, 4);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (at.x, at.y), KeyModifiers::NONE);
        frame(&mut app);
        assert_eq!(app.nav.timeline, first, "the press turned the lanes");
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (to, at.y), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (to, at.y), KeyModifiers::NONE);
        // A beat long when pressed, a bar's drag widens it a bar each way.
        assert_eq!(fades(&app, track, 1).fade_in.ticks, 9 * BEAT, "both ways from the seam");
    }

    /// The mode, its tag and its keys at the smallest screen, and the
    /// shape's use first on the hint bar.
    #[test]
    fn the_mode_draws_at_the_smallest_screen() {
        let (mut app, _) = app_with(&[(0, 8, 0)]);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('f'));
        press(&mut app, KeyCode::Char('l'));
        press_with(&mut app, KeyCode::Up, KeyModifiers::NONE);
        let small = screen(&app, 60, 16);
        assert!(small.contains("FADES"), "{small}");
        // The hints, once the message has gone.
        app.status_message = None;
        let big = screen(&app, 140, 40);
        assert!(big.contains("equal power") && big.contains("smooth, holds level"), "{big}");
    }
}
