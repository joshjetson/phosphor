//! Recordings joined through the real App: `g` renders what the clips
//! play into one new recording on the bounce's thread, lands it as one
//! clip in one undo step, says no before the song is saved, and Esc on the
//! track's row calls it off with nothing changed.

use std::sync::Arc;

use crossterm::event::KeyCode;
use phosphor_core::EngineConfig;
use phosphor_plugin::sample::SamplePcm;

use crate::app::App;
use crate::state::{AudioClip, AudioTake, Clip, Pane, TrackElement};
use crate::test_support::{press, press_ctrl, press_shift};

const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

fn status(app: &App) -> String {
    app.live_status().unwrap_or_default().to_string()
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-join-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An audio track with two recordings a bar apart, both selected; the song
/// saved in `dir` when there is one.
fn song(dir: Option<&std::path::Path>) -> (App, usize) {
    song_to(dir, 2)
}

/// [`song`], the second recording at bar `bar` + 1: far off, the render
/// takes long enough to be called off.
fn song_to(dir: Option<&std::path::Path>, bar: i64) -> (App, usize) {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false);
    app.create_audio_track();
    let track = app.nav.track_cursor;
    let tone = |hz: f32| {
        let data = (0..96_000 * 2).map(|i| 0.4 * (i as f32 * hz * std::f32::consts::TAU / 48_000.0).sin()).collect();
        AudioTake { path: "take.wav".into(), pcm: Some(Arc::new(SamplePcm { data, channels: 1, sample_rate: 48_000.0 })), skip: 0 }
    };
    let mut first = AudioClip::of_take(tone(220.0));
    first.gain = 0.5;
    app.place_clip(track, Clip::of_audio(0, BAR, first));
    app.place_clip(track, Clip::of_audio(bar * BAR, BAR, AudioClip::of_take(tone(330.0))));
    if let Some(dir) = dir {
        assert!(app.do_save(&dir.join("song.phos").display().to_string()));
    }
    app.nav.focused_pane = Pane::Tracks;
    app.nav.track_cursor = track;
    app.nav.track_selected = true;
    app.nav.element_locked = false;
    app.nav.track_element = TrackElement::Clip(0);
    press_shift(&mut app, 'L');
    assert_eq!(app.nav.selected_clips().len(), 2);
    (app, track)
}

fn wait(app: &mut App) {
    for _ in 0..4000 {
        app.poll_bounce();
        if app.bounce_job.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the join never finished");
}

fn spans(app: &App, track: usize) -> Vec<(i64, i64)> {
    app.nav.tracks[track].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect()
}

/// g: rendered on its own thread with a progress line, then one clip of a
/// new recording written beside the song; u gives the two back, Ctrl+R
/// the one without rendering again.
#[test]
fn g_joins_recordings_into_one_new_recording() {
    let dir = scratch("joined");
    let (mut app, track) = song(Some(&dir));
    press(&mut app, KeyCode::Char('g'));
    assert!(app.bounce_job.is_some(), "g did not start the render: {}", status(&app));
    assert!(status(&app).starts_with("joining clips on"), "{}", status(&app));
    wait(&mut app);
    assert_eq!(status(&app), "2 clips joined into clip 1 \u{00b7} 3 bars \u{00b7} u undoes");
    assert_eq!(spans(&app, track), vec![(0, 3 * BAR)]);
    let audio = app.nav.tracks[track].clips[0].audio.clone().unwrap();
    let take = audio.active_take().unwrap().clone();
    assert!(dir.join(&take.path).is_file(), "the joined recording was not written beside the song");
    assert_eq!((audio.gain, audio.takes.len()), (1.0, 1), "the gain is in the sound now");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(spans(&app, track), vec![(0, BAR), (2 * BAR, BAR)], "u did not give the recordings back");
    press_ctrl(&mut app, 'r');
    assert!(app.bounce_job.is_none(), "redo rendered again");
    assert_eq!(app.nav.tracks[track].clips[0].audio.as_ref().unwrap().active_take(), Some(&take));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Before the song is saved there is nowhere for the recording to live:
/// said, and nothing starts.
#[test]
fn an_unsaved_song_says_save_first() {
    let (mut app, track) = song(None);
    press(&mut app, KeyCode::Char('g'));
    assert!(app.bounce_job.is_none());
    assert_eq!(status(&app), "save the song first (ctrl+s) \u{00b7} joined audio lives beside it");
    assert_eq!(spans(&app, track).len(), 2);
}

/// Esc on the track's row while it renders asks, and yes calls it off:
/// nothing changes and no recording is written.
#[test]
fn esc_calls_the_join_off() {
    let dir = scratch("cancel");
    let (mut app, track) = song_to(Some(&dir), 600);
    let files = |dir: &std::path::Path| std::fs::read_dir(dir.join("song.samples")).map_or(0, |d| d.count());
    let kept = files(&dir);
    press(&mut app, KeyCode::Char('g'));
    assert!(app.bounce_job.is_some());
    // Esc lets the selection go, then the track; on its row it asks.
    for _ in 0..3 {
        if app.nav.confirm_modal.open {
            break;
        }
        press(&mut app, KeyCode::Esc);
    }
    assert!(app.nav.confirm_modal.open, "Esc on the row did not ask: {}", status(&app));
    press(&mut app, KeyCode::Char('y'));
    wait(&mut app);
    assert_eq!(spans(&app, track), vec![(0, BAR), (600 * BAR, BAR)], "a cancelled join changed the clips");
    assert_eq!(files(&dir), kept, "a cancelled join wrote a file");
    assert!(status(&app).contains("join cancelled"), "{}", status(&app));
    let _ = std::fs::remove_dir_all(&dir);
}
