//! The effects' picture handles, grabbed as a terminal reports it through
//! the real event loop: the compressor's knee, the gate's threshold, the
//! filter's corner and the delay's first repeat each drag the controls
//! their knobs turn, one undo step a drag, on the panel and the face.

use crossterm::event::KeyCode;

use phosphor_app::state::FxType;

use crate::app::App;
use crate::test_mouse::frame_at;
use crate::test_picture_handles::{cell_of, drag, handle_of, BIG};
use crate::test_support::press;
use crate::ui::hit::Control;

fn fx_app(fx: FxType, face: bool) -> App {
    let mut app = crate::test_mouse_controls::fx_app(&[fx], face);
    frame_at(&mut app, BIG.0, BIG.1);
    app
}

fn param(app: &App, index: usize) -> f32 {
    app.nav.current_track().unwrap().fx_chain[0].params[index]
}

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

/// `fx`'s handle whose first control is row `first` dragged `across` and
/// `up` cells from where it is drawn: `more` says, for each control,
/// whether it is to have risen; one undo step, taken back by `u`.
fn drags(fx: FxType, face: bool, first: usize, (across, up): (i16, i16), checks: &[(usize, bool)]) {
    let mut app = fx_app(fx, face);
    let handle = handle_of(&app, Control::Fx(first));
    let from = cell_of(&app, handle);
    let before: Vec<f32> = checks.iter().map(|&(i, _)| param(&app, i)).collect();
    let undo = steps(&app);
    let to = (from.0.saturating_add_signed(across), from.1.saturating_add_signed(-up));
    drag(&mut app, BIG, from, to);
    let at = format!("{fx:?} face {face}: from {from:?} to {to:?}");
    for (&(index, rises), was) in checks.iter().zip(&before) {
        let now = param(&app, index);
        assert_eq!(now > *was, rises, "{at}: control {index} {was} -> {now}");
    }
    assert_eq!(steps(&app), undo + 1, "{at}: one undo step");
    press(&mut app, KeyCode::Char('u'));
    for (&(index, _), was) in checks.iter().zip(&before) {
        assert_eq!(param(&app, index), *was, "{at}: u took control {index} back");
    }
}

/// The compressor's knee: right is a higher threshold, the knee following
/// the hand along its fixed scale; up is a gentler ratio.
#[test]
fn the_compressors_knee_drags_threshold_and_ratio() {
    use phosphor_dsp::fx::compressor::{PARAM_RATIO, PARAM_THRESHOLD_DB};
    for face in [true, false] {
        let mut app = fx_app(FxType::Compressor, face);
        // A ratio with room to come down.
        app.nav.current_track_mut().unwrap().fx_chain[0].params[PARAM_RATIO] = 8.0;
        frame_at(&mut app, BIG.0, BIG.1);
        drags(FxType::Compressor, face, PARAM_THRESHOLD_DB, (-4, 0), &[(PARAM_THRESHOLD_DB, false)]);
        let knee = handle_of(&app, Control::Fx(PARAM_THRESHOLD_DB));
        let from = cell_of(&app, knee);
        let ratio = param(&app, PARAM_RATIO);
        drag(&mut app, BIG, from, (from.0, from.1 - 2));
        assert!(param(&app, PARAM_RATIO) < ratio, "face {face}: up did not make the ratio gentler");
        let from = cell_of(&app, knee);
        let to = (from.0 - 5, from.1);
        drag(&mut app, BIG, from, to);
        assert!(cell_of(&app, knee).0.abs_diff(to.0) <= 1, "face {face}: the knee did not follow the hand across");
    }
}

/// The gate's threshold on its meter follows the hand across.
#[test]
fn the_gates_threshold_follows_the_hand() {
    use phosphor_dsp::fx::gate::PARAM_THRESHOLD;
    drags(FxType::Gate, false, PARAM_THRESHOLD, (6, 0), &[(PARAM_THRESHOLD, true)]);
    let mut app = fx_app(FxType::Gate, false);
    let line = handle_of(&app, Control::Fx(PARAM_THRESHOLD));
    let from = cell_of(&app, line);
    let to = (from.0 + 9, from.1);
    drag(&mut app, BIG, from, to);
    assert!(cell_of(&app, line).0.abs_diff(to.0) <= 1, "the threshold's line did not follow the hand");
}

/// The filter's corner: right is a higher cutoff, up more resonance.
#[test]
fn the_filters_corner_drags_cutoff_and_resonance() {
    use phosphor_dsp::fx::filter::{PARAM_CUTOFF, PARAM_RESONANCE};
    drags(FxType::Filter, false, PARAM_CUTOFF, (-5, 2), &[(PARAM_CUTOFF, false), (PARAM_RESONANCE, true)]);
}

/// The delay's first repeat: right is a longer time — the division while
/// it follows the tempo — and up more feedback.
#[test]
fn the_delays_first_repeat_drags_time_and_feedback() {
    use phosphor_dsp::fx::delay::{PARAM_DIVISION, PARAM_FEEDBACK};
    for face in [true, false] {
        drags(FxType::Delay, face, PARAM_DIVISION, (2, 2), &[(PARAM_DIVISION, true), (PARAM_FEEDBACK, true)]);
    }
}
