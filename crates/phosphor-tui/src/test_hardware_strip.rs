//! Through the real keys: a hardware synth's channel EQ and audio effects
//! say why they do nothing and take nothing, its MIDI effects still go in;
//! and `F` on a selected clip freezes the track rather than doing nothing.

use crossterm::event::KeyCode;
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::*;
use crate::test_support::{press, screen};
use phosphor_app::midi_out::NO_AUDIO;
use phosphor_app::state::channel_eq::EqKnob;
use phosphor_app::state::mixer_view::MixControl;

fn app() -> App {
    App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false)
}

fn status(app: &App) -> String {
    app.live_status().unwrap_or_default().to_string()
}

/// An external synth, the cursor on its row in the tracks pane.
fn external() -> App {
    let mut app = app();
    app.create_instrument_track(InstrumentType::External);
    (app.nav.focused_pane, app.nav.track_cursor, app.nav.track_selected) = (Pane::Tracks, 0, false);
    app
}

#[test]
fn a_hardware_synth_s_eq_says_why_and_stays_flat() {
    let mut app = external();
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('4'));
    assert!(app.nav.mixer.open);
    app.nav.mixer.control = Some(MixControl::Eq(EqKnob::High));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.nav.tracks[0].eq.high_db, 0.0, "the EQ turned on a track with no sound");
    assert_eq!(status(&app), NO_AUDIO);
    press(&mut app, KeyCode::Esc);
    app.nav.mixer.control = Some(MixControl::LowCut);
    press(&mut app, KeyCode::Enter);
    assert!(!app.nav.tracks[0].eq.low_cut, "the low cut went in on a track with no sound");
    assert_eq!(status(&app), NO_AUDIO);
    assert!(NO_AUDIO.chars().count() <= 60);
}

#[test]
fn an_audio_effect_is_refused_on_a_hardware_synth_and_a_midi_one_is_not() {
    let mut app = external();
    press(&mut app, KeyCode::Enter);
    app.nav.track_element = TrackElement::Fx;
    press(&mut app, KeyCode::Enter);
    // The rack, where `a` adds.
    if !app.nav.fx_menu.open {
        press(&mut app, KeyCode::Char('a'));
    }
    assert!(app.nav.fx_menu.open, "the add menu did not open");
    // The first entry is an audio effect.
    while app.nav.fx_menu.cursor > 0 {
        press(&mut app, KeyCode::Char('k'));
    }
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.tracks[0].fx_chain.is_empty(), "an audio effect went on a hardware synth");
    assert_eq!(status(&app), NO_AUDIO);
    // A MIDI effect still goes in.
    app.add_midi_fx(0, MidiFxType::Arp);
    assert_eq!(app.nav.tracks[0].midi_fx.len(), 1, "a MIDI effect was refused");
}

/// An effect kept on a hardware synth's track from before is dimmed in the
/// rack and says why on Enter rather than opening a panel that does
/// nothing.
#[test]
fn a_kept_audio_effect_says_why_on_enter() {
    let mut app = external();
    app.nav.tracks[0].fx_chain.push(FxInstance::new(FxType::Delay, phosphor_app::fx::default_params(FxType::Delay)));
    press(&mut app, KeyCode::Enter);
    app.nav.track_element = TrackElement::Fx;
    press(&mut app, KeyCode::Enter);
    let _ = screen(&app, 120, 40);
    press(&mut app, KeyCode::Enter);
    assert_eq!(status(&app), NO_AUDIO);
    assert!(app.nav.clip_view.fx.slot.is_none(), "the panel opened");
}

#[test]
fn f_on_a_selected_clip_freezes_the_track() {
    let dir = std::env::temp_dir().join(format!("phosphor-hw-strip-f-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = app();
    app.create_instrument_track(InstrumentType::Synth);
    let mut clip = Clip::of_notes(0, 3840, vec![NoteSnapshot::new(60, 100, 0, 960)]);
    clip.number = 1;
    app.nav.tracks[0].clips.push(clip);
    assert!(app.do_save(&dir.join("song.phos").display().to_string()));
    (app.nav.focused_pane, app.nav.track_cursor, app.nav.track_selected) = (Pane::Tracks, 0, false);
    press(&mut app, KeyCode::Enter);
    app.nav.track_element = TrackElement::Clip(0);
    crate::test_support::press_shift(&mut app, 'F');
    assert!(app.freeze_job.is_some(), "F on a selected clip did nothing: {}", status(&app));
    app.abandon_freeze();
    let _ = std::fs::remove_dir_all(&dir);
}
