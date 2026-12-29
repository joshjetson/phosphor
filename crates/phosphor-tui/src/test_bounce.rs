//! Bounce, driven through the real App with the real keys: `b` renders a
//! track on its own thread and lays its audio on a new audio track under
//! it, muting it; `u` takes all of that back and Ctrl+R puts it back
//! without rendering; `B` asks and replaces the track; a save keeps the
//! audio and an open plays it.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::project::TrackKind;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{Clip, InstrumentType, Pane};
    use crate::test_support::{press, press_ctrl, press_shift, screen};

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    /// A synth through a delay with a chord in bars 1 and 3, faded and
    /// panned, saved at `dir/song.phos`, the cursor on it in the tracks
    /// pane.
    fn song(dir: &std::path::Path) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        for bar in [0i64, 2] {
            let notes = [60u8, 64, 67].iter().map(|&note| NoteSnapshot::new(note, 100, 0, 1920)).collect();
            let mut clip = Clip::of_notes(bar * 3840, 3840, notes);
            clip.number = app.nav.tracks[0].clips.len() + 1;
            app.nav.tracks[0].clips.push(clip);
        }
        app.nav.tracks[0].volume = 0.5;
        app.nav.tracks[0].pan = 0.25;
        app.resync_track_clips_to_audio(0, 0);
        assert!(app.do_save(&dir.join("song.phos").display().to_string()));
        app.nav.track_selected = false;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = 0;
        app
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-bounce-ui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// As the main loop would: poll until the bounce is done.
    fn wait(app: &mut App) {
        for _ in 0..4000 {
            app.poll_bounce();
            if app.bounce_job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the bounce never finished");
    }

    /// b: a new audio track right under the synth, on its strip, with a
    /// clip for each clip; the synth muted. u takes both back in one step;
    /// Ctrl+R puts them back without rendering. A save keeps the audio and
    /// an open plays it.
    #[test]
    fn b_bounces_to_a_new_track_and_undo_takes_it_back() {
        let dir = scratch("journey");
        let mut app = song(&dir);
        let before = app.nav.tracks.len();
        press(&mut app, KeyCode::Char('b'));
        assert!(app.bounce_job.is_some(), "b did not start a bounce: {}", status(&app));
        assert!(status(&app).starts_with("bouncing synth"), "{}", status(&app));
        wait(&mut app);
        assert_eq!(status(&app), "'synth' bounced to 'synth-au' \u{00b7} synth muted \u{00b7} u undoes");
        assert!(status(&app).chars().count() <= 60);
        assert_eq!(app.nav.tracks.len(), before + 1);
        let (synth, audio) = (&app.nav.tracks[0], &app.nav.tracks[1]);
        assert!(synth.muted, "the source was not muted");
        assert_eq!(audio.kind, TrackKind::Audio);
        assert_eq!(audio.name, "synth-au");
        assert_eq!((audio.volume, audio.pan, audio.muted, audio.armed), (0.5, 0.25, false, false));
        assert_eq!(audio.clips.iter().map(|c| c.start_tick).collect::<Vec<_>>(), vec![0, 2 * 3840]);
        let take = audio.clips[0].audio.as_ref().unwrap().active_take().unwrap().clone();
        assert!(dir.join(&take.path).is_file(), "the audio was not written beside the song");
        assert!(screen(&app, 120, 30).contains("synth-au"));

        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks.len(), before, "u did not take the audio track away");
        assert!(!app.nav.tracks[0].muted, "u did not unmute the source");
        press_ctrl(&mut app, 'r');
        assert!(app.bounce_job.is_none(), "redo rendered again");
        assert_eq!(app.nav.tracks.len(), before + 1);
        assert!(app.nav.tracks[0].muted);
        assert_eq!(app.nav.tracks[1].clips[0].audio.as_ref().unwrap().active_take(), Some(&take), "redo brought other audio");

        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        let mut again = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        again.do_load(&path.display().to_string());
        let reopened = again.nav.tracks.iter().find(|t| t.name == "synth-au").expect("the bounce did not survive a save");
        assert!(reopened.clips[0].audio.as_ref().is_some_and(|a| !a.is_missing()), "the bounced audio did not load");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// After a bounce, and after its undo and redo, the roll shows the
    /// track the cursor is on — not the track that was last in the list,
    /// where the new track was made before it moved under its source.
    #[test]
    fn the_roll_shows_the_bounced_track_not_the_last_one() {
        let dir = scratch("roll");
        let mut app = song(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        let last = app.nav.track_cursor;
        app.nav.tracks[last].clips.push(Clip::of_notes(0, 3840, vec![NoteSnapshot::new(48, 100, 0, 960)]));
        app.resync_track_clips_to_audio(last, 0);
        app.nav.track_selected = false;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = 0;
        press(&mut app, KeyCode::Char('b'));
        wait(&mut app);
        let shown = |app: &App| app.nav.clip_view_target.map(|(t, _)| t);
        assert_eq!(app.nav.tracks[app.nav.track_cursor].name, "synth-au");
        assert_eq!(shown(&app), Some(app.nav.track_cursor), "the roll shows another track than the cursor's");
        press(&mut app, KeyCode::Char('u'));
        press_ctrl(&mut app, 'r');
        assert_eq!(shown(&app), Some(app.nav.track_cursor), "after redo the roll shows another track than the cursor's");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A bounce in place whose name is taken says the name it got: the
    /// message and the row agree.
    #[test]
    fn a_bounce_in_place_names_the_track_it_made() {
        let dir = scratch("place-name");
        let mut app = song(&dir);
        press(&mut app, KeyCode::Char('b'));
        wait(&mut app);
        assert_eq!(app.nav.tracks[1].name, "synth-au");
        app.nav.track_selected = false;
        app.nav.track_cursor = 0;
        press_shift(&mut app, 'B');
        press(&mut app, KeyCode::Char('y'));
        wait(&mut app);
        assert_eq!(app.nav.tracks[0].name, "synt-au2");
        assert_eq!(status(&app), "'synth' bounced to audio track 'synt-au2' \u{00b7} u undoes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// B asks, then the track is its audio; u brings the instrument back.
    #[test]
    fn capital_b_bounces_in_place() {
        let dir = scratch("place");
        let mut app = song(&dir);
        let before = app.nav.tracks.len();
        press_shift(&mut app, 'B');
        assert!(app.nav.confirm_modal.open, "B did not ask");
        assert_eq!(app.nav.confirm_modal.message, "Replace 'synth' with its audio?  y/n");
        press(&mut app, KeyCode::Char('y'));
        wait(&mut app);
        assert_eq!(app.nav.tracks.len(), before);
        assert_eq!(app.nav.tracks[0].kind, TrackKind::Audio);
        assert_eq!(app.nav.tracks[0].name, "synth-au");
        assert!(status(&app).starts_with("'synth' bounced to audio track 'synth-au'"), "{}", status(&app));
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks.len(), before);
        assert_eq!(app.nav.tracks[0].instrument_type, Some(InstrumentType::Synth), "u did not bring the synth back");
        assert_eq!(app.nav.tracks[0].clips.len(), 2);
        // A bounce in place of a bounce keeps its name: it is the one it
        // replaces.
        press(&mut app, KeyCode::Char('b'));
        wait(&mut app);
        app.nav.track_selected = false;
        app.nav.track_cursor = 1;
        press_shift(&mut app, 'B');
        press(&mut app, KeyCode::Char('y'));
        wait(&mut app);
        assert_eq!(app.nav.tracks[1].name, "synth-au", "the bounce in place took a new name");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// b on a clip bounces that clip only.
    #[test]
    fn b_on_a_clip_bounces_that_clip() {
        let dir = scratch("clip");
        let mut app = song(&dir);
        app.nav.track_selected = true;
        app.nav.track_element = crate::state::TrackElement::Clip(1);
        press(&mut app, KeyCode::Char('b'));
        wait(&mut app);
        assert!(status(&app).starts_with("1 clip to 'synth-au'"), "{}", status(&app));
        assert_eq!(app.nav.tracks[1].clips.len(), 1);
        assert_eq!(app.nav.tracks[1].clips[0].start_tick, 2 * 3840);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Space then capital B does nothing — one Shift from the export's
    /// small b, it would have bounced and muted the track by a slip. The
    /// sheet's bounce row runs on Enter.
    #[test]
    fn space_then_capital_b_never_bounces_and_the_sheet_row_does() {
        let dir = scratch("space");
        let mut app = song(&dir);
        press(&mut app, KeyCode::Char(' '));
        press_shift(&mut app, 'B');
        assert!(app.bounce_job.is_none() && !app.nav.tracks[0].muted, "Space B bounced");
        if app.nav.space_menu.open {
            press(&mut app, KeyCode::Esc);
        }
        let row = phosphor_app::state::SPACE_ACTIONS.iter().position(|(k, ..)| *k == phosphor_app::state::BOUNCE_ROW).unwrap();
        press(&mut app, KeyCode::Char(' '));
        app.nav.space_menu.cursor = row;
        press(&mut app, KeyCode::Enter);
        assert!(app.bounce_job.is_some(), "Enter on the bounce row did not bounce: {}", status(&app));
        wait(&mut app);
        assert!(app.nav.tracks[0].muted);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A soloed track bounced: the audio takes the solo, so the mix still
    /// plays what it played alone; undo leaves the solo where it was.
    #[test]
    fn a_soloed_track_bounced_keeps_its_solo_on_the_audio() {
        let dir = scratch("solo");
        let mut app = song(&dir);
        press(&mut app, KeyCode::Char('s'));
        assert!(app.nav.tracks[0].soloed);
        press(&mut app, KeyCode::Char('b'));
        wait(&mut app);
        assert!(app.nav.tracks[1].soloed, "the audio lost the solo: the mix goes silent");
        let handle = app.nav.tracks[1].handle.clone().unwrap();
        assert!(handle.config.is_soloed(), "the engine was not told the audio is soloed");
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[0].soloed && !app.nav.tracks[0].muted, "undo did not leave the solo as it was");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A source playing a mute lane: the bounce's mute overrides it, and
    /// `u` gives the lane its control back.
    #[test]
    fn undo_gives_a_mute_lane_back_its_control() {
        use phosphor_app::envelope::Param;
        let dir = scratch("lane");
        let mut app = song(&dir);
        let at = phosphor_app::envelope::show_param(&mut app.nav.tracks[0], Param::Mute).unwrap();
        app.nav.tracks[0].automation.get_mut(at).unwrap().write(0, 0.0);
        app.follow_automation();
        assert!(!app.nav.any_lane_overridden());
        press(&mut app, KeyCode::Char('b'));
        wait(&mut app);
        app.follow_automation();
        press(&mut app, KeyCode::Char('u'));
        app.follow_automation();
        assert!(!app.nav.any_lane_overridden(), "undo left the mute lane overridden: {}", status(&app));
        assert!(!app.nav.tracks[0].muted);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Esc on the row asks, and a cancelled bounce changes nothing; a
    /// return, an empty track and an unsaved song say why not.
    #[test]
    fn esc_cancels_and_refusals_say_why() {
        let dir = scratch("cancel");
        let mut app = song(&dir);
        for bar in 3..300i64 {
            app.nav.tracks[0].clips.push(Clip::of_notes(bar * 3840, 3840, vec![NoteSnapshot::new(60, 100, 0, 960)]));
        }
        let before = app.nav.tracks.len();
        press(&mut app, KeyCode::Char('b'));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.confirm_modal.open, "Esc stopped the bounce without asking");
        press(&mut app, KeyCode::Char('y'));
        wait(&mut app);
        assert_eq!(status(&app), "bounce cancelled \u{00b7} nothing changed");
        assert_eq!(app.nav.tracks.len(), before);
        assert!(!app.nav.tracks[0].muted);

        let ret = app.nav.tracks.iter().position(|t| t.return_slot().is_some()).unwrap();
        app.nav.track_cursor = ret;
        press(&mut app, KeyCode::Char('b'));
        assert!(status(&app).starts_with("returns can't bounce"), "{}", status(&app));

        let mut fresh = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        fresh.create_instrument_track(InstrumentType::Synth);
        fresh.nav.track_selected = false;
        fresh.nav.focused_pane = Pane::Tracks;
        fresh.nav.track_cursor = 0;
        press(&mut fresh, KeyCode::Char('b'));
        assert!(status(&fresh).starts_with("save the song first"), "{}", status(&fresh));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
