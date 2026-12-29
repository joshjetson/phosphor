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
                .map(|&note| NoteSnapshot::new(note, 100, 0, 1920))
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
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { track_id, region: Some(_), .. } if *track_id == id)));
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
        assert!(app.nav.confirm_modal.open, "Esc stopped the freeze without asking");
        press(&mut app, KeyCode::Char('y'));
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

    /// Song-wide edits are refused only where they would move a frozen
    /// track's notes, and say which track: the loop editor's cut over the
    /// frozen bar is refused, over an empty stretch it goes ahead.
    #[test]
    fn arranging_is_refused_only_over_frozen_music() {
        let dir = scratch("range");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        app.nav.loop_editor.set_region(0, 3840);
        app.cut_loop_section();
        assert_eq!(status(&app), "'synth' is frozen \u{00b7} F on it unfreezes it");
        assert!(!app.nav.tracks[0].clips[0].notes.is_empty(), "the refused cut took the notes");
        app.nav.loop_editor.set_region(4 * 3840, 5 * 3840);
        app.cut_loop_section();
        assert!(!status(&app).contains("frozen"), "a cut away from the frozen music was refused: {}", status(&app));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// In a frozen track's piano roll the cursor keys just move; Enter and
    /// the edit keys ask.
    #[test]
    fn moving_about_a_frozen_clip_does_not_ask() {
        let dir = scratch("moves");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = crate::state::ClipTab::PianoRoll;
        for key in [KeyCode::Char('j'), KeyCode::Char('k'), KeyCode::Char('l'), KeyCode::Char('h'), KeyCode::Down] {
            press(&mut app, key);
            assert!(!app.nav.confirm_modal.open, "{key:?} asked to unfreeze");
        }
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "Enter on a frozen clip did not ask");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A frozen track records nothing: freezing an armed track disarms it,
    /// and arming a frozen one says to unfreeze it first.
    #[test]
    fn a_frozen_track_is_not_recorded_on() {
        let dir = scratch("record");
        let mut app = song(&dir, 1);
        app.nav.tracks[0].armed = true;
        press_shift(&mut app, 'F');
        wait(&mut app);
        assert!(!app.nav.tracks[0].armed, "a frozen track stayed armed");
        press(&mut app, KeyCode::Char('r'));
        assert!(!app.nav.tracks[0].armed);
        assert_eq!(status(&app), "unfreeze 'synth' to record on it");
        // Armed some other way — an old song, say — recording still refuses.
        app.nav.tracks[0].armed = true;
        app.toggle_loop_record();
        assert!(!app.engine.transport.is_recording(), "recording started on a frozen track");
        assert_eq!(status(&app), "unfreeze 'synth' to record on it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// After a tempo change the frozen track plays live, red, and says why.
    #[test]
    fn a_tempo_change_leaves_a_frozen_track_playing_live() {
        let dir = scratch("tempo");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('+'));
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: None, .. })), "the stale audio kept playing");
        assert!(screen(&app, 160, 30).contains("tempo changed since freezing"), "the row does not say why");
        press(&mut app, KeyCode::Char('u'));
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: Some(_), .. })), "undoing the tempo did not bring the frozen audio back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Frozen audio gone out of date stays out of date through a save and
    /// an open: it plays live, red, and says why.
    #[test]
    fn a_stale_freeze_stays_stale_across_a_save() {
        let dir = scratch("stale");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        press(&mut app, KeyCode::Char('+'));
        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        let mut back = self::app();
        let _ = back.drain_mixer_commands();
        back.do_load(&path.display().to_string());
        let sent = back.drain_mixer_commands();
        assert!(!sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: Some(_), .. })), "the stale audio came back to life");
        assert!(screen(&back, 160, 30).contains("tempo changed since freezing"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tempo map change that leaves frozen audio as it was — a section
    /// named — does not tell the engine anything about it.
    #[test]
    fn frozen_audio_is_not_resent_when_nothing_about_it_changed() {
        let dir = scratch("resend");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        let _ = app.drain_mixer_commands();
        let map = crate::state::arrange::name_section(&app.nav.tempo, 0, "intro");
        app.change_tempo_map(map, "add section", None);
        let sent = app.drain_mixer_commands();
        assert!(!sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { .. })), "the frozen audio was sent again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The tracks pane's keys that would change a frozen track ask; P onto
    /// its label, Space+D on its clip, a lifted section stamped onto it.
    #[test]
    fn every_road_onto_a_frozen_track_asks_or_refuses() {
        let dir = scratch("roads");
        let mut app = song(&dir, 1);
        press_shift(&mut app, 'F');
        wait(&mut app);
        // P on the label.
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, 'P');
        assert!(app.nav.confirm_modal.open, "P onto a frozen track did not ask");
        press(&mut app, KeyCode::Char('n'));
        // Space+D on its clip.
        app.nav.track_element = crate::state::TrackElement::Clip(0);
        app.handle_delete_request();
        assert!(app.nav.confirm_modal.message.contains("unfreeze"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('n'));
        // A lifted bar stamped onto an empty stretch of it.
        app.nav.loop_editor.set_region(0, 3840);
        app.yank_loop_section();
        app.nav.loop_editor.set_region(8 * 3840, 9 * 3840);
        app.paste_loop_section(true, 1);
        assert_eq!(status(&app), "'synth' is frozen \u{00b7} F on it unfreezes it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An edit made while the render ran: nothing frozen, and it says so.
    #[test]
    fn a_track_changed_while_freezing_is_not_frozen() {
        let dir = scratch("changed");
        let mut app = song(&dir, 200);
        press_shift(&mut app, 'F');
        app.nav.tracks[0].synth_params[0] = 1.0 - app.nav.tracks[0].synth_params[0];
        wait(&mut app);
        assert!(app.nav.tracks[0].frozen.is_none());
        assert_eq!(status(&app), "synth changed while freezing \u{00b7} F again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Freezing disarms the track, and undoing the freeze arms it again.
    #[test]
    fn undoing_a_freeze_arms_the_track_again() {
        let dir = scratch("arm");
        let mut app = song(&dir, 1);
        if !app.nav.tracks[0].armed {
            app.nav.toggle_arm_at(0);
        }
        press_shift(&mut app, 'F');
        wait(&mut app);
        assert!(!app.nav.tracks[0].armed, "a frozen track stayed armed");
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[0].frozen.is_none());
        assert!(app.nav.tracks[0].armed, "the undo left the track disarmed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The arm a freeze took comes back with F's unfreeze, and goes and
    /// comes with the unfreeze's undo and redo — it used to stay lost.
    #[test]
    fn unfreezing_arms_the_track_again() {
        let dir = scratch("thaw");
        let mut app = song(&dir, 1);
        if !app.nav.tracks[0].armed {
            app.nav.toggle_arm_at(0);
        }
        press_shift(&mut app, 'F');
        wait(&mut app);
        assert!(!app.nav.tracks[0].armed);
        press_shift(&mut app, 'F');
        assert!(app.nav.tracks[0].frozen.is_none(), "F did not unfreeze");
        assert!(app.nav.tracks[0].armed, "the unfreeze left the track disarmed");
        assert!(app.nav.tracks[0].handle.as_ref().unwrap().config.is_armed(), "the engine was not told");
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[0].frozen.is_some() && !app.nav.tracks[0].armed, "undo did not freeze it again, disarmed");
        press_ctrl(&mut app, 'r');
        assert!(app.nav.tracks[0].frozen.is_none() && app.nav.tracks[0].armed, "redo lost the arm");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Esc away from the freezing track's row does what Esc does there;
    /// only on the row does it ask about the freeze.
    #[test]
    fn esc_asks_about_the_freeze_only_on_its_row() {
        let dir = scratch("escrow");
        let mut app = song(&dir, 400);
        press_shift(&mut app, 'F');
        app.nav.focused_pane = Pane::ClipView;
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.confirm_modal.open, "Esc in another pane asked about the freeze");
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = false;
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.confirm_modal.open, "Esc on the freezing row did not ask");
        press(&mut app, KeyCode::Char('y'));
        wait(&mut app);
        assert!(app.nav.tracks[0].frozen.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
