//! A circle's own effects, driven the way the terminal drives them: Tab to
//! the active circle's rack and back, the add menu, a panel's knob turned
//! and undone, a bypass and a delete, the clicks that reach it, the engine
//! told by the circle and never a track, and the screen at its smallest.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::fx_browser::Entry;
use phosphor_app::state::FxType;
use phosphor_core::mixer::playground::LoopFx;
use phosphor_core::mixer::MixerCommand;

use crate::app::App;
use crate::test_mouse::{click, frame, mouse, space, spot};
use crate::test_playground::{song, with_circles};
use crate::test_support::{pick_fx, press, press_ctrl, press_shift, screen};
use crate::ui::hit::{Spot, Target};

/// The playground up with its two circles, the cursor on the first.
fn on_a_circle() -> App {
    let mut app = song();
    with_circles(&mut app);
    app.nav.playground_screen.cursor = 0;
    frame(&mut app);
    app
}

/// Tab, `a`, and Enter on the effects browser's row for `fx_type`.
fn add(app: &mut App, fx_type: FxType) {
    if app.nav.loop_fx().is_none() {
        press(app, KeyCode::Tab);
    }
    press(app, KeyCode::Char('a'));
    pick_fx(app, Entry::Fx(fx_type));
    press(app, KeyCode::Enter);
}

fn chain(app: &App) -> Vec<(FxType, bool)> {
    app.nav.playground.slots[0].fx.iter().map(|f| (f.fx_type, f.bypass)).collect()
}

/// Whether any command reached a track's, a bus's or the master's chain.
fn touched_a_strip(sent: &[MixerCommand]) -> bool {
    sent.iter().any(|c| {
        matches!(
            c,
            MixerCommand::AddFx { .. }
                | MixerCommand::InstallFx { .. }
                | MixerCommand::RemoveFx { .. }
                | MixerCommand::MoveFx { .. }
                | MixerCommand::SetFxParam { .. }
                | MixerCommand::SetFxBypass { .. }
        )
    })
}

/// Tab hands the keys to the active circle's rack and back: the clip view
/// the track's panels stand on is exactly as it was afterwards, and no
/// track's chain heard a word of it.
#[test]
fn tab_takes_the_circles_rack_and_gives_the_track_view_back() {
    let mut app = on_a_circle();
    let cv = &app.nav.clip_view;
    let before = (app.nav.focused_pane, cv.focus, cv.clip_tab, cv.fx.clone(), cv.fx_cursor, cv.fx_panel_tab);
    let _ = app.drain_mixer_commands();
    add(&mut app, FxType::Eq);
    assert_eq!(app.nav.playground_screen.fx.circle(), Some(app.nav.playground.slots[0].id));
    assert_eq!(chain(&app), [(FxType::Eq, false)]);
    assert!(screen(&app, 100, 30).contains("-- LOOP FX --"));
    // Enter opens it, its knob turns, Esc back to the rack, Tab out.
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.clip_view.fx.slot, Some(0));
    let was = app.nav.playground.slots[0].fx[0].params.clone();
    press(&mut app, KeyCode::Char('l'));
    assert_ne!(app.nav.playground.slots[0].fx[0].params, was, "the knob did not turn");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.clip_view.fx.slot, None);
    press(&mut app, KeyCode::Tab);
    assert!(app.nav.loop_fx().is_none());
    let cv = &app.nav.clip_view;
    assert_eq!((app.nav.focused_pane, cv.focus, cv.clip_tab, cv.fx.clone(), cv.fx_cursor, cv.fx_panel_tab), before);
    assert!(!touched_a_strip(&app.drain_mixer_commands()), "a loop's edit reached a track's chain");
    // Back on the circle, the rack is where it was left.
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.nav.clip_view.fx_cursor, 0);
}

/// A sweep of a knob is one undo step, and redo puts it back; a bypass and
/// a delete — asked first — are steps of their own.
#[test]
fn a_loops_knob_bypass_and_delete_undo_and_redo() {
    let mut app = on_a_circle();
    add(&mut app, FxType::Reverb);
    press(&mut app, KeyCode::Enter);
    let start = app.nav.playground.slots[0].fx[0].params.clone();
    for _ in 0..4 {
        press(&mut app, KeyCode::Char('l'));
    }
    let turned = app.nav.playground.slots[0].fx[0].params.clone();
    assert_ne!(turned, start);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.nav.playground.slots[0].fx[0].params, start, "the sweep was not one step");
    press_ctrl(&mut app, 'r');
    assert_eq!(app.nav.playground.slots[0].fx[0].params, turned);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(chain(&app), [(FxType::Reverb, true)]);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(chain(&app), [(FxType::Reverb, false)]);
    press(&mut app, KeyCode::Char('d'));
    assert!(app.nav.confirm_modal.open, "a delete did not ask");
    press(&mut app, KeyCode::Char('y'));
    assert!(chain(&app).is_empty());
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(chain(&app), [(FxType::Reverb, false)]);
}

/// While the circle plays, every edit reaches the engine by the circle: a
/// launch stages its chain, a new effect sends a fresh one, a knob its
/// value.
#[test]
fn a_playing_loops_edits_reach_the_engine_by_the_circle() {
    let mut app = on_a_circle();
    add(&mut app, FxType::Delay);
    press(&mut app, KeyCode::Tab);
    let _ = app.drain_mixer_commands();
    press(&mut app, KeyCode::Enter);
    let id = app.nav.playground.slots[0].id;
    let sent = app.drain_mixer_commands();
    assert!(sent.iter().any(|c| matches!(c, MixerCommand::LoopFx(LoopFx::Stage { slot, .. }) if *slot == id)), "the launch staged no chain");
    add(&mut app, FxType::Eq);
    let sent = app.drain_mixer_commands();
    assert!(sent.iter().any(|c| matches!(c, MixerCommand::LoopFx(LoopFx::Replace { slot, .. }) if *slot == id)));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('l'));
    let sent = app.drain_mixer_commands();
    assert!(sent.iter().any(|c| matches!(c, MixerCommand::LoopFx(LoopFx::Param { slot, fx: 0, .. }) if *slot == id)));
    assert!(!touched_a_strip(&sent));
}

/// The add menu's MIDI rows and its plugins say why not; `B` on a circle
/// takes all its effects out and back; `y`/`p` copy one to another circle.
#[test]
fn a_loop_refuses_midi_and_plugins_and_copies_an_effect() {
    let mut app = on_a_circle();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('a'));
    pick_fx(&mut app, Entry::Midi(phosphor_app::state::MidiFxType::Chord));
    press(&mut app, KeyCode::Enter);
    assert!(chain(&app).is_empty(), "a midi effect went on a loop");
    assert!(app.status_message.as_ref().is_some_and(|(m, _)| m.contains("midi effects")));
    // The plugins' row says why too: `l` on it is the way into them.
    pick_fx(&mut app, Entry::Plugins);
    assert!(app.status_message.as_ref().is_some_and(|(m, _)| m.contains("plugins go on a track")));
    press(&mut app, KeyCode::Esc);
    add(&mut app, FxType::Tape);
    press(&mut app, KeyCode::Char('y'));
    press(&mut app, KeyCode::Tab);
    press_shift(&mut app, 'B');
    assert_eq!(chain(&app), [(FxType::Tape, true)]);
    press_shift(&mut app, 'B');
    assert_eq!(chain(&app), [(FxType::Tape, false)]);
    // Onto the second circle.
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('p'));
    let second: Vec<FxType> = app.nav.playground.slots[1].fx.iter().map(|f| f.fx_type).collect();
    assert_eq!(second, [FxType::Tape]);
}

/// The fx line takes the keys at a click, an effect on it opens at one,
/// and a click on another circle carries the panel there.
#[test]
fn the_fx_line_and_a_circle_click_reach_the_panel() {
    let mut app = on_a_circle();
    click(&mut app, Target::Playground(Spot::Fx));
    assert!(app.nav.loop_fx().is_some(), "a click on the fx line did not take the keys");
    add(&mut app, FxType::Compressor);
    press(&mut app, KeyCode::Tab);
    frame(&mut app);
    click(&mut app, Target::Playground(Spot::FxSlot(0)));
    assert_eq!(app.nav.clip_view.fx.slot, Some(0), "a click on the effect did not open it");
    // A circle answers on the button coming up: the press only picks it.
    let at = spot(&app, Target::Playground(Spot::Name(1)));
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
    frame(&mut app);
    let second = app.nav.playground.slots[1].id;
    assert_eq!(app.nav.playground_screen.fx.circle(), Some(second));
    assert_eq!(app.nav.clip_view.fx.slot, None, "another circle's chain opened on the first's slot");
}

/// A song closing with the panel open gives the clip view back as it was,
/// and the next song's circles — strangers with the same ids — open at
/// their racks, not at the place left on the last song's.
#[test]
fn a_song_closing_lets_the_panel_go_and_forgets_its_place() {
    let mut app = on_a_circle();
    let cv = &app.nav.clip_view;
    let before = (app.nav.focused_pane, cv.focus, cv.clip_tab, cv.fx.clone(), cv.fx_cursor);
    add(&mut app, FxType::Eq);
    add(&mut app, FxType::Reverb);
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.clip_view.fx.slot.is_some());
    app.clear_song(phosphor_core::tempo_map::TempoMap::constant(phosphor_core::tempo_map::centibpm(120.0)));
    assert!(app.nav.loop_fx().is_none(), "the panel kept the keys over a new song");
    let cv = &app.nav.clip_view;
    assert_eq!((app.nav.focused_pane, cv.focus, cv.clip_tab, cv.fx.clone(), cv.fx_cursor), before);
    // The next song's first circle takes the first id again.
    if !app.nav.playground_screen.open {
        space(&mut app, 'x');
    }
    let index = app.nav.playground.add_track_slot(0, 0, "stranger".into());
    assert_eq!(app.nav.playground.slots[index].id, 0);
    app.nav.playground_screen.cursor = index;
    press(&mut app, KeyCode::Tab);
    assert!(app.nav.loop_fx().is_some());
    assert_eq!((app.nav.clip_view.fx.slot, app.nav.clip_view.fx_cursor), (None, 0), "the last song's place came back");
}

/// Undoing a loop's knob turns it back on the chain playing — a value
/// sent, never a fresh chain, so a delay's repeats play on.
#[test]
fn undoing_a_loops_knob_keeps_its_chain_playing() {
    let mut app = on_a_circle();
    add(&mut app, FxType::Delay);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('l'));
    let _ = app.drain_mixer_commands();
    press(&mut app, KeyCode::Char('u'));
    let sent = app.drain_mixer_commands();
    assert!(sent.iter().any(|c| matches!(c, MixerCommand::LoopFx(LoopFx::Param { .. }))), "the undo sent no knob");
    assert!(!sent.iter().any(|c| matches!(c, MixerCommand::LoopFx(LoopFx::Replace { .. }))), "the undo rebuilt the chain");
}

/// The panel at the smallest screen, shut and open, and on screens of
/// every odd size: drawn, never a crash.
#[test]
fn the_fx_panel_fits_every_screen() {
    let mut app = on_a_circle();
    let shut = screen(&app, 60, 16);
    assert!(shut.contains("tab edits"), "the fx line is missing at 60x16:\n{shut}");
    add(&mut app, FxType::Eq);
    press(&mut app, KeyCode::Enter);
    let open = screen(&app, 60, 16);
    assert!(open.contains("tab circles"), "{open}");
    for (w, h) in [(60, 16), (61, 17), (80, 24), (120, 40), (200, 60), (60, 9), (300, 12)] {
        let _ = screen(&app, w, h);
    }
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Tab);
    // Once on the fx line, once on the circle's ring.
    let shown = screen(&app, 80, 24);
    assert!(shown.matches("fx").count() >= 2, "the circle with effects shows no fx mark:\n{shown}");
}

/// A circle's effect panel has the signal too: the analyser listens at
/// the circle, by its id, and lets go when the panel does.
#[test]
fn a_circles_panel_taps_the_circle() {
    use phosphor_core::fx::tap::TapAt;
    let mut app = on_a_circle();
    add(&mut app, FxType::Eq);
    if app.nav.clip_view.fx.slot.is_none() {
        press(&mut app, KeyCode::Enter);
    }
    let id = app.nav.loop_fx().expect("the circle's rack").id;
    let _ = app.drain_mixer_commands();
    app.follow_analyser(0);
    let tapped = app.drain_mixer_commands().into_iter().any(|c| {
        matches!(c, MixerCommand::SetFxTap { at: TapAt::Circle(circle), tap: Some(ref t) } if circle == id && t.slot() == 0)
    });
    assert!(tapped, "no tap at the circle's effect");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Tab);
    app.follow_analyser(16);
    assert!(app.nav.analyser.is_none(), "the tap stayed with the panel gone");
}
