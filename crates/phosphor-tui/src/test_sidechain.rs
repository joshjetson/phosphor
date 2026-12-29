//! The compressor's sidechain as a player meets it: the source row lists
//! every track, and under a drum kit or a sampler each pad on its own; a
//! pad is picked with the keys or the mouse, steps with h/l, undoes and
//! redoes, and says so when it goes.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::sidechain::KeyAt;
use phosphor_core::mixer::MixerCommand;
use phosphor_plugin::pad_tap::PadRange;

use crate::app::App;
use crate::state::{ClipTab, ClipViewFocus, FxPanelTab, FxType, InstrumentType, Pane};
use crate::test_mouse::{frame, frame_at, mouse, spot};
use crate::test_support::{press, press_ctrl, screen};
use crate::ui::fx::{COMP_LIST_ORDER, COMP_ROW_KEY};
use crate::ui::hit::{Control, Target};

const KICK: PadRange = PadRange::note(36);

/// Drums (a Drum Rack) on the first track, a synth called Bass on the
/// second with a compressor, its panel open and the cursor on the source.
fn app() -> App {
    let mut app = crate::test_mouse::app();
    app.nav.tracks[0].name = "Lead".to_string();
    app.create_instrument_track(InstrumentType::DrumRack);
    app.create_instrument_track(InstrumentType::Synth);
    let n = app.nav.tracks.iter().filter(|t| t.mixer_id.is_some() && !t.is_bus()).count();
    let (drums, bass) = (n - 2, n - 1);
    app.nav.tracks[drums].name = "Drums".to_string();
    app.nav.tracks[bass].name = "Bass".to_string();
    app.nav.track_cursor = bass;
    let outcome = app.nav.add_fx(FxType::Compressor);
    app.apply_fx_add(outcome);
    for device in phosphor_app::device::FaceDevice::ALL {
        app.nav.device_views.set_face(device, false);
    }
    app.nav.clip_view_visible = true;
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
    app.nav.clip_view.fx_cursor = 0;
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
    while COMP_LIST_ORDER.place(app.nav.clip_view.fx.band) < COMP_LIST_ORDER.place(COMP_ROW_KEY) {
        press(&mut app, KeyCode::Char('j'));
    }
    assert_eq!(app.nav.clip_view.fx.band, COMP_ROW_KEY);
    let _ = app.drain_mixer_commands();
    frame(&mut app);
    app
}

fn drums_id(app: &App) -> usize {
    app.nav.tracks.iter().find(|t| t.name == "Drums").and_then(|t| t.mixer_id).unwrap()
}

/// The bass's compressor's key: the key is the slot's.
fn key(app: &App) -> (Option<usize>, Option<PadRange>) {
    let comp = &app.nav.current_track().unwrap().fx_chain[0];
    (comp.key.source, comp.key.pad)
}

/// The bass's compressor, where its key lives.
fn comp_at(app: &App) -> KeyAt {
    KeyAt { track: app.nav.track_cursor, slot: 0 }
}

/// The picker's line for `label`.
fn line_of(app: &App, label: &str) -> usize {
    let picker = app.nav.side_picker.as_ref().expect("the picker is not up");
    picker.choices.iter().position(|c| c.label == label).unwrap_or_else(|| panic!("no `{label}` in the picker"))
}

/// **Enter on the source lists the kit's pads, and picking the kick keys
/// the bass off the kick alone** — on both sides, the pad's buffers built
/// before they are sent.
#[test]
fn enter_lists_the_pads_and_picks_the_kick() {
    let mut app = app();
    press(&mut app, KeyCode::Enter);
    let picker = app.nav.side_picker.as_ref().expect("enter did not open the picker");
    let drums = line_of(&app, "Drums");
    assert!(!picker.choices[drums].pad);
    let kick = line_of(&app, "kick");
    assert!(picker.choices[kick].pad && kick > drums, "the kick is not under its kit");
    // A synth is one line: the whole track.
    let lead = line_of(&app, "Lead");
    assert!(picker.choices.get(lead + 1).is_none_or(|c| !c.pad), "a synth offered pads");
    let text = screen(&app, 140, 40);
    assert!(text.contains("sidechain source"), "the picker is not drawn:\n{text}");

    while app.nav.side_picker.as_ref().unwrap().cursor < kick {
        press(&mut app, KeyCode::Char('j'));
    }
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.side_picker.is_none(), "choosing left the picker up");
    assert_eq!(key(&app), (Some(drums_id(&app)), Some(KICK)));
    let commands = app.drain_mixer_commands();
    assert!(
        commands.iter().any(|c| matches!(c, MixerCommand::SetKeyPad { pad: Some(p), taps: Some(_), .. } if *p == KICK)),
        "the pad key did not reach the engine with its buffers"
    );
    let text = screen(&app, 140, 40);
    assert!(text.contains("Drums \u{b7} kick"), "the source does not name the pad:\n{text}");
}

/// Esc puts the picker away and changes nothing.
#[test]
fn esc_leaves_the_key_alone() {
    let mut app = app();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.side_picker.is_none());
    assert_eq!(key(&app), (None, None));
    assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx, "esc left the panel as well as the picker");
}

/// **h/l steps the same list:** the kit, then its pads, one a press.
#[test]
fn h_and_l_step_through_the_pads() {
    let mut app = app();
    // Along to the drums, then one more: the kit's first pad.
    for _ in 0..8 {
        if key(&app).0 == Some(drums_id(&app)) {
            break;
        }
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(key(&app), (Some(drums_id(&app)), None), "l never reached the kit");
    press(&mut app, KeyCode::Char('l'));
    let (source, pad) = key(&app);
    assert_eq!(source, Some(drums_id(&app)));
    assert!(pad.is_some(), "l did not step onto a pad");
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(key(&app), (Some(drums_id(&app)), None), "h did not step back to the whole kit");
}

/// **Every key change undoes and redoes**, one step each.
#[test]
fn a_key_change_undoes_and_redoes() {
    let mut app = app();
    press(&mut app, KeyCode::Enter);
    let kick = line_of(&app, "kick");
    app.choose_side_line(Some(kick));
    assert_eq!(key(&app).1, Some(KICK));
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(key(&app), (None, None), "undo did not take the key back");
    press_ctrl(&mut app, 'r');
    assert_eq!(key(&app), (Some(drums_id(&app)), Some(KICK)), "redo did not bring the kick back");
}

/// **The mouse:** a click on the source opens the picker, a click on a
/// line chooses it, and a right-click on the source opens it too.
#[test]
fn a_click_opens_the_picker_and_a_click_chooses() {
    for (w, h) in [(140, 40), (60, 16)] {
        let mut app = app();
        frame_at(&mut app, w, h);
        let at = spot(&app, Target::Control(Control::Fx(COMP_ROW_KEY)));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
        frame_at(&mut app, w, h);
        assert!(app.nav.side_picker.is_some(), "a click on the source did not open the picker at {w}x{h}");
        let kick = line_of(&app, "kick");
        // The cursor walked to the kick, so the line is on the screen.
        while app.nav.side_picker.as_ref().unwrap().cursor < kick {
            press(&mut app, KeyCode::Char('j'));
        }
        frame_at(&mut app, w, h);
        let line = spot(&app, Target::SideRow(kick));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), line, KeyModifiers::NONE);
        assert_eq!(key(&app).1, Some(KICK), "a click on the kick did not choose it at {w}x{h}");

        frame_at(&mut app, w, h);
        let at = spot(&app, Target::Control(Control::Fx(COMP_ROW_KEY)));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
        assert!(app.nav.side_picker.is_some(), "a right-click on the source did not open the picker at {w}x{h}");
        frame_at(&mut app, w, h);
        // A click off it puts it away.
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (0, 0), KeyModifiers::NONE);
        assert!(app.nav.side_picker.is_none(), "a click off the picker left it up at {w}x{h}");
    }
}

/// On the compressor's face the knobs walk in the panel's order, and
/// Enter on the source opens the same list rather than asking for a value.
#[test]
fn the_face_walks_to_the_source_and_enter_opens_the_list() {
    let mut app = app();
    app.nav.device_views.set_face(phosphor_app::device::FaceDevice::Compressor, true);
    app.nav.clip_view.fx.band = 0;
    for _ in 0..COMP_LIST_ORDER.place(COMP_ROW_KEY) {
        press(&mut app, KeyCode::Char('j'));
    }
    assert_eq!(app.nav.clip_view.fx.band, COMP_ROW_KEY, "the face walked the rows out of the panel's order");
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.side_picker.is_some(), "enter on the face's source did not open the list");
}

/// **A song saved with a pad key opens with it**, and the engine is told
/// once — one set of pad buffers, not one per pass of the load.
#[test]
fn a_pad_key_round_trips_and_is_sent_once() {
    let dir = std::env::temp_dir().join(format!("phosphor-sidechain-{}-roundtrip", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pads.phos");
    let mut saving = app();
    let here = comp_at(&saving);
    let drums = drums_id(&saving);
    saving.set_key(here, Some(drums), Some(KICK));
    saving.do_save(&path.to_string_lossy());

    let mut reopened = crate::test_mouse::app();
    let _ = reopened.drain_mixer_commands();
    reopened.do_load(&path.to_string_lossy());
    let bass = reopened.nav.tracks.iter().find(|t| t.name == "Bass").unwrap();
    assert_eq!(bass.fx_chain[0].key.pad, Some(KICK), "the pad did not come back");
    let sent = reopened
        .drain_mixer_commands()
        .iter()
        .filter(|c| matches!(c, MixerCommand::SetKeyPad { pad: Some(_), .. }))
        .count();
    assert_eq!(sent, 1, "the pad key was sent {sent} times on load");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **One key per insert.** A second compressor on the strip starts with no
/// key and takes one of its own; each undoes on its own; a copied slot
/// brings its key, and a paste onto the track it keys off clears it and
/// says so.
#[test]
fn two_slots_on_one_strip_keep_two_keys() {
    let mut app = app();
    let bass = app.nav.track_cursor;
    let drums = drums_id(&app);
    let lead = app.nav.tracks.iter().find(|t| t.name == "Lead").and_then(|t| t.mixer_id).unwrap();
    let first = KeyAt { track: bass, slot: 0 };
    app.set_key(first, Some(drums), Some(KICK));
    let outcome = app.nav.add_fx(FxType::Compressor);
    app.apply_fx_add(outcome);
    let second = KeyAt { track: bass, slot: 1 };
    let key_at = |app: &App, at: KeyAt| app.nav.tracks[at.track].fx_chain[at.slot].key.source;
    assert_eq!(key_at(&app, second), None, "a new compressor took another slot's key");
    let _ = app.drain_mixer_commands();
    app.set_key(second, Some(lead), None);
    assert_eq!((key_at(&app, first), key_at(&app, second)), (Some(drums), Some(lead)));
    assert!(
        app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetKeySource { slot: 1, source: Some(id), .. } if *id == lead)),
        "the second slot's key never reached the engine"
    );

    // Undo takes back the second's key and leaves the first's.
    press(&mut app, KeyCode::Char('u'));
    assert_eq!((key_at(&app, first), key_at(&app, second)), (Some(drums), None));
    press_ctrl(&mut app, 'r');
    assert_eq!(key_at(&app, second), Some(lead));

    // Copied onto the drums, the kick-keyed compressor would key off its
    // own track: the paste clears that key and says so.
    app.copy_fx(0);
    app.nav.track_cursor = app.nav.tracks.iter().position(|t| t.mixer_id == Some(drums)).unwrap();
    app.paste_fx(None);
    let pasted = app.nav.current_track().unwrap().fx_chain.last().unwrap();
    assert_eq!(pasted.fx_type, FxType::Compressor);
    assert_eq!(pasted.key.source, None, "a strip was left keyed off itself");
    let said = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(said.contains("cleared") && said.chars().count() <= 60, "{said:?}");

    // ...and onto another track it keeps its key.
    app.nav.track_cursor = app.nav.tracks.iter().position(|t| t.mixer_id == Some(lead)).unwrap();
    app.paste_fx(None);
    let pasted = app.nav.current_track().unwrap().fx_chain.last().unwrap();
    assert_eq!((pasted.key.source, pasted.key.pad), (Some(drums), Some(KICK)), "a pasted slot lost its key");
}

/// **A pad that goes says so**, and its key is kept for the undo that
/// brings the pad back.
#[test]
fn a_gone_pad_says_so_once() {
    let mut app = app();
    let drums = drums_id(&app);
    // A pad that only a clip plays: its notes deleted, it is gone.
    let here = comp_at(&app);
    app.write_key_source(here, Some(drums), Some(PadRange::note(70)));
    app.watch_pad_keys();
    let said = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(said.contains("is gone"), "a gone pad said nothing: {said:?}");
    assert!(said.chars().count() <= 60, "the message is too long: {said}");
    app.status_message = None;
    app.watch_pad_keys();
    assert!(app.status_message.is_none(), "a gone pad was announced twice");
    assert_eq!(key(&app).1, Some(PadRange::note(70)), "the key was thrown away");
    let text = screen(&app, 140, 40);
    assert!(text.contains("pad gone"), "the source does not say the pad has gone:\n{text}");
}
