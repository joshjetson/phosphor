//! The smaller effect pictures' handles and the arrows by an effect's
//! sound name, grabbed as a terminal reports the mouse — SGR bytes through
//! the real event loop: a time unit's A and B, a pitch shifter's ▼, a
//! utility's image bar and a saturator's curve each turn their controls
//! from every cell they answer on, one undo step a drag, and ask first on
//! a frozen track.

use crossterm::event::KeyCode;

use phosphor_app::state::FxType;
use phosphor_dsp::fx::{pitch, saturator, time_processor as time, utility};

use crate::app::App;
use crate::test_mouse::frame_at;
use crate::test_picture_handles::{click, drag, handle_of, wheel, BIG, SMALL};
use crate::test_support::press;
use crate::ui::hit::{Control, Handle, Target};

fn fx(effect: FxType, size: (u16, u16)) -> App {
    let mut app = crate::test_mouse_controls::fx_app(&[effect], false);
    frame_at(&mut app, size.0, size.1);
    app
}

fn param(app: &App, control: usize) -> f32 {
    app.nav.current_track().unwrap().fx_chain[0].params[control]
}

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

/// Every cell `handle` answers on in the last frame.
fn cells_of(app: &App, handle: Handle) -> Vec<(u16, u16)> {
    let mut cells: Vec<(u16, u16)> = app
        .mouse
        .hits
        .spots()
        .filter(|&(_, t)| t == Target::Handle(handle))
        .flat_map(|(r, _)| (r.x..r.right()).flat_map(move |x| (r.y..r.bottom()).map(move |y| (x, y))))
        .collect();
    cells.sort_unstable();
    cells.dedup();
    cells
}

/// One effect's handle: the control it is found by, the one a drag moves
/// and which way, and the drag.
struct Case {
    effect: FxType,
    found_by: usize,
    moves: usize,
    by: (i16, i16),
}

const CASES: [Case; 5] = [
    Case { effect: FxType::TimeProcessor, found_by: time::PARAM_DELAY_A, moves: time::PARAM_DELAY_A, by: (3, 0) },
    Case { effect: FxType::TimeProcessor, found_by: time::PARAM_DELAY_A, moves: time::PARAM_DEPTH_A, by: (0, 2) },
    Case { effect: FxType::PitchShifter, found_by: pitch::PARAM_SEMI, moves: pitch::PARAM_SEMI, by: (3, 0) },
    Case { effect: FxType::Utility, found_by: utility::PARAM_WIDTH, moves: utility::PARAM_WIDTH, by: (3, 0) },
    Case { effect: FxType::Saturator, found_by: saturator::PARAM_DRIVE, moves: saturator::PARAM_DRIVE, by: (0, 2) },
];

fn moved((x, y): (u16, u16), (dx, dy): (i16, i16)) -> (u16, u16) {
    (x.saturating_add_signed(dx), y.saturating_add_signed(-dy))
}

/// From every cell of each handle, a drag right or up raises its control
/// — and only a press inside the picture can, so no cell is dead — the
/// drag one undo step that `u` takes back whole. On the big screen, and
/// on the small one wherever the picture still fits.
#[test]
fn every_cell_of_the_smaller_handles_turns_its_control() {
    for size in [BIG, SMALL] {
        for case in &CASES {
            let app = fx(case.effect, size);
            // Every handle the control has — a bar and its edge are two.
            let mut cells: Vec<(u16, u16)> = app
                .mouse
                .hits
                .spots()
                .filter_map(|(_, t)| match t {
                    Target::Handle(h) if h.first() == Some(Control::Fx(case.found_by)) => Some(h),
                    _ => None,
                })
                .flat_map(|h| cells_of(&app, h))
                .collect();
            cells.sort_unstable();
            cells.dedup();
            if cells.is_empty() {
                assert_eq!(size, SMALL, "{:?}: no handle at {size:?}", case.effect);
                continue;
            }
            for &cell in &cells {
                let mut app = fx(case.effect, size);
                let (was, before) = (param(&app, case.moves), steps(&app));
                drag(&mut app, size, cell, moved(cell, case.by));
                let at = format!("{:?} at {size:?} from {cell:?}", case.effect);
                assert!(param(&app, case.moves) > was, "{at}: {was} -> {}", param(&app, case.moves));
                assert_eq!(steps(&app), before + 1, "{at}: the drag is one undo step");
                press(&mut app, KeyCode::Char('u'));
                assert_eq!(param(&app, case.moves), was, "{at}: u took it back whole");
            }
        }
    }
}

/// The saturator's curve turns its drive on the wheel too, once the keys
/// are on the drive — the house wheel rule.
#[test]
fn the_wheel_on_the_saturator_curve_turns_the_drive_once_picked() {
    let mut app = fx(FxType::Saturator, BIG);
    let handle = handle_of(&app, Control::Fx(saturator::PARAM_DRIVE));
    let at = cells_of(&app, handle)[0];
    click(&mut app, BIG, at);
    let was = param(&app, saturator::PARAM_DRIVE);
    wheel(&mut app, BIG, at, true);
    assert!(param(&app, saturator::PARAM_DRIVE) > was);
}

/// The ◀ and ▶ either side of an effect's sound name step it, as h and l
/// on it: back and on, each one undo step.
#[test]
fn the_title_arrows_step_the_sound() {
    for effect in [FxType::Filter, FxType::Gate, FxType::Limiter, FxType::PitchShifter, FxType::Saturator, FxType::TimeProcessor, FxType::Vocoder] {
        let mut app = fx(effect, BIG);
        let nudges: Vec<_> = app.mouse.hits.spots().filter_map(|(r, t)| matches!(t, Target::Nudge(..)).then_some((r, t))).collect();
        let Some(&(on, Target::Nudge(Control::Fx(sound), true))) = nudges.iter().find(|(_, t)| matches!(t, Target::Nudge(_, true))) else {
            panic!("{effect:?}: no ▶ by the name");
        };
        let back = nudges.iter().find(|(_, t)| matches!(t, Target::Nudge(_, false))).expect("a ◀").0;
        let (was, before) = (param(&app, sound), steps(&app));
        click(&mut app, BIG, (on.x, on.y));
        let next = param(&app, sound);
        assert_ne!(next, was, "{effect:?}: ▶ stepped nothing");
        assert_eq!(steps(&app), before + 1, "{effect:?}");
        click(&mut app, BIG, (back.x, back.y));
        assert_eq!(param(&app, sound), was, "{effect:?}: ◀ did not step back");
    }
}

/// On a frozen track each handle and arrow asks to unfreeze and changes
/// nothing, as the keys do.
#[test]
fn the_smaller_handles_ask_first_on_a_frozen_track() {
    for case in &CASES {
        let mut app = fx(case.effect, BIG);
        crate::test_frozen_handles::freeze(&mut app);
        let cell = cells_of(&app, handle_of(&app, Control::Fx(case.found_by)))[0];
        let was = app.nav.current_track().unwrap().fx_chain[0].params.clone();
        drag(&mut app, BIG, cell, moved(cell, case.by));
        assert!(app.nav.confirm_modal.open, "{:?}: no unfreeze question", case.effect);
        assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params, was, "{:?}", case.effect);
    }
    let mut app = fx(FxType::Filter, BIG);
    crate::test_frozen_handles::freeze(&mut app);
    let on = app.mouse.hits.spots().find_map(|(r, t)| matches!(t, Target::Nudge(_, true)).then_some(r)).unwrap();
    let was = app.nav.current_track().unwrap().fx_chain[0].params.clone();
    click(&mut app, BIG, (on.x, on.y));
    assert!(app.nav.confirm_modal.open, "the arrow did not ask");
    assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params, was);
}
