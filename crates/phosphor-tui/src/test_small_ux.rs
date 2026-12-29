//! Small things the second bug hunt found, each through the real App: the
//! export panel's warnings whole at every width, a stems export's name
//! line saying the folder, the key that asked to unfreeze played after the
//! yes, deleting a key track saying which effect loses it, a Save As
//! taking along what was brought in since the last save, the picker's
//! footer whole at 61 columns, bounce on the hint bar at 80.

use std::path::PathBuf;
use std::sync::Arc;

use crossterm::event::KeyCode;
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::EngineConfig;
use phosphor_plugin::sample::SamplePcm;

use crate::app::App;
use crate::state::*;
use crate::test_support::{press, press_shift, screen};

fn app() -> App {
    App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false)
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-small-ux-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn space(app: &mut App, ch: char) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char(ch));
}

/// Two synths with a bar of notes each, the cursor on the first in the
/// tracks pane.
fn two_synths() -> App {
    let mut app = app();
    app.create_instrument_track(InstrumentType::Synth);
    app.create_instrument_track(InstrumentType::Synth);
    for track in &mut app.nav.tracks[..2] {
        let mut clip = Clip::of_notes(0, 3840, vec![NoteSnapshot::new(60, 100, 0, 960)]);
        clip.number = 1;
        track.clips.push(clip);
    }
    (app.nav.focused_pane, app.nav.track_cursor, app.nav.track_selected) = (Pane::Tracks, 0, false);
    app
}

#[test]
fn the_export_panel_s_mute_and_solo_warning_is_whole_at_every_width() {
    let mut app = two_synths();
    app.nav.tracks[0].muted = true;
    app.nav.tracks[1].soloed = true;
    let returns: Vec<usize> = (0..app.nav.tracks.len()).filter(|&i| app.nav.tracks[i].return_slot().is_some()).collect();
    app.nav.tracks[returns[0]].muted = true;
    space(&mut app, 'b');
    assert!(app.nav.export.open);
    for width in [60, 72, 100, 160] {
        // Wrapped where it must be, but whole: its last words are there.
        let text = screen(&app, width, 30);
        assert!(text.contains("as you hear it now") && text.contains("send A muted"), "cut at {width} columns:\n{text}");
    }
}

#[test]
fn a_stems_export_s_name_line_names_the_folder() {
    let dir = scratch("stems-name");
    let mut app = two_synths();
    app.export_dir = Some(dir.clone());
    space(&mut app, 'b');
    app.nav.export.settings.files = phosphor_app::export::Files::Stems;
    while app.nav.export.row() != phosphor_app::state::export_panel::Row::To {
        press(&mut app, KeyCode::Char('k'));
    }
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.file_picker.open, "enter on to did not open the list");
    let text = screen(&app, 100, 30);
    // The folder is shown with the platform's own separator.
    let folder = format!(" stems{} (", std::path::MAIN_SEPARATOR);
    assert!(text.contains(&folder), "the name line does not say the stems folder:\n{text}");
    assert!(!text.contains(".wav\u{2588}") && !text.contains("\u{2588}.wav"), "the name line still offers a .wav:\n{text}");
    let small = screen(&app, 60, 16);
    assert!(small.contains("esc cancel"), "the export list lost its way out at 60 columns:\n{small}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn yes_to_unfreeze_makes_the_edit_the_key_asked_for() {
    let dir = scratch("replay");
    let mut app = two_synths();
    assert!(app.do_save(&dir.join("song.phos").display().to_string()));
    (app.nav.focused_pane, app.nav.track_cursor, app.nav.track_selected) = (Pane::Tracks, 0, false);
    press_shift(&mut app, 'F');
    for _ in 0..4000 {
        app.poll_freeze();
        if app.freeze_job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.nav.tracks[0].frozen.is_some());
    press(&mut app, KeyCode::Enter);
    app.nav.track_element = TrackElement::Clip(0);
    // Enter on a frozen clip holds it: an edit, so it asks.
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.confirm_modal.open, "holding a frozen clip did not ask");
    press(&mut app, KeyCode::Char('y'));
    assert!(app.nav.tracks[0].frozen.is_none(), "yes did not unfreeze");
    assert!(app.nav.element_locked, "the Enter that asked was dropped after the yes");
    // The hold is not an undo step; the unfreeze is, and u freezes again.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('u'));
    assert!(app.nav.tracks[0].frozen.is_some(), "u did not take the unfreeze back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deleting_a_key_track_says_which_effect_loses_its_key() {
    let mut app = two_synths();
    app.nav.tracks[1].name = "voice".into();
    app.nav.tracks[0].name = "synth".into();
    let (synth, voice) = (app.nav.tracks[0].mixer_id.unwrap(), app.nav.tracks[1].mixer_id.unwrap());
    app.nav.tracks[0].fx_chain.push(FxInstance::new(FxType::Vocoder, phosphor_app::fx::default_params(FxType::Vocoder)));
    phosphor_app::sidechain::put_key(&mut app.nav.tracks, synth, 0, voice, None);
    app.nav.track_cursor = 1;
    space(&mut app, 'd');
    assert!(app.nav.confirm_modal.open, "delete did not ask");
    assert_eq!(app.nav.confirm_modal.message, "'voice' keys the vocoder on 'synth' \u{b7} delete?  y/n");
    assert!(app.nav.confirm_modal.message.chars().count() <= 60);
    press(&mut app, KeyCode::Char('n'));
    // A track nothing keys off asks as before.
    app.nav.track_cursor = 0;
    space(&mut app, 'd');
    assert_eq!(app.nav.confirm_modal.message, "Delete track 'synth'?  y/n");
}

/// An import made into an open song's folder, then a Save As to a new
/// name: the new song has the file, and the old song's folder is left as
/// its own file knows it — what it names is still there, what it never
/// named went along.
#[test]
fn save_as_takes_along_what_came_in_since_the_last_save() {
    let dir = scratch("save-as");
    let mut app = app();
    app.create_audio_track();
    let track = app.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
    let old = dir.join("old.phos");
    let take = |app: &mut App, name: &str, value: f32, at: i64| {
        let pcm = Arc::new(SamplePcm { data: vec![value; 4410], channels: 1, sample_rate: 44_100.0 });
        let file = dir.join("old.samples").join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 44_100, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(&file, spec).unwrap();
        for &s in &pcm.data {
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
        phosphor_app::audio_track::files::note(&file, &pcm);
        let audio = AudioClip::of_take(AudioTake { path: PathBuf::from("old.samples").join(name), pcm: Some(pcm), skip: 0 });
        app.place_clip(track, Clip::of_audio(at, 3840, audio));
        file
    };
    let named = take(&mut app, "named.wav", 0.25, 0);
    assert!(app.do_save(&old.display().to_string()));
    let imported = take(&mut app, "imported.wav", -0.25, 3840);
    assert!(app.do_save(&dir.join("new.phos").display().to_string()));
    assert!(named.is_file(), "the old song lost a file it names");
    assert!(!imported.is_file(), "the import was left behind in the old song's folder");
    let new_files: Vec<_> = std::fs::read_dir(dir.join("new.samples")).unwrap().flatten().collect();
    assert_eq!(new_files.len(), 2, "the new song does not have both recordings");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_picker_footer_is_whole_at_61_columns() {
    let dir = scratch("footer");
    let mut app = app();
    app.browse_sessions = Some(dir.clone());
    space(&mut app, 'o');
    assert!(app.nav.file_picker.open);
    let text = screen(&app, 61, 20);
    assert!(text.contains("esc close"), "the footer lost its way out:\n{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bounce_is_on_the_hint_bar_at_80_columns() {
    let app = two_synths();
    let text = screen(&app, 80, 24);
    assert!(text.contains("bounce"), "no bounce on the bar at 80 columns:\n{text}");
}
