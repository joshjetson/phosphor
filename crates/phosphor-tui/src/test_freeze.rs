//! Freeze, driven through the real App with the real keys: `F` renders a
//! track on its own thread and it plays its frozen audio; an edit asks to
//! unfreeze; `u` unfreezes and Ctrl+R freezes again without rendering; the
//! song keeps it across a save and an open, and a missing file plays live.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{Clip, InstrumentType, Pane};
    use crate::test_support::{press, press_ctrl, press_shift, screen};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    /// A synth with a chord in each of `bars` bars, saved at
    /// `dir/song.phos`, the cursor on it in the tracks pane.
    fn song(dir: &std::path::Path, bars: i64) -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        for bar in 0..bars {
            let notes = [60u8, 64, 67]
                .iter()
                .map(|&note| NoteSnapshot { note, velocity: 100, start_tick: 0, duration_ticks: 1920, muted: false })
                .collect();
            let mut clip = Clip::of_notes(bar * 3840, 3840, notes);
            clip.number = bar as usize + 1;
            app.nav.tracks[0].clips.push(clip);
        }
        assert!(app.do_save(&dir.join("song.phos").display().to_string()));
        app.nav.track_selected = false;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = 0;
        app
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-freeze-ui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// As the main loop would: poll until the freeze is done.
    fn wait(app: &mut App) {
        for _ in 0..4000 {
            app.poll_freeze();
            if app.freeze_job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the freeze never finished");
    }

    /// F freezes: the engine plays the audio, the row says `frz`; u
    /// unfreezes and the engine plays the instrument; Ctrl+R freezes again
    /// with the same audio.
    #[test]
    fn f_freezes_and_undo_unfreezes() {
        let dir = scratch("journey");
        let mut app = song(&dir, 1);
        let _ = app.drain_mixer_commands();
        press_shift(&mut app, 'F');
        assert!(app.freeze_job.is_some(), "F did not start a freeze: {}", status(&app));
        assert!(status(&app).starts_with("freezing synth"), "{}", status(&app));
        wait(&mut app);
        assert!(status(&app).starts_with("synth frozen"), "{}", status(&app));
        let frozen = app.nav.tracks[0].frozen.clone().expect("the track is frozen");
        assert!(dir.join(&frozen.path).is_file());
        let id = app.nav.tracks[0].mixer_id.unwrap();
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { track_id, region: Some(_) } if *track_id == id)));
        assert!(screen(&app, 120, 30).contains("frz"), "the row does not say frz");

        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[0].frozen.is_none(), "u did not unfreeze");
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: None, .. })));
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.tracks[0].frozen.as_ref(), Some(&frozen), "redo froze with other audio");
        assert!(app.freeze_job.is_none(), "redo rendered again");

        // F on the frozen track unfreezes it.
        press_shift(&mut app, 'F');
        assert!(app.nav.tracks[0].frozen.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An edit reaching a frozen track asks to unfreeze it; the mix stays
    /// live; yes unfreezes.
    #[test]
    fn an_edit_on_a_frozen_track_asks_to_unfreeze() {
        let dir = scratch("edit");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        // The fader is mix, not music: it moves without a question.
        press(&mut app, KeyCode::Char('m'));
        assert!(app.nav.tracks[0].muted && !app.nav.confirm_modal.open);
        press(&mut app, KeyCode::Char('m'));
        // Into the clip: asked.
        press(&mut app, KeyCode::Enter);
        app.nav.track_element = crate::state::TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "opening a frozen clip did not ask");
        assert!(app.nav.confirm_modal.message.contains("unfreeze"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.tracks[0].frozen.is_none(), "yes did not unfreeze");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Esc stops a freeze, and nothing is written.
    #[test]
    fn esc_cancels_a_freeze() {
        let dir = scratch("cancel");
        let mut app = song(&dir, 400);
        press_shift(&mut app, 'F');
        press(&mut app, KeyCode::Esc);
        wait(&mut app);
        assert!(app.nav.tracks[0].frozen.is_none());
        assert_eq!(status(&app), "freeze cancelled \u{00b7} nothing written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An unsaved song has nowhere to put the audio, and says so.
    #[test]
    fn an_unsaved_song_says_to_save_first() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_selected = false;
        app.nav.focused_pane = Pane::Tracks;
        press_shift(&mut app, 'F');
        assert!(app.freeze_job.is_none());
        assert!(status(&app).starts_with("save the song first"), "{}", status(&app));
    }

    /// Saved and opened again it is still frozen; with its file gone it
    /// plays live, says so, and is red on its row.
    #[test]
    fn a_frozen_track_is_kept_and_a_missing_file_plays_live() {
        let dir = scratch("session");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));

        let mut back = self::app();
        back.do_load(&path.display().to_string());
        let frozen = back.nav.tracks[0].frozen.clone().expect("the freeze came back");
        assert!(frozen.pcm.is_some());
        let sent = back.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: Some(_), .. })));

        std::fs::remove_file(dir.join(&frozen.path)).unwrap();
        let mut gone = self::app();
        gone.do_load(&path.display().to_string());
        assert!(gone.nav.tracks[0].frozen.as_ref().is_some_and(|f| f.pcm.is_none()));
        assert!(status(&gone).contains("frozen audio missing"), "{}", status(&gone));
        assert!(screen(&gone, 140, 30).contains("frozen audio not found"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
