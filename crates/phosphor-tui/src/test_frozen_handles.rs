//! A frozen track's sound is in its frozen audio: an edit there asks to
//! unfreeze it first, with the mouse as with the keys. Every kind of
//! picture handle, a readout's number, an EQ chip, a drawbar, the wheel and
//! a dot's double click ask the question and change nothing.

use phosphor_app::state::{FxType, FxView, InstrumentType};

use crate::app::App;
use crate::test_mouse::frame_at;
use crate::test_picture_handles::{cell_of, double, drag, handle_of, wheel, BIG};
use crate::ui::hit::{Control, Target};

pub(crate) fn freeze(app: &mut App) {
    let track = app.nav.track_cursor;
    let tempo = std::sync::Arc::clone(&app.nav.tempo);
    app.nav.tracks[track].frozen =
        Some(phosphor_app::freeze::Frozen::new(std::path::PathBuf::from("frozen.samples/freeze/t.wav"), None, tempo, None));
    frame_at(app, BIG.0, BIG.1);
}

/// Everything a drag could have changed on the track: its panel and every
/// effect's settings.
fn sound(app: &App) -> (Vec<f32>, Vec<Vec<f32>>) {
    let t = app.nav.current_track().unwrap();
    (t.synth_params.clone(), t.fx_chain.iter().map(|f| f.params.clone()).collect())
}

/// `act` on a frozen copy of `app` asks to unfreeze and changes nothing.
fn asks(mut app: App, what: &str, act: impl FnOnce(&mut App)) {
    freeze(&mut app);
    let before = sound(&app);
    act(&mut app);
    assert!(app.nav.confirm_modal.open, "{what}: no unfreeze question");
    assert!(app.nav.confirm_modal.message.contains("frozen"), "{what}: asked {:?}", app.nav.confirm_modal.message);
    assert_eq!(sound(&app), before, "{what}: a frozen track changed");
}

fn fx(effect: FxType, face: bool) -> App {
    let mut app = crate::test_mouse_controls::fx_app(&[effect], face);
    frame_at(&mut app, BIG.0, BIG.1);
    app
}

fn inst(instrument: InstrumentType, face: bool) -> App {
    let mut app = if face { crate::test_mouse_controls::inst_app(instrument) } else { crate::test_mouse_controls::panel_app(instrument) };
    frame_at(&mut app, BIG.0, BIG.1);
    app
}

/// Drag the handle whose first control is `control` a few cells right and up.
fn drag_handle(app: &mut App, control: Control) {
    let at = cell_of(app, handle_of(app, control));
    drag(app, BIG, at, (at.0 + 4, at.1.saturating_sub(1)));
}

#[test]
fn every_handle_asks_before_it_edits_a_frozen_track() {
    for face in [true, false] {
        asks(fx(FxType::Eq, face), "an EQ dot", |a| drag_handle(a, Control::EqParam(3, FxView::FREQ)));
        asks(fx(FxType::Eq, face), "an EQ dot's double click", |a| {
            let at = cell_of(a, handle_of(a, Control::EqParam(3, FxView::FREQ)));
            double(a, BIG, at);
        });
        asks(fx(FxType::Eq, face), "an EQ readout number", |a| {
            let r = a.mouse.hits.find(Target::Control(Control::EqParam(0, FxView::FREQ))).expect("the readout's frequency");
            drag(a, BIG, (r.x, r.y), (r.x, r.y.saturating_sub(3)));
        });
        asks(fx(FxType::Compressor, face), "the compressor's knee", |a| {
            drag_handle(a, Control::Fx(phosphor_dsp::fx::compressor::PARAM_THRESHOLD_DB));
        });
        asks(fx(FxType::Delay, face), "the delay's first repeat", |a| drag_handle(a, Control::Fx(phosphor_dsp::fx::delay::PARAM_DIVISION)));
        asks(inst(InstrumentType::Synth, face), "a synth's filter corner", |a| drag_handle(a, Control::Inst(phosphor_dsp::synth::P_CUTOFF)));
    }
    asks(fx(FxType::Eq, false), "an EQ chip", |a| {
        let r = a.mouse.hits.find(Target::Control(Control::EqBand(3))).expect("band 4's chip");
        drag(a, BIG, (r.x + 2, r.y), (r.x + 6, r.y));
    });
    asks(fx(FxType::Eq, true), "the wheel on a picked dot", |a| {
        let at = cell_of(a, handle_of(a, Control::EqParam(3, FxView::FREQ)));
        a.nav.clip_view.fx.band = 3;
        wheel(a, BIG, at, true);
    });
    asks(fx(FxType::Gate, false), "the gate's threshold", |a| drag_handle(a, Control::Fx(phosphor_dsp::fx::gate::PARAM_THRESHOLD)));
    asks(fx(FxType::Filter, false), "the filter's corner", |a| drag_handle(a, Control::Fx(phosphor_dsp::fx::filter::PARAM_CUTOFF)));
    asks(inst(InstrumentType::Juno60, true), "an envelope corner", |a| {
        a.nav.point_at_control(20, false);
        frame_at(a, BIG.0, BIG.1);
        drag_handle(a, Control::Inst(20));
    });
    asks(inst(InstrumentType::B3, false), "a drawbar on the panel strip", |a| {
        let r = a.mouse.hits.spots().find_map(|(r, t)| matches!(t, Target::Drawbar { .. }).then_some(r)).expect("a drawbar");
        drag(a, BIG, (r.x, r.y), (r.x, r.y + 2));
    });
}

/// A sampler's trim markers, dragged on a frozen track, ask first and move
/// nothing, as the trim strip's keys do.
#[test]
fn the_trim_markers_ask_before_they_edit_a_frozen_track() {
    let mut app = crate::test_mouse_gestures::trim_app();
    freeze(&mut app);
    let region = |a: &App| {
        let layer = &a.nav.current_track().unwrap().sampler.as_deref().unwrap().edited().unwrap().layers[0];
        (layer.start_frame, layer.end_frame)
    };
    let before = region(&app);
    let wave = app.mouse.hits.find(Target::Wave).expect("the waveform");
    drag(&mut app, BIG, (wave.x + 2, wave.y), (wave.x + 8, wave.y));
    assert!(app.nav.confirm_modal.open, "no unfreeze question");
    assert_eq!(region(&app), before, "a frozen sampler's trim moved");
}

/// A playground circle's EQ belongs to the circle: with the track under the
/// cursor frozen, its keys and its dot both edit it and ask nothing.
#[test]
fn a_circles_eq_edits_without_asking_about_a_frozen_track() {
    use crossterm::event::KeyCode;
    use crate::test_support::press;
    let mut app = crate::test_playground::song();
    crate::test_playground::with_circles(&mut app);
    app.nav.playground_screen.cursor = 0;
    frame_at(&mut app, BIG.0, BIG.1);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('a'));
    crate::test_support::pick_fx(&mut app, phosphor_app::state::fx_browser::Entry::Fx(FxType::Eq));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    freeze(&mut app);
    let params = |a: &App| a.nav.playground.slots[0].fx[0].params.clone();
    let was = params(&app);
    press(&mut app, KeyCode::Char('l'));
    assert!(!app.nav.confirm_modal.open, "the keys asked about the track");
    assert_ne!(params(&app), was, "the keys turned nothing");
    let was = params(&app);
    drag_handle(&mut app, Control::EqParam(3, FxView::FREQ));
    assert!(!app.nav.confirm_modal.open, "the mouse asked about the track");
    assert_ne!(params(&app), was, "the dot moved nothing");
}
