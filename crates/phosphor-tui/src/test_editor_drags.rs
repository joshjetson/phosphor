//! The instruments' and editors' last dead places, clicked as a terminal
//! sends them — SGR bytes through the real event loop: a sampler zone's
//! end, the chop settings and a pad's sounds; the wavetable's playing frame
//! and its source list; the chordulator's split and the Tonnetz key chips;
//! a listen row's double click; a circle's double click that used to launch
//! twice; the help card's and the what's-new card's hint bar; the add
//! browser's patch count. Each answers as its key does.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::sampler::SamplerState;
use phosphor_app::state::{ClipTab, ClipViewFocus, FxType, InstrumentType, MidiFxType, Pane};
use phosphor_plugin::sample::SamplePcm;

use crate::app::App;
use crate::test_mouse::{frame_at, mouse};
use crate::test_picture_handles::{click, double, drag, handle_of, BIG};
use crate::test_support::press;
use crate::ui::hit::{Control, List, Target};

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

fn cells(app: &App, target: Target) -> Vec<(u16, u16)> {
    let mut all: Vec<(u16, u16)> = app
        .mouse
        .hits
        .spots()
        .filter(|&(_, t)| t == target)
        .flat_map(|(r, _)| (r.x..r.right()).flat_map(move |x| (r.y..r.bottom()).map(move |y| (x, y))))
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn single(app: &mut App, at: (u16, u16)) {
    app.mouse.last = None;
    click(app, BIG, at);
}

/// A sampler track on its pads tab.
fn sampler_app() -> App {
    let mut app = crate::test_mouse::app();
    app.create_instrument_track(InstrumentType::Sampler);
    app.nav.clip_view_visible = true;
    app.nav.focused_pane = Pane::ClipView;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::Pads;
    app
}

fn sampler(app: &App) -> &SamplerState {
    app.cursor_sampler().unwrap()
}

/// A zone over one octave in keys mode: its top end dragged right moves up
/// a key at a time to the key under the pointer, its bottom end dragged
/// left moves down, each drag one undo step.
#[test]
fn a_zones_ends_drag_along_the_rule() {
    let mut app = sampler_app();
    app.toggle_sampler_map_mode();
    app.sampler_follow_note(60);
    app.zone_octave();
    frame_at(&mut app, BIG.0, BIG.1);
    let (lo, hi) = (sampler(&app).zones[0].lo, sampler(&app).zones[0].hi);
    let rule = app.mouse.hits.spots().find_map(|(r, t)| matches!(t, Target::ZoneRule { .. }).then_some((r, t))).expect("no zone rule");
    let (rect, Target::ZoneRule { lo: from }) = rule else { unreachable!() };
    let pad = |x: u16| crate::ui::band_pad_at(from, usize::from(x - rect.x));
    let top = (rect.x..rect.right()).rev().find(|&x| pad(x) == hi).unwrap();
    let to = (rect.x..rect.right()).find(|&x| pad(x) == hi + 3).unwrap();
    let before = steps(&app);
    drag(&mut app, BIG, (top, rect.y), (to, rect.y));
    assert_eq!(sampler(&app).zones[0].hi, hi + 3, "the top end did not follow the pointer");
    assert_eq!(sampler(&app).zones[0].lo, lo, "the bottom end moved");
    assert_eq!(steps(&app), before + 1, "the drag is one undo step");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(sampler(&app).zones[0].hi, hi, "u took it back");
    frame_at(&mut app, BIG.0, BIG.1);
    let bottom = (rect.x..rect.right()).find(|&x| pad(x) == lo).unwrap();
    let to = (rect.x..rect.right()).find(|&x| pad(x) == lo - 2).unwrap();
    drag(&mut app, BIG, (bottom, rect.y), (to, rect.y));
    assert_eq!(sampler(&app).zones[0].lo, lo - 2, "the bottom end did not follow the pointer");
}

/// On a frozen track a zone's end and the wavetable's frame ask to
/// unfreeze first and move nothing, as their keys do.
#[test]
fn the_new_handles_ask_first_on_a_frozen_track() {
    let mut app = sampler_app();
    app.toggle_sampler_map_mode();
    app.sampler_follow_note(60);
    app.zone_octave();
    crate::test_frozen_handles::freeze(&mut app);
    let span = |app: &App| (sampler(app).zones[0].lo, sampler(app).zones[0].hi);
    let before = span(&app);
    let (rect, from) = app
        .mouse
        .hits
        .spots()
        .find_map(|(r, t)| match t {
            Target::ZoneRule { lo } => Some((r, lo)),
            _ => None,
        })
        .expect("no zone rule");
    let top = (rect.x..rect.right()).rev().find(|&x| crate::ui::band_pad_at(from, usize::from(x - rect.x)) == before.1).unwrap();
    drag(&mut app, BIG, (top, rect.y), (top + 6, rect.y));
    assert!(app.nav.confirm_modal.open, "the zone did not ask");
    assert_eq!(span(&app), before, "a frozen track's zone moved");

    let mut app = crate::test_mouse_controls::inst_app(InstrumentType::Wavetable);
    let index = phosphor_dsp::wavetable::panel::osc_param(0, phosphor_dsp::wavetable::panel::osc::POS);
    app.nav.clip_view.synth_param_cursor = index;
    crate::test_frozen_handles::freeze(&mut app);
    let at = crate::test_picture_handles::cell_of(&app, handle_of(&app, Control::Inst(index)));
    let was = app.nav.current_track().unwrap().synth_params[index];
    drag(&mut app, BIG, at, (at.0 + 3, at.1));
    assert!(app.nav.confirm_modal.open, "the table did not ask");
    assert_eq!(app.nav.current_track().unwrap().synth_params[index], was, "a frozen track's table moved");
}

/// A pad with two sounds: a click on each in the sound list picks it, as
/// `[` and `]` walk there.
#[test]
fn a_pads_sounds_click_in_its_list() {
    let mut app = sampler_app();
    let track = app.nav.track_cursor;
    let pad = SamplerState::pad_of_note(60).unwrap();
    for name in ["kick.wav", "clap.wav"] {
        let pcm = Arc::new(SamplePcm { data: vec![0.2; 4_410], channels: 1, sample_rate: 44_100.0 });
        app.nav.tracks[track].sampler.as_deref_mut().unwrap().add_wav_layer(pad, name.into(), pcm).unwrap();
    }
    app.sampler_follow_note(60);
    frame_at(&mut app, BIG.0, BIG.1);
    for row in [1, 0, 1] {
        let spot = cells(&app, Target::Row(List::Layers, row));
        assert!(!spot.is_empty(), "sound {row} is not in the list");
        for &cell in &spot {
            single(&mut app, cell);
            assert_eq!(app.nav.clip_view.sampler.layer, row, "a click at {cell:?}");
        }
    }
}

/// The chop screen's settings: every cell of a row picks it, a drag
/// across turns it as `l` does, and a double click never lands the chop.
#[test]
fn the_chop_settings_click_and_drag() {
    let dir = crate::test_chop::tests::scratch("clicks");
    let mut app = crate::test_chop::tests::loaded(&dir);
    press(&mut app, KeyCode::Char('c'));
    frame_at(&mut app, BIG.0, BIG.1);
    let rows: Vec<usize> = (0..12).filter(|&i| !cells(&app, Target::Row(List::Chop, i)).is_empty()).collect();
    assert!(rows.len() > 1, "no chop rows to click");
    let current = |app: &App| {
        let chop = app.nav.chop_here().unwrap();
        chop.rows().iter().position(|&r| r == chop.current()).unwrap()
    };
    for &row in rows.iter().rev() {
        for cell in cells(&app, Target::Row(List::Chop, row)) {
            single(&mut app, cell);
            assert_eq!(current(&app), row, "a click at {cell:?}");
        }
    }
    let row = *rows.last().unwrap();
    let at = cells(&app, Target::Row(List::Chop, row))[0];
    let value = |app: &App| {
        let chop = app.nav.chop_here().unwrap();
        chop.rows()[row].value(&chop.plan)
    };
    let was = value(&app);
    drag(&mut app, BIG, at, (at.0 + 2, at.1));
    assert_ne!(value(&app), was, "a drag across did not turn the setting");
    app.mouse.last = None;
    double(&mut app, BIG, at);
    assert!(app.nav.chop_here().is_some(), "a double click landed the chop");
}

/// The wavetable's stacked frames: the playing one dragged up turns the
/// position up, one undo step.
#[test]
fn the_wavetables_playing_frame_drags_through_the_table() {
    let mut app = crate::test_mouse_controls::inst_app(InstrumentType::Wavetable);
    let index = phosphor_dsp::wavetable::panel::osc_param(0, phosphor_dsp::wavetable::panel::osc::POS);
    let pos = Control::Inst(index);
    // The cursor on the position knob: the face's page with the table's
    // picture big.
    app.nav.clip_view.synth_param_cursor = index;
    frame_at(&mut app, BIG.0, BIG.1);
    let found = app.mouse.hits.spots().any(|(_, t)| matches!(t, Target::Handle(h) if h.first() == Some(pos)));
    assert!(found, "no table picture with a handle");
    let handle = handle_of(&app, pos);
    let at = crate::test_picture_handles::cell_of(&app, handle);
    let param = |app: &App| app.nav.current_track().unwrap().synth_params[match pos {
        Control::Inst(i) => i,
        _ => unreachable!(),
    }];
    let (was, before) = (param(&app), steps(&app));
    // Up the stack where the frames are stacked, across a lone frame.
    let to = if handle.up.is_some() { (at.0, at.1.saturating_sub(2)) } else { (at.0 + 3, at.1) };
    drag(&mut app, BIG, at, to);
    assert!(param(&app) > was, "the position did not rise: {was} -> {}", param(&app));
    assert_eq!(steps(&app), before + 1, "the drag is one undo step");
    // A tall screen stacks the frames: the playing one rides up the stack
    // with the pointer.
    let tall = (160, 90);
    let mut app = crate::test_mouse_controls::inst_app(InstrumentType::Wavetable);
    app.nav.clip_view.synth_param_cursor = index;
    app.nav.tracks[app.nav.track_cursor].synth_params[index] = 0.0;
    frame_at(&mut app, tall.0, tall.1);
    let handle = handle_of(&app, pos);
    assert!(handle.up.is_some(), "the frames are not stacked on a tall screen");
    let at = crate::test_picture_handles::cell_of(&app, handle);
    drag(&mut app, tall, at, (at.0, at.1.saturating_sub(3)));
    let now = crate::test_picture_handles::cell_of(&app, handle);
    assert!(param(&app) > 0.0, "the stack did not follow the pointer up");
    assert!(now.1.abs_diff(at.1 - 3) <= 1, "the playing frame is not under the pointer: {now:?}");
}

/// A synth with `device` as its only MIDI effect, its panel open.
fn midi_fx_app(device: MidiFxType, mode: Option<f32>) -> App {
    let mut app = crate::test_mouse::app();
    app.create_instrument_track(InstrumentType::Synth);
    let ti = app.nav.track_cursor;
    app.add_midi_fx(ti, device);
    if let Some(mode) = mode {
        app.write_midi_fx_param(ti, 0, phosphor_core::midi_fx::tonnetz::TONNETZ_MODE_PARAM, mode);
    }
    app.nav.clip_view.fx.open_midi(0);
    app.nav.clip_view.clip_tab = ClipTab::Fx;
    app.nav.clip_view_visible = true;
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    frame_at(&mut app, BIG.0, BIG.1);
    app
}

/// The chordulator's ▼ over the split, dragged right, follows the pointer
/// up the keys, as `l` on the split knob does.
#[test]
fn the_chordulators_split_drags_along_the_keys() {
    let mut app = midi_fx_app(MidiFxType::Chordulator, None);
    let split = Control::Fx(phosphor_core::midi_fx::CHORDULATOR_SPLIT_PARAM);
    let handle = handle_of(&app, split);
    let at = crate::test_picture_handles::cell_of(&app, handle);
    let read = |app: &App| app.nav.current_track().unwrap().midi_fx[0].params[phosphor_core::midi_fx::CHORDULATOR_SPLIT_PARAM];
    let was = read(&app);
    drag(&mut app, BIG, at, (at.0 + 6, at.1));
    assert!(read(&app) > was, "the split did not move up: {was} -> {}", read(&app));
    let now = crate::test_picture_handles::cell_of(&app, handle);
    assert!(now.0.abs_diff(at.0 + 6) <= 2, "the ▼ is not under the pointer: {now:?}");
}

/// Each Tonnetz key chip plays its key while pressed, as the key does.
#[test]
fn the_tonnetz_key_chips_play_their_keys() {
    let mut app = midi_fx_app(MidiFxType::Tonnetz, Some(3.0));
    let chips: Vec<(u16, u16, u8)> = app
        .mouse
        .hits
        .spots()
        .filter_map(|(r, t)| match t {
            Target::GridKey(k) if r.height == 3 => Some((r.x, r.y, k)),
            _ => None,
        })
        .collect();
    assert_eq!(chips.len(), 12, "the key chips");
    for (x, y, key) in chips {
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (x, y), KeyModifiers::NONE);
        app.settle_grab();
        assert_eq!(app.mouse.grab.as_ref().and_then(|g| g.sounding), Some(key), "the chip at {x} did not play {key}");
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (x, y), KeyModifiers::NONE);
        app.settle_grab();
    }
}

/// The wavetable's source list: every row clicks, and a click off it puts
/// it away, as Esc does.
#[test]
fn the_wavetables_source_list_clicks() {
    let mut app = crate::test_mouse_controls::panel_app(InstrumentType::Wavetable);
    app.nav.clip_view.synth_param_cursor = phosphor_dsp::wavetable::panel::filter_param(0, phosphor_dsp::wavetable::panel::filt::CUTOFF);
    press(&mut app, KeyCode::Char('a'));
    frame_at(&mut app, BIG.0, BIG.1);
    let rows: Vec<usize> = (0..40).filter(|&i| !cells(&app, Target::Row(List::ModSources, i)).is_empty()).collect();
    assert!(rows.len() > 2, "the source list has no rows to click");
    let cursor = |app: &App| match app.nav.wavetable_mod.mode {
        phosphor_app::wavetable::gesture::Mode::Choosing { cursor, .. } => cursor,
        _ => usize::MAX,
    };
    for &row in rows.iter().rev().take(4) {
        for cell in cells(&app, Target::Row(List::ModSources, row)) {
            single(&mut app, cell);
            assert_eq!(cursor(&app), row, "a click at {cell:?}");
        }
    }
    single(&mut app, (0, BIG.1 - 3));
    assert_eq!(cursor(&app), usize::MAX, "a click off the list did not put it away");
}

/// A limiter's listen row, double-clicked, throws as Enter on it does.
#[test]
fn a_listen_rows_double_click_throws_it() {
    let listen = |app: &App| crate::ui::fx::limiter_listening(&app.nav.current_track().unwrap().fx_chain[0]);
    let mut keyed = crate::test_mouse_controls::fx_app(&[FxType::Limiter], false);
    let mut clicked = crate::test_mouse_controls::fx_app(&[FxType::Limiter], false);
    frame_at(&mut clicked, BIG.0, BIG.1);
    let row = crate::ui::fx::LIMITER_ROW_LISTEN;
    let at = cells(&clicked, Target::Control(Control::Fx(row)))[0];
    double(&mut clicked, BIG, at);
    keyed.nav.clip_view.fx.band = row;
    press(&mut keyed, KeyCode::Enter);
    assert_ne!(format!("{:?}", listen(&clicked)), "Off", "the double click did not throw it");
    assert_eq!(format!("{:?}", listen(&clicked)), format!("{:?}", listen(&keyed)));
    assert!(!clicked.nav.input_modal.open, "it asked for a value to type");
}

/// A circle's double click launches it once, as one click does — not
/// twice, which stopped what the first click started.
#[test]
fn a_circles_double_click_launches_once() {
    use crate::ui::hit::Spot;
    let mut once = crate::test_playground::song();
    crate::test_playground::with_circles(&mut once);
    let mut twice = crate::test_playground::song();
    crate::test_playground::with_circles(&mut twice);
    for app in [&mut once, &mut twice] {
        frame_at(app, BIG.0, BIG.1);
    }
    let at = cells(&once, Target::Playground(Spot::Circle(0)))[0];
    single(&mut once, at);
    twice.mouse.last = None;
    double(&mut twice, BIG, at);
    assert_eq!(crate::test_playground::decks(&twice), crate::test_playground::decks(&once));
}

/// The help card's and the what's-new card's hint bars are their own keys,
/// each a button that does what it says.
#[test]
fn the_cards_hint_bars_are_their_own_keys() {
    let mut app = crate::test_mouse::app();
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.space_menu.topic.is_some(), "no help card open");
    frame_at(&mut app, BIG.0, BIG.1);
    let esc = Target::Key(KeyCode::Esc, KeyModifiers::NONE);
    let at = cells(&app, esc).last().copied().expect("no esc on the hint bar");
    single(&mut app, at);
    assert!(app.nav.space_menu.topic.is_none(), "esc on the bar did not put the card down");

    let mut app = crate::test_mouse::app();
    app.nav.whats_new.open = true;
    frame_at(&mut app, BIG.0, BIG.1);
    let text = crate::test_support::screen(&app, BIG.0, BIG.1);
    let bar = text.lines().last().unwrap_or("");
    assert!(bar.contains("read") && !bar.contains("mute"), "the pane's hints under the card: {bar}");
}

/// The add browser's "l all N →" over a sound's patches opens them, as `l`.
#[test]
fn the_add_browsers_patch_count_opens_the_patches() {
    let mut app = crate::test_mouse::app();
    crate::test_mouse::space(&mut app, 'a');
    frame_at(&mut app, BIG.0, BIG.1);
    let l = Target::Key(KeyCode::Char('l'), KeyModifiers::NONE);
    let Some(at) = app.mouse.hits.spots().find_map(|(r, t)| (t == l && r.width > 2).then_some((r.x + 1, r.y))) else {
        panic!("no patch count on the card");
    };
    single(&mut app, at);
    assert_eq!(app.nav.instrument_modal.column, phosphor_app::state::add_browser::Column::Patches, "l all did not open the patches");
}
