//! A frozen track keyed off another one, through the real App: editing
//! the key track puts the frozen audio out of date — red, saying why,
//! playing live — across a save and an open; undoing the edit brings the
//! frozen audio back; and a song opened again is not taken for changed.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::mixer::MixerCommand;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::undo::UndoScope;
use crate::state::{Clip, FxInstance, FxType, InstrumentType, Pane};
use crate::test_support::{press, press_shift, screen};

fn app() -> App {
    App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-freeze-keys-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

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

/// A synth through a vocoder keyed to a second synth, "voice", each with a
/// chord in bar 1; the synth frozen, the song saved at `dir/song.phos`.
fn vocoded(dir: &std::path::Path) -> App {
    let mut app = app();
    app.create_instrument_track(InstrumentType::Synth);
    app.create_instrument_track(InstrumentType::Synth);
    for track in &mut app.nav.tracks[..2] {
        let notes = [60u8, 64, 67].iter().map(|&note| NoteSnapshot::new(note, 100, 0, 1920)).collect();
        let mut clip = Clip::of_notes(0, 3840, notes);
        clip.number = 1;
        track.clips.push(clip);
    }
    app.nav.tracks[1].name = "voice".into();
    let voice = app.nav.tracks[1].mixer_id.unwrap();
    let synth = app.nav.tracks[0].mixer_id.unwrap();
    app.nav.tracks[0].fx_chain.push(FxInstance::new(FxType::Vocoder, phosphor_app::fx::default_params(FxType::Vocoder)));
    phosphor_app::sidechain::put_key(&mut app.nav.tracks, synth, 0, voice, None);
    assert!(app.do_save(&dir.join("song.phos").display().to_string()));
    (app.nav.focused_pane, app.nav.track_selected, app.nav.track_cursor) = (Pane::Tracks, false, 0);
    press_shift(&mut app, 'F');
    wait(&mut app);
    assert!(app.nav.tracks[0].frozen.as_ref().is_some_and(|f| f.keys.is_some()), "the freeze kept no print of its key");
    app
}

/// Move the voice's clip a bar later, as one undo step.
fn move_voice(app: &mut App) {
    let before = app.nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 1 });
    app.nav.tracks[1].clips[0].start_tick += 3840;
    app.nav.commit_undo(before, "move clip");
}

#[test]
fn moving_the_key_track_s_clip_leaves_the_frozen_track_playing_live() {
    let dir = scratch("moved");
    let mut app = vocoded(&dir);
    let _ = app.drain_mixer_commands();
    move_voice(&mut app);
    app.poll_freeze();
    let sent = app.drain_mixer_commands();
    assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: None, .. })), "the stale audio kept playing");
    assert!(screen(&app, 160, 30).contains("its key changed since freezing"), "the row does not say why");

    // Saved and opened again, it is still out of date.
    let path = dir.join("song.phos");
    assert!(app.do_save(&path.display().to_string()));
    let mut back = self::app();
    back.do_load(&path.display().to_string());
    let sent = back.drain_mixer_commands();
    assert!(!sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: Some(_), .. })), "the stale audio came back to life");
    assert!(screen(&back, 160, 30).contains("its key changed since freezing"));

    // Undone, the frozen audio is good again.
    press(&mut app, crossterm::event::KeyCode::Char('u'));
    app.poll_freeze();
    let sent = app.drain_mixer_commands();
    assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: Some(_), .. })), "undoing the move did not bring the frozen audio back");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A frozen song opened again with nothing changed plays its frozen audio:
/// the print a save keeps is the one the opened song makes.
#[test]
fn a_keyed_freeze_opened_again_is_in_date() {
    let dir = scratch("reopen");
    let mut app = vocoded(&dir);
    let path = dir.join("song.phos");
    assert!(app.do_save(&path.display().to_string()));
    let mut back = self::app();
    back.do_load(&path.display().to_string());
    back.poll_freeze();
    let sent = back.drain_mixer_commands();
    assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetFrozen { region: Some(_), .. })), "an untouched song's freeze went stale");
    assert!(back.nav.tracks[0].frozen.as_ref().is_some_and(|f| !f.keys_changed));
    let _ = std::fs::remove_dir_all(&dir);
}
