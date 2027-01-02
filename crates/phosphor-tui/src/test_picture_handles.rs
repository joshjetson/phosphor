//! The handles pictures draw, grabbed with the mouse the way a terminal
//! reports it — SGR bytes, through the real event loop, a frame between
//! passes: an EQ band's dot follows the hand across and up, on the face and
//! the panel, at the biggest and the smallest screens; the readout's
//! numbers drag; a synth's filter corner and envelope corners drag; each
//! drag is one undo step.

use crossterm::event::{Event, KeyCode};

use phosphor_app::state::{FxType, FxView, InstrumentType};

use crate::app::App;
use crate::test_mouse::frame_at;
use crate::test_support::press;
use crate::test_sgr::{report, sgr};
use crate::ui::hit::{Control, Handle, Target};

pub(crate) const BIG: (u16, u16) = (140, 42);
pub(crate) const SMALL: (u16, u16) = (60, 16);

/// Events through the loop the app runs — a pass, then a frame — until
/// they are all read, then more passes while a click still waits for its
/// frame or a drag is still held on its way, up to twelve.
///
/// The passes stop once nothing is left for one to do: each draws a whole
/// frame, and the every-cell sweeps run this for thousands of clicks, so
/// twelve idle frames a click were most of the suite's time. One more
/// pass and frame always follows the last event, as the main loop would
/// draw it.
pub(crate) fn run(app: &mut App, size: (u16, u16), events: Vec<Event>) {
    let mut queue = events.into_iter().peekable();
    while queue.peek().is_some() {
        app.drain_input(size, || queue.next());
        frame_at(app, size.0, size.1);
    }
    for pass in 0..12 {
        if pass > 0 && app.mouse.waiting.is_none() && app.mouse.grab.is_none() {
            break;
        }
        app.drain_input(size, || None);
        frame_at(app, size.0, size.1);
    }
}

/// A left press at `from`, the pointer dragged a cell at a time to `to`
/// (across, then up), and let go there — as iTerm2 sends it, the moves
/// each their own report.
pub(crate) fn drag(app: &mut App, size: (u16, u16), from: (u16, u16), to: (u16, u16)) {
    let mut events = vec![sgr(&report(0, from, false))];
    let (mut x, mut y) = from;
    while x != to.0 {
        x = if to.0 > x { x + 1 } else { x - 1 };
        events.push(sgr(&report(32, (x, y), false)));
    }
    while y != to.1 {
        y = if to.1 > y { y + 1 } else { y - 1 };
        events.push(sgr(&report(32, (x, y), false)));
    }
    run(app, size, events);
    run(app, size, vec![sgr(&report(0, to, true))]);
}

/// A left click at `at`, and a double one.
pub(crate) fn click(app: &mut App, size: (u16, u16), at: (u16, u16)) {
    run(app, size, vec![sgr(&report(0, at, false)), sgr(&report(0, at, true))]);
}

pub(crate) fn double(app: &mut App, size: (u16, u16), at: (u16, u16)) {
    let one = [sgr(&report(0, at, false)), sgr(&report(0, at, true))];
    run(app, size, [one.clone(), one].concat());
}

/// The wheel at `at`, up or down a notch.
pub(crate) fn wheel(app: &mut App, size: (u16, u16), at: (u16, u16), up: bool) {
    run(app, size, vec![sgr(&report(if up { 64 } else { 65 }, at, false))]);
}

/// Where `handle` stands on the screen: its own cell.
pub(crate) fn cell_of(app: &App, handle: Handle) -> (u16, u16) {
    let r = app.mouse.hits.find(Target::Handle(handle)).unwrap_or_else(|| panic!("{handle:?} is not drawn"));
    (r.x, r.y)
}

/// The handle whose first control is `control`, as last drawn.
pub(crate) fn handle_of(app: &App, control: Control) -> Handle {
    app.mouse
        .hits
        .spots()
        .find_map(|(_, t)| match t {
            Target::Handle(h) if h.first() == Some(control) => Some(h),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no handle for {control:?} is drawn"))
}

fn eq_app(face: bool, size: (u16, u16)) -> App {
    let mut app = crate::test_mouse_controls::fx_app(&[FxType::Eq], face);
    frame_at(&mut app, size.0, size.1);
    app
}

fn band_param(app: &App, band: usize, control: usize) -> f32 {
    app.nav.current_track().unwrap().fx_chain[0].params[band * FxView::CONTROLS + control]
}

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

/// A middling screen, where the curve is short.
const MIDDLING: (u16, u16) = (100, 30);

/// A band's dot dragged right and up lands under the pointer — give or take
/// the cell its steps allow — its frequency and gain up, the whole drag one
/// undo step that `u` takes back whole. On the face (the EQ's first view)
/// and the panel on a big screen, and the panel on a middling one, where
/// the face's knobs leave its curve no room. (At 60×16 neither has room for
/// the curve; the readout's numbers drag there — below.)
#[test]
fn an_eq_dot_follows_the_hand_and_is_one_undo_step() {
    for (face, size) in [(true, BIG), (false, BIG), (false, MIDDLING)] {
        for (across, up) in [(6, 2), (-5, -1)] {
            let mut app = eq_app(face, size);
            let dot = handle_of(&app, Control::EqParam(3, FxView::FREQ));
            let from = cell_of(&app, dot);
            let (hz, db) = (band_param(&app, 3, FxView::FREQ), band_param(&app, 3, FxView::GAIN));
            let before = steps(&app);
            let to = (from.0.saturating_add_signed(across), from.1.saturating_add_signed(-up));
            drag(&mut app, size, from, to);
            let now = cell_of(&app, dot);
            let at = format!("face {face} {size:?}: from {from:?} to {to:?}, dot at {now:?}");
            assert!(now.0.abs_diff(to.0) <= 1 && now.1.abs_diff(to.1) <= 1, "{at}");
            let (hz_now, db_now) = (band_param(&app, 3, FxView::FREQ), band_param(&app, 3, FxView::GAIN));
            assert_eq!(hz_now > hz, across > 0, "{at}: freq {hz} -> {hz_now}");
            assert_eq!(db_now > db, up > 0, "{at}: gain {db} -> {db_now}");
            assert_eq!(steps(&app), before + 1, "{at}: the drag is one undo step");
            press(&mut app, KeyCode::Char('u'));
            assert_eq!((band_param(&app, 3, FxView::FREQ), band_param(&app, 3, FxView::GAIN)), (hz, db), "{at}: u took it back whole");
        }
    }
}

/// Every cell a dot answers on — its own and the one either side — takes
/// hold of that band: a press there and a drag right raises its frequency
/// and no other band's.
#[test]
fn every_cell_of_a_dot_takes_hold_of_its_band() {
    let app = eq_app(true, BIG);
    for band in 1..7 {
        let dot = handle_of(&app, Control::EqParam(band, FxView::FREQ));
        let (x, y) = cell_of(&app, dot);
        for cx in x - 1..=x + 1 {
            let mut app = eq_app(true, BIG);
            if app.mouse.hits.at(cx, y).map(|(_, t)| t) != Some(Target::Handle(dot)) {
                // A neighbour's own cell wins where two dots sit close.
                continue;
            }
            let before: Vec<f32> = (0..8).map(|b| band_param(&app, b, FxView::FREQ)).collect();
            drag(&mut app, BIG, (cx, y), (cx + 3, y));
            for (b, was) in before.iter().enumerate() {
                let moved = band_param(&app, b, FxView::FREQ) != *was;
                assert_eq!(moved, b == band, "a drag from {cx},{y} on band {}'s dot moved band {}", band + 1, b + 1);
            }
        }
    }
}

/// The wheel over a band's dot, once the dot is picked, turns its Q; a
/// double click on it switches the band off and on, as `o` does.
#[test]
fn a_dots_wheel_turns_its_q_and_a_double_click_switches_it() {
    let size = BIG;
    let mut app = eq_app(true, size);
    let dot = handle_of(&app, Control::EqParam(3, FxView::FREQ));
    let at = cell_of(&app, dot);
    click(&mut app, size, at);
    assert_eq!(app.nav.clip_view.fx.band, 3, "a click picks the band");
    let q = band_param(&app, 3, FxView::Q);
    wheel(&mut app, size, at, true);
    assert!(band_param(&app, 3, FxView::Q) > q, "the wheel up raised the Q");
    let on = band_param(&app, 3, FxView::ON);
    let before = steps(&app);
    double(&mut app, size, at);
    assert_ne!(band_param(&app, 3, FxView::ON), on, "a double click switched the band");
    assert_eq!(steps(&app), before + 1, "one step, as o is");
    double(&mut app, size, at);
    assert_eq!(band_param(&app, 3, FxView::ON), on, "and back");
}

/// The readout's numbers drag their own controls: the Q the owner reached
/// for, the frequency and the gain — up more. On a small screen the line
/// is cut short, and whatever of it is drawn drags; the frequency always
/// is.
#[test]
fn the_readouts_numbers_drag_the_band_at_every_size() {
    for face in [true, false] {
        for size in [BIG, SMALL] {
            for control in [FxView::FREQ, FxView::GAIN, FxView::Q] {
                let mut app = eq_app(face, size);
                app.nav.clip_view.fx.band = 3;
                frame_at(&mut app, size.0, size.1);
                let target = Target::Control(Control::EqParam(3, control));
                let Some(rect) = app.mouse.hits.find(target) else {
                    assert!(size == SMALL && control != FxView::FREQ, "face {face} {size:?}: {target:?} not on the readout");
                    continue;
                };
                let before = band_param(&app, 3, control);
                let undo = steps(&app);
                let from = (rect.x, rect.y);
                drag(&mut app, size, from, (from.0, from.1.saturating_sub(3)));
                assert!(band_param(&app, 3, control) > before, "face {face} {size:?}: control {control} did not rise");
                assert_eq!(steps(&app), undo + 1, "face {face} {size:?}: one step");
            }
        }
    }
}

/// Every handle a picture registers, with the cell it takes.
fn handle_cells(app: &App) -> Vec<(ratatui::layout::Rect, Handle)> {
    app.mouse.hits.spots().filter_map(|(r, t)| if let Target::Handle(h) = t { Some((r, h)) } else { None }).collect()
}

/// In a window the pictures are drawn smooth over the same cells, and the
/// handles are held at exactly the cells a terminal holds them at: the EQ's
/// dots, a synth's corners, the compressor's knee.
#[test]
fn a_window_holds_the_handles_at_the_terminals_cells() {
    let apps: Vec<Box<dyn Fn() -> App>> = vec![
        Box::new(|| eq_app(true, BIG)),
        Box::new(|| eq_app(false, BIG)),
        Box::new(|| synth(InstrumentType::Juno60, true)),
        Box::new(|| synth(InstrumentType::Synth, false)),
        Box::new(|| {
            let mut app = crate::test_mouse_controls::fx_app(&[FxType::Compressor], true);
            frame_at(&mut app, BIG.0, BIG.1);
            app
        }),
    ];
    for make in &apps {
        let mut terminal = make();
        frame_at(&mut terminal, BIG.0, BIG.1);
        let cells = handle_cells(&terminal);
        assert!(!cells.is_empty(), "no handles drawn");
        let _window = crate::pixels::tests::Window::open();
        let mut window = make();
        frame_at(&mut window, BIG.0, BIG.1);
        assert_eq!(handle_cells(&window), cells, "a window holds the handles elsewhere");
    }
}

// ── Synths ──

/// The subtractive synths, whose pictures have a filter corner and
/// envelope corners to hold.
const SUBTRACTIVE: [InstrumentType; 8] = [
    InstrumentType::Synth,
    InstrumentType::Juno60,
    InstrumentType::Juno106,
    InstrumentType::Jupiter8,
    InstrumentType::Odyssey,
    InstrumentType::LittlePhatty,
    InstrumentType::Prophet6,
    InstrumentType::Teo5,
];

fn synth(instrument: InstrumentType, face: bool) -> App {
    let mut app = if face { crate::test_mouse_controls::inst_app(instrument) } else { crate::test_mouse_controls::panel_app(instrument) };
    frame_at(&mut app, BIG.0, BIG.1);
    app
}

fn param(app: &App, index: usize) -> f32 {
    app.nav.current_track().unwrap().synth_params[index]
}

/// The controls behind instrument `app`'s pictures.
fn picture_controls(app: &App) -> phosphor_dsp::synth::PictureControls {
    let track = app.nav.current_track().unwrap();
    let instrument = track.instrument_type.expect("an instrument track");
    let Some(phosphor_app::device::pictures::Pictures::Subtractive(set)) = phosphor_app::device::pictures::pictures(instrument, 0) else {
        panic!("{instrument:?} draws no subtractive pictures");
    };
    (set.controls)(&track.synth_params)
}

/// On every subtractive synth's face and panel, the filter picture's corner
/// drags the cutoff across — following the hand — and the resonance up,
/// one undo step that `u` takes back.
#[test]
fn a_synths_filter_corner_drags_its_cutoff_and_resonance() {
    for instrument in SUBTRACTIVE {
        for face in [true, false] {
            let mut app = synth(instrument, face);
            let controls = picture_controls(&app);
            let (cutoff, res) = (controls.cutoff.unwrap(), controls.resonance.unwrap());
            // Down the travel a way, so the drag right has room.
            app.nav.current_track_mut().unwrap().synth_params[cutoff] = 0.3;
            app.nav.point_at_control(cutoff, false);
            frame_at(&mut app, BIG.0, BIG.1);
            let corner = handle_of(&app, Control::Inst(cutoff));
            let from = cell_of(&app, corner);
            let (c, r, before) = (param(&app, cutoff), param(&app, res), steps(&app));
            let to = (from.0 + 8, from.1.saturating_sub(1));
            drag(&mut app, BIG, from, to);
            let at = format!("{instrument:?} face {face}: from {from:?} to {to:?}, corner at {:?}", cell_of(&app, corner));
            assert!(param(&app, cutoff) > c, "{at}: the cutoff did not rise");
            assert!(param(&app, res) > r, "{at}: the resonance did not rise");
            // A step of the cutoff moves the corner a few cells: it lands
            // as near the pointer as a step allows.
            assert!(cell_of(&app, corner).0.abs_diff(to.0) <= 3, "{at}: the corner did not follow the hand");
            assert_eq!(steps(&app), before + 1, "{at}: one undo step");
            press(&mut app, KeyCode::Char('u'));
            assert_eq!((param(&app, cutoff), param(&app, res)), (c, r), "{at}: u took it back");
        }
    }
}

/// Every cell of a filter corner's handle — its own and the one either
/// side — takes hold of the cutoff, on the face and the panel.
#[test]
fn every_cell_of_a_filter_corner_takes_hold_of_it() {
    for face in [true, false] {
        for offset in [-1i16, 0, 1] {
            let mut app = synth(InstrumentType::Synth, face);
            let cutoff = picture_controls(&app).cutoff.unwrap();
            app.nav.current_track_mut().unwrap().synth_params[cutoff] = 0.3;
            app.nav.point_at_control(cutoff, false);
            frame_at(&mut app, BIG.0, BIG.1);
            let (x, y) = cell_of(&app, handle_of(&app, Control::Inst(cutoff)));
            let cx = x.saturating_add_signed(offset);
            let before = param(&app, cutoff);
            drag(&mut app, BIG, (cx, y), (cx + 4, y));
            assert!(param(&app, cutoff) > before, "face {face}: a drag from {cx},{y} did not hold the corner");
        }
    }
}

/// An envelope's corners drag its stages: the attack's top right is a
/// longer attack, the decay's end up a higher sustain, the release's end
/// right a longer release — a step a cell.
#[test]
fn a_synths_envelope_corners_drag_its_stages() {
    for instrument in SUBTRACTIVE {
        for face in [true, false] {
            let app = synth(instrument, face);
            let controls = picture_controls(&app);
            // The envelope the picture on its own page draws: the filter's
            // where it has four plain controls, else the amplifier's.
            let stages = if controls.filter_env.iter().all(Option::is_some) { controls.filter_env } else { controls.amp_env };
            let [Some(a), d, Some(s), Some(r)] = stages else { continue };
            for (index, across, up) in [(a, 3, 0), (s, 0, 2), (r, 3, 0)] {
                let mut app = synth(instrument, face);
                app.nav.current_track_mut().unwrap().synth_params[index] = 0.3;
                app.nav.point_at_control(index, false);
                frame_at(&mut app, BIG.0, BIG.1);
                // The sustain is held at the decay's end when there is a
                // decay control, else at the sustain's end.
                let first = if index == s { d.unwrap_or(s) } else { index };
                let Some(handle) = app.mouse.hits.spots().find_map(|(_, t)| match t {
                    Target::Handle(h) if h.first() == Some(Control::Inst(first)) => Some(h),
                    _ => None,
                }) else {
                    panic!("{instrument:?} face {face}: no handle for control {first}");
                };
                let from = cell_of(&app, handle);
                let before = param(&app, index);
                drag(&mut app, BIG, from, (from.0 + across, from.1.saturating_sub(up)));
                assert!(param(&app, index) > before, "{instrument:?} face {face}: control {index} did not rise ({before} -> {})", param(&app, index));
            }
        }
    }
}
