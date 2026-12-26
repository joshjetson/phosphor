//! The CS-80 on its panel and its face, driven as a player drives it: keys
//! and the mouse in through `handle_event`, the panel, the screen and what
//! the live door sent read back.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::{ClipTab, ClipViewFocus, InstrumentType, Pane};
use phosphor_dsp::cs80::{self, ch, C_AFTER_LV, C_ATTACK, C_LPF, CH_STRIDE, P_MIX};

use crate::app::App;
use crate::test_mouse::{frame_at, mouse};
use crate::test_support::press;
use crate::ui::hit::{KeyRoom, Target};

/// A CS-80 track, its face in front with the keys, the cursor on `at`.
fn cs80_at(at: usize) -> App {
    let mut app = crate::test_mouse::app();
    app.create_instrument_track(InstrumentType::Cs80);
    app.nav.clip_view_visible = true;
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::InstConfig;
    app.nav.clip_view.synth_param_cursor = at;
    let _ = app.drain_mixer_commands();
    app
}

fn params(app: &App) -> Vec<f32> {
    app.nav.current_track().unwrap().synth_params.clone()
}

/// Every cell of a `w` × `h` screen whose target `wanted` takes.
fn cells(app: &App, (w, h): (u16, u16), wanted: impl Fn(Target) -> bool) -> Vec<((u16, u16), Target)> {
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter_map(|(x, y)| app.mouse.hits.at(x, y).filter(|&(_, t)| wanted(t)).map(|(_, t)| ((x, y), t)))
        .collect()
}

fn left(app: &mut App, kind: fn(MouseButton) -> MouseEventKind, at: (u16, u16)) {
    mouse(app, kind(MouseButton::Left), at, KeyModifiers::NONE);
}

// ── Keys ──

/// `o` jumps to the same control on the other channel and back; a held
/// control stays held; on a global page it says where it works.
#[test]
fn o_jumps_between_the_channels() {
    let mut app = cs80_at(ch(0, C_LPF));
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.nav.clip_view.synth_param_cursor, ch(1, C_LPF));
    // On the panel, Enter holds the control.
    press(&mut app, KeyCode::Char('v'));
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.clip_view.synth_locked);
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.nav.clip_view.synth_param_cursor, ch(0, C_LPF));
    assert!(app.nav.clip_view.synth_locked, "the held control was let go");

    let mut global = cs80_at(P_MIX);
    press(&mut global, KeyCode::Char('o'));
    assert_eq!(global.nav.clip_view.synth_param_cursor, P_MIX);
    assert!(global.live_status().is_some_and(|s| s.contains("I or II page")));
}

/// `y` copies channel I, `p` on channel II lays it down as one undo step,
/// `u` takes it back.
#[test]
fn y_and_p_copy_a_channel_as_one_step() {
    let mut app = cs80_at(ch(0, C_ATTACK));
    let before = params(&app);
    assert_ne!(before[ch(0, 0)..ch(0, CH_STRIDE)], before[ch(1, 0)..ch(1, CH_STRIDE)], "the default patch's channels differ");
    press(&mut app, KeyCode::Char('y'));
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Char('p'));
    let after = params(&app);
    assert_eq!(after[ch(0, 0)..ch(0, CH_STRIDE)], after[ch(1, 0)..ch(1, CH_STRIDE)]);
    assert_eq!(after[..cs80::GLOBAL_COUNT], before[..cs80::GLOBAL_COUNT], "a global moved");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(params(&app), before, "one u did not take the paste back");
}

/// Nothing copied, or a global page: `p` says what to do and changes
/// nothing.
#[test]
fn p_with_nothing_copied_says_so() {
    let mut app = cs80_at(ch(1, C_AFTER_LV));
    let before = params(&app);
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(params(&app), before);
    assert!(app.live_status().is_some_and(|s| s.contains("nothing copied")));
}

// ── The face's ribbon and keys ──

/// At 60×16 the strip is not drawn, and the face draws at every small size
/// without a panic.
#[test]
fn the_strip_hides_in_a_small_terminal() {
    let mut app = cs80_at(0);
    for (w, h) in [(60, 16), (60, 20), (80, 24), (61, 17), (200, 60)] {
        frame_at(&mut app, w, h);
    }
    frame_at(&mut app, 60, 16);
    assert!(cells(&app, (60, 16), |t| t == Target::Ribbon).is_empty(), "the ribbon is drawn at 60×16");
    assert!(cells(&app, (60, 16), |t| matches!(t, Target::PianoKey(KeyRoom::Face, _))).is_empty());
}

/// At 140×40 every cell of the ribbon takes a press as the reference — the
/// bend's centre — and letting go there sends the centre again.
#[test]
fn every_ribbon_cell_is_a_reference() {
    let mut app = cs80_at(0);
    frame_at(&mut app, 140, 40);
    let ribbon = cells(&app, (140, 40), |t| t == Target::Ribbon);
    assert!(ribbon.len() > 60, "the ribbon is {} cells", ribbon.len());
    for (at, _) in ribbon {
        app.live_sent.clear();
        left(&mut app, MouseEventKind::Down, at);
        left(&mut app, MouseEventKind::Up, at);
        assert_eq!(app.live_sent, [[0xE0, 0x00, 0x40], [0xE0, 0x00, 0x40]], "at {at:?}");
    }
}

/// A drag along the ribbon bends by how far it has gone in ribbon widths;
/// letting go springs back at once.
#[test]
fn a_drag_on_the_ribbon_bends_and_springs_back() {
    let mut app = cs80_at(0);
    frame_at(&mut app, 140, 40);
    let ribbon = cells(&app, (140, 40), |t| t == Target::Ribbon);
    let (start, y) = ribbon[0].0;
    let width = ribbon.len() as u16;
    app.live_sent.clear();
    left(&mut app, MouseEventKind::Down, (start, y));
    left(&mut app, MouseEventKind::Drag, (start + width / 2, y));
    let bent = app.live_sent.last().copied().unwrap();
    let value = i32::from(bent[1]) | (i32::from(bent[2]) << 7);
    assert!((value - (8_192 + 8_191 / 2)).abs() < 200, "half a ribbon bent to {value}");
    left(&mut app, MouseEventKind::Up, (start + width / 2, y));
    assert_eq!(app.live_sent.last(), Some(&[0xE0, 0x00, 0x40]));
    assert_eq!(app.nav.undo_stack.done().len(), 0, "a bend is not an edit");
}

/// At 140×40 every key cell plays its own note and lets it go.
#[test]
fn every_face_key_plays_its_note() {
    let mut app = cs80_at(0);
    frame_at(&mut app, 140, 40);
    let keys = cells(&app, (140, 40), |t| matches!(t, Target::PianoKey(KeyRoom::Face, _)));
    assert!(keys.len() > 100, "the keys are {} cells", keys.len());
    for (at, target) in keys {
        let Target::PianoKey(_, note) = target else { unreachable!() };
        app.live_sent.clear();
        left(&mut app, MouseEventKind::Down, at);
        left(&mut app, MouseEventKind::Up, at);
        assert_eq!(app.live_sent.first().map(|m| (m[0], m[1])), Some((0x90, note)), "at {at:?}");
        assert_eq!(app.live_sent.last().map(|m| (m[0], m[1])), Some((0x80, note)), "at {at:?}");
    }
}

/// A key held and dragged up is pressed harder, a sixth a row, staying on
/// its note; letting go lets the pressure go before the note.
#[test]
fn a_key_dragged_up_is_pressed_harder() {
    let mut app = cs80_at(0);
    frame_at(&mut app, 140, 40);
    let keys = cells(&app, (140, 40), |t| t == Target::PianoKey(KeyRoom::Face, 60));
    // The lowest row of middle C: the white key's foot, under no black key.
    let &((x, y), _) = keys.iter().max_by_key(|((_, y), _)| *y).unwrap();
    app.live_sent.clear();
    left(&mut app, MouseEventKind::Down, (x, y));
    for up in 1..=3 {
        left(&mut app, MouseEventKind::Drag, (x, y - up));
    }
    let pressures: Vec<u8> = app.live_sent.iter().filter(|m| m[0] == 0xA0).map(|m| m[2]).collect();
    assert_eq!(pressures, [21, 42, 63]);
    assert!(app.live_sent.iter().all(|m| m[1] == 60), "the note left its key: {:?}", app.live_sent);
    left(&mut app, MouseEventKind::Up, (x, y - 3));
    let tail: Vec<[u8; 3]> = app.live_sent.iter().rev().take(2).rev().copied().collect();
    assert_eq!(tail, [[0xA0, 60, 0], [0x80, 60, 0]]);
}

/// Dragged across, a key glides from key to key as the other keyboards do,
/// and sends no pressure.
#[test]
fn a_key_dragged_across_glides() {
    let mut app = cs80_at(0);
    frame_at(&mut app, 140, 40);
    let keys = cells(&app, (140, 40), |t| t == Target::PianoKey(KeyRoom::Face, 60));
    let &((x, y), _) = keys.iter().max_by_key(|((_, y), _)| *y).unwrap();
    app.live_sent.clear();
    left(&mut app, MouseEventKind::Down, (x, y));
    left(&mut app, MouseEventKind::Drag, (x + 2, y));
    left(&mut app, MouseEventKind::Up, (x + 2, y));
    let notes: Vec<(u8, u8)> = app.live_sent.iter().map(|m| (m[0], m[1])).collect();
    assert_eq!(notes, [(0x90, 60), (0x80, 60), (0x90, 62), (0x80, 62)]);
}
