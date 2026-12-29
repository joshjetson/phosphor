//! Saved versions, driven through the app: the clock, the save that keeps
//! the file it replaces, the list behind Space+U and the road back, the
//! changes a "quit anyway" lets go, and the question after a run that did
//! not exit.
//!
//! Versions are off in a test app, as everything that writes outside the
//! song is; each test turns them on with an autosave folder of its own.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use phosphor_app::versions::{self, Reason};
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::{ConfirmKind, InstrumentType};
use crate::test_support::{press, screen};

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-tui-versions-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An app keeping versions, untitled ones under `dir/autosave`.
fn keeping(dir: &Path) -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.versions.turn_on(Some(dir.join("autosave")));
    app
}

/// One change a player could make: a new track, an undo step.
fn change(app: &mut App) {
    app.create_instrument_track_undoable(InstrumentType::Synth);
}

fn kept(song: &Path) -> Vec<versions::Version> {
    versions::list(&versions::folder_of(song))
}

/// The clock: nothing while the song is unchanged or the interval has not
/// run, one version when both have, and none again until the song changes.
#[test]
fn a_changed_song_is_kept_when_the_clock_comes_round() {
    let dir = folder("clock");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    let later = Instant::now() + Duration::from_secs(6 * 60);
    app.tick_versions(later);
    assert!(app.versions.wait().is_none(), "an unchanged song was kept");

    change(&mut app);
    app.tick_versions(Instant::now());
    assert!(app.versions.wait().is_none(), "kept before the interval ran");
    app.tick_versions(later);
    app.versions.wait();
    let after = kept(&song);
    assert_eq!(after.len(), 1, "the changed song was not kept");
    assert_eq!(after[0].reason, "auto");

    app.tick_versions(later + Duration::from_secs(6 * 60));
    assert!(app.versions.wait().is_none(), "the same song was kept twice");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_clock_waits_while_recording() {
    let dir = folder("recording");
    let mut app = keeping(&dir);
    app.versions.interval = Duration::ZERO;
    change(&mut app);
    app.engine.transport.toggle_record();
    app.engine.transport.play();
    if app.engine.transport.is_recording() {
        app.tick_versions(Instant::now());
        assert!(app.versions.wait().is_none(), "a version was written mid-take");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save over the song keeps the file it replaces, as it was — and the
/// song itself is the new one.
#[test]
fn a_save_keeps_the_file_it_writes_over() {
    let dir = folder("save-over");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    assert!(kept(&song).is_empty(), "a first save kept a version of nothing");
    let first = std::fs::read(&song).unwrap();
    change(&mut app);
    assert!(app.do_save(&song.display().to_string()));
    let after = kept(&song);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].reason, "saved");
    assert_eq!(std::fs::read(&after[0].path).unwrap(), first, "the kept file is not the one replaced");
    assert_ne!(std::fs::read(&song).unwrap(), first, "the save did not write the song");
    // Saved twice more with nothing changed: the first keeps the second
    // save's file; the next would keep its twin, so it keeps nothing.
    assert!(app.do_save(&song.display().to_string()));
    assert_eq!(kept(&song).len(), 2);
    assert!(app.do_save(&song.display().to_string()));
    assert_eq!(kept(&song).len(), 2, "a file the newest version already holds was kept again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Space+U lists the versions; Enter asks; y goes back — under the song's
/// own name, changed, nothing to undo — and keeps the song as it was.
#[test]
fn space_u_goes_back_to_a_version_and_keeps_now() {
    let dir = folder("restore");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    let tracks = app.nav.tracks.len();
    change(&mut app);
    assert!(app.do_save(&song.display().to_string()));
    change(&mut app);
    assert_eq!(app.nav.tracks.len(), tracks + 2);

    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    assert!(app.nav.versions.open, "Space+U did not open the list");
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("-- VERSIONS --"), "no mode tag:\n{shown}");
    assert!(shown.contains("versions of neon \u{00b7} 1 kept"), "no header:\n{shown}");
    assert!(shown.contains("today") && shown.contains("saved"), "no row:\n{shown}");

    press(&mut app, KeyCode::Enter);
    assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.kind == ConfirmKind::RestoreVersion);
    assert!(app.nav.confirm_modal.message.starts_with("Go back to "), "{}", app.nav.confirm_modal.message);
    press(&mut app, KeyCode::Char('y'));
    app.versions.wait();

    assert_eq!(app.nav.tracks.len(), tracks, "the version did not come back");
    assert_eq!(app.session_path.as_deref(), Some(song.as_path()), "the version became the song's path");
    assert!(app.nav.undo_stack.is_changed(), "a restored version is not marked changed");
    assert!(!app.nav.undo_stack.can_undo(), "undo reaches back past a restore");
    assert!(!app.nav.versions.open);
    assert!(app.live_status().is_some_and(|s| s.starts_with("back to ") && s.ends_with("Ctrl+S makes it the song")));
    let reasons: Vec<String> = kept(&song).into_iter().map(|v| v.reason).collect();
    assert!(reasons.contains(&"before restore".to_string()), "now was not kept: {reasons:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn space_u_with_nothing_kept_says_when_one_will_be() {
    let dir = folder("none");
    let mut app = keeping(&dir);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    assert!(!app.nav.versions.open);
    assert_eq!(app.live_status(), Some("no versions yet \u{00b7} one is kept every 5 min"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A version picked from Space+O takes the same road back as the list —
/// the question first, and it never becomes the song's path.
#[test]
fn opening_a_version_from_space_o_goes_back_to_it() {
    let dir = folder("open");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    change(&mut app);
    assert!(app.do_save(&song.display().to_string()));
    let version = kept(&song)[0].path.clone();
    app.request_open(&version.display().to_string());
    assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::RestoreVersion);
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(app.session_path.as_deref(), Some(song.as_path()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Space+O on a song's folder: the song itself is where the cursor starts
/// and its versions folder is last, labelled — so the habit of Enter,
/// Enter, `y`, Ctrl+S reopens the song rather than making an old version
/// of it the song.
#[test]
fn space_o_starts_on_the_song_and_lists_its_versions_last() {
    let dir = folder("picker");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    change(&mut app);
    assert!(app.do_save(&song.display().to_string()));
    assert!(!kept(&song).is_empty(), "no versions folder to fall into");
    let tracks = app.nav.tracks.len();
    let latest = std::fs::read(&song).unwrap();
    app.browse_sessions = Some(dir.clone());

    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('o'));
    assert!(app.nav.file_picker.open, "Space+O did not open the picker");
    let shown = screen(&app, 80, 24);
    let (at_song, at_versions) = (shown.find("neon.phos"), shown.find("neon.versions/ \u{2014} older saves"));
    assert!(at_song.is_some() && at_versions.is_some(), "the rows are not as they should be:\n{shown}");
    assert!(at_song < at_versions, "the versions folder sorts before the song:\n{shown}");
    assert!(screen(&app, 60, 16).contains("older saves"), "the label is lost on the smallest screen");

    for key in [KeyCode::Enter, KeyCode::Enter, KeyCode::Char('y')] {
        press(&mut app, key);
    }
    assert_ne!(app.nav.confirm_modal.kind, ConfirmKind::RestoreVersion, "the habit still lands on an old version");
    assert_eq!(app.session_path.as_deref(), Some(song.as_path()));
    assert_eq!(app.nav.tracks.len(), tracks, "the song did not open as it was saved");
    assert!(app.do_save(&song.display().to_string()));
    assert_eq!(app.nav.tracks.len(), tracks);
    assert!(std::fs::read(&song).unwrap().len() >= latest.len() / 2, "the song file was emptied");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Going back from Space+O names what a yes leads to, in the song's name,
/// in 60 columns.
#[test]
fn the_go_back_question_says_ctrl_s_puts_it_over_the_song() {
    let dir = folder("question");
    let song = dir.join("a-very-long-song-name-indeed.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    change(&mut app);
    assert!(app.do_save(&song.display().to_string()));
    let version = kept(&song)[0].path.clone();
    app.request_open(&version.display().to_string());
    let asked = app.nav.confirm_modal.message.clone();
    assert!(asked.starts_with("Go back to ") && asked.contains("Ctrl+S puts it over a-very"), "{asked}");
    assert!(asked.chars().count() <= 60, "{asked} is wider than the smallest screen");
    // Enter is no answer: nothing is gone back to.
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.confirm_modal.open, "Enter answered the question");
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.undo_stack.is_changed(), "Esc went back anyway");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "quit anyway" lets the changes go — kept as a version first.
#[test]
fn quitting_past_changes_keeps_them() {
    let dir = folder("discard");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    change(&mut app);
    app.request_quit();
    assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::QuitOverChanges);
    press(&mut app, KeyCode::Char('y'));
    assert!(!app.running);
    app.finish_versions(false);
    let after = kept(&song);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].reason, "discarded");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A song that has never had a version opens, saves and keeps nothing it
/// did not have: no folder appears beside it until there is something to
/// keep.
#[test]
fn an_old_song_opens_unchanged() {
    let dir = folder("old");
    let song = dir.join("old.phos");
    let mut writing = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    change(&mut writing);
    assert!(writing.do_save(&song.display().to_string()));
    let bytes = std::fs::read(&song).unwrap();
    let mut app = keeping(&dir);
    app.do_load(&song.display().to_string());
    assert!(!app.nav.undo_stack.is_changed());
    app.tick_versions(Instant::now() + Duration::from_secs(6 * 60));
    app.versions.wait();
    assert!(!versions::folder_of(&song).exists(), "opening a song made a versions folder");
    assert_eq!(std::fs::read(&song).unwrap(), bytes, "opening a song changed it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The question after a run that did not exit: a note left by a process
/// that is gone, and a version newer than its song, asks once; y goes back
/// to it as Space+U would.
#[test]
fn a_run_that_did_not_exit_is_offered_back() {
    let dir = folder("recover");
    let root = dir.join("autosave");
    let song = dir.join("neon.phos");
    let mut before = keeping(&dir);
    assert!(before.do_save(&song.display().to_string()));
    change(&mut before);
    before.keep_version_now(Reason::Auto).expect("no version kept");
    let tracks = before.nav.tracks.len();
    // The run dies: its note stays, under a number no process has.
    let note = versions::running::Note { song: Some(song.clone()), untitled: None };
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(format!("running-{}.json", i32::MAX)), serde_json::to_vec(&note).unwrap()).unwrap();
    // The song file has to be older than the version, by the clock's
    // second.
    let old = std::time::SystemTime::now() - Duration::from_secs(120);
    std::fs::File::options().write(true).open(&song).unwrap().set_modified(old).unwrap();

    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    if !cfg!(unix) {
        return;
    }
    assert!(app.start_versions(Some(root.clone()), None), "no question after a crash");
    assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::OpenCrashCopy);
    let question = app.nav.confirm_modal.message.clone();
    assert!(question.starts_with("Phosphor closed unexpectedly \u{00b7} open the "), "{question}");
    assert!(question.chars().count() <= 60, "too long for the smallest terminal: {question}");
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(app.nav.tracks.len(), tracks, "the version did not come back");
    assert_eq!(app.session_path.as_deref(), Some(song.as_path()));
    assert!(app.nav.undo_stack.is_changed());

    // A clean exit: the next start has nothing to offer.
    app.finish_versions(false);
    let mut again = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    assert!(!again.start_versions(Some(root.clone()), None), "a crash was offered twice");
    again.finish_versions(false);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The list fits the smallest terminal and keeps its way out on screen.
#[test]
fn the_list_fits_sixty_by_sixteen() {
    let dir = folder("small");
    let song = dir.join("neon_causeway_and_a_very_long_name.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    for _ in 0..25 {
        change(&mut app);
        app.keep_version_now(Reason::Auto);
    }
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    for _ in 0..30 {
        press(&mut app, KeyCode::Char('j'));
    }
    let shown = screen(&app, 60, 16);
    assert!(shown.contains("esc close"), "the way out is off the screen:\n{shown}");
    assert!(shown.contains("\u{25B6}"), "the cursor's row is off the screen:\n{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A closed terminal or a terminate: the changes are kept, and this run's
/// note stays, so the next start offers them back.
#[test]
fn a_hangup_keeps_the_changes_and_leaves_the_note() {
    let dir = folder("hangup");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    change(&mut app);
    app.finish_versions(true);
    let after = kept(&song);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].reason, "auto");
    let note = dir.join("autosave").join(format!("running-{}.json", std::process::id()));
    assert!(note.exists(), "a hangup took away the note that offers its changes back");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A song with one audio track whose clip plays `take`, relative to it.
fn song_with_take(take: &str) -> String {
    format!(
        r#"{{"version":2,"transport":{{"tempo_bpm":120.0,"loop_enabled":false,"loop_start_bar":1,"loop_end_bar":3,"metronome":false}},
        "tracks":[{{"name":"Voice","instrument_type":"audio","synth_params":[],"muted":false,"soloed":false,"armed":false,
        "volume":0.75,"color_index":0,"clips":[{{"start_tick":0,"length_ticks":3840,"notes":[],"audio":{{"takes":[{{"path":"{take}"}}]}}}}]}}]}}"#
    )
}

/// A take the song let go of but a version still names survives the
/// save; going back to that version and saving names the same file again
/// — no copy, nothing missing.
#[test]
fn going_back_and_saving_keeps_the_versions_audio() {
    let dir = folder("restore-audio");
    let song = dir.join("neon.phos");
    let take = dir.join("neon.samples/audio-1.wav");
    std::fs::create_dir_all(take.parent().unwrap()).unwrap();
    let spec = hound::WavSpec { channels: 1, sample_rate: 44100, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut wav = hound::WavWriter::create(&take, spec).unwrap();
    for i in 0..4410 {
        wav.write_sample((i as f32 * 0.01).sin() * 0.5).unwrap();
    }
    wav.finalize().unwrap();
    std::fs::write(&song, song_with_take("neon.samples/audio-1.wav")).unwrap();

    let mut app = keeping(&dir);
    app.do_load(&song.display().to_string());
    let voice = app.nav.tracks.iter().position(|t| !t.clips.is_empty()).expect("the audio track did not open");
    assert!(app.nav.tracks[voice].clips[0].audio.as_ref().unwrap().takes[0].pcm.is_some(), "the take did not load");
    let version = app.keep_version_now(Reason::Auto).expect("no version kept");

    app.nav.tracks[voice].clips.clear();
    assert!(app.do_save(&song.display().to_string()));
    assert!(take.exists(), "the save swept a take a version names");

    app.restore_version(&version);
    assert!(app.do_save(&song.display().to_string()));
    let saved = std::fs::read_to_string(&song).unwrap();
    assert!(saved.contains("neon.samples/audio-1.wav"), "the song does not name its take:\n{saved}");
    assert!(take.exists());
    assert!(!dir.join("neon.samples/audio-2.wav").exists(), "the take was copied instead of shared");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A first save whose versions had already moved in beside the song, and
/// that then failed: they stay where they went, the song keeps using them,
/// and Space+U still lists them.
#[test]
fn a_failed_first_save_keeps_its_versions_in_reach() {
    let dir = folder("failed-first");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    change(&mut app);
    app.keep_version_now(Reason::Auto).expect("no version kept");
    // A folder where the song's file would go: the write cannot land.
    std::fs::create_dir_all(&song).unwrap();
    assert!(!app.do_save(&song.display().to_string()));
    assert!(app.session_path.is_none());
    assert_eq!(app.versions.untitled(), Some(versions::folder_of(&song).as_path()));
    assert_eq!(kept(&song).len(), 1);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    assert!(app.nav.versions.open, "the versions went out of reach");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The two lists of the song's past reach each other: Space goes past
/// either to the menu, Space+Z from the versions opens the history and
/// Space+U from the history opens the versions, one closing as the other
/// opens. The transport's keys leave either up.
#[test]
fn space_u_and_space_z_switch_between_the_lists() {
    let dir = folder("switch");
    let song = dir.join("neon.phos");
    let mut app = keeping(&dir);
    assert!(app.do_save(&song.display().to_string()));
    change(&mut app);
    assert!(app.do_save(&song.display().to_string()));

    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    assert!(app.nav.versions.open);
    press(&mut app, KeyCode::Char(' '));
    assert!(app.nav.space_menu.open, "Space did not reach the menu over the versions");
    let shown = screen(&app, 60, 16);
    assert!(shown.contains(" SPACE "), "the menu is not drawn over the versions:\n{shown}");
    press(&mut app, KeyCode::Char('z'));
    assert!(app.nav.history.open && !app.nav.versions.open, "Space+Z did not switch to the history");

    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('u'));
    assert!(app.nav.versions.open && !app.nav.history.open, "Space+U did not switch to the versions");

    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('m'));
    assert!(app.nav.versions.open, "the metronome closed the versions");
    let _ = std::fs::remove_dir_all(&dir);
}
