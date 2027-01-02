//! The mouse on controls and lists: a click lands where the cursor keys
//! would put it, a drag turns as h and l turn, a double click types or
//! chooses as Enter does — the same state, the same undo steps.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::{ClipTab, ClipViewFocus, FxPanelTab, FxType, InputModalKind, InstrumentType, Pane, TrackElement, TransportElement};

use crate::app::App;
use crate::test_mouse::{app, click, double_click, frame, mouse, spot};
use crate::test_support::{press, press_shift};
use crate::ui::hit::{Control, List, Target};

/// A track playing `instrument`, its `[inst]` tab in front with the keys.
pub(crate) fn inst_app(instrument: InstrumentType) -> App {
    let mut app = app();
    app.create_instrument_track(instrument);
    app.nav.clip_view_visible = true;
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::InstConfig;
    app.nav.clip_view.synth_param_cursor = 0;
    frame(&mut app);
    app
}

/// The same, with the full panel in place of the face.
pub(crate) fn panel_app(instrument: InstrumentType) -> App {
    let mut app = inst_app(instrument);
    if app.nav.face_here().is_some() {
        press(&mut app, KeyCode::Char('v'));
    }
    frame(&mut app);
    app
}

/// A synth track with `effects` in its chain, the first one's panel open.
pub(crate) fn fx_app(effects: &[FxType], face: bool) -> App {
    let mut app = inst_app(InstrumentType::Synth);
    for &fx in effects {
        let outcome = app.nav.add_fx(fx);
        app.apply_fx_add(outcome);
    }
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
    app.nav.clip_view.fx_cursor = 0;
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
    if app.nav.face_here().is_some() != face {
        press(&mut app, KeyCode::Char('v'));
    }
    frame(&mut app);
    app
}

fn keys(app: &mut App, keys: &str) {
    for ch in keys.chars() {
        if ch.is_ascii_uppercase() {
            press_shift(app, ch);
        } else {
            press(app, KeyCode::Char(ch));
        }
    }
    frame(app);
}

/// Press `target`, move the pointer `across` cells and `up` rows a cell at
/// a time, and let go.
fn drag(app: &mut App, target: Target, across: i32, up: i32) {
    let (x, y) = spot(app, target);
    mouse(app, MouseEventKind::Down(MouseButton::Left), (x, y), KeyModifiers::NONE);
    let (mut cx, mut cy) = (i32::from(x), i32::from(y));
    for _ in 0..across.abs() {
        cx += across.signum();
        mouse(app, MouseEventKind::Drag(MouseButton::Left), (cx as u16, cy as u16), KeyModifiers::NONE);
    }
    for _ in 0..up.abs() {
        cy -= up.signum();
        mouse(app, MouseEventKind::Drag(MouseButton::Left), (cx as u16, cy as u16), KeyModifiers::NONE);
    }
    mouse(app, MouseEventKind::Up(MouseButton::Left), (cx as u16, cy as u16), KeyModifiers::NONE);
    frame(app);
}

fn wheel(app: &mut App, target: Target, up: bool) {
    let at = spot(app, target);
    mouse(app, if up { MouseEventKind::ScrollUp } else { MouseEventKind::ScrollDown }, at, KeyModifiers::NONE);
    frame(app);
}

fn params(app: &App) -> Vec<f32> {
    app.nav.current_track().unwrap().synth_params.clone()
}

fn fx_params(app: &App, slot: usize) -> Vec<f32> {
    app.nav.current_track().unwrap().fx_chain[slot].params.clone()
}

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

// ── Controls ──

#[test]
fn an_instrument_control_is_picked_as_j_and_turned_as_l() {
    let mut clicked = panel_app(InstrumentType::Synth);
    let mut keyed = panel_app(InstrumentType::Synth);
    let before = steps(&clicked);
    click(&mut clicked, Target::Control(Control::Inst(2)));
    keys(&mut keyed, "jj");
    assert_eq!(clicked.nav.clip_view.synth_param_cursor, keyed.nav.clip_view.synth_param_cursor);

    drag(&mut clicked, Target::Control(Control::Inst(2)), 0, 3);
    keys(&mut keyed, "lll");
    assert_eq!(params(&clicked), params(&keyed));
    assert_ne!(params(&clicked), params(&panel_app(InstrumentType::Synth)), "the drag turned nothing");
    assert!(!clicked.nav.input_modal.open, "a click then a quick drag was taken for a double click");
    assert_eq!(steps(&clicked), before + 1, "a drag is one undo step");
    assert_eq!(steps(&clicked), steps(&keyed));

    // Down again, past where it started: the drag counts from the press.
    drag(&mut clicked, Target::Control(Control::Inst(2)), 0, -5);
    keys(&mut keyed, "hhhhh");
    assert_eq!(params(&clicked), params(&keyed));
}

#[test]
fn a_drag_that_rests_on_the_way_is_still_one_undo_step() {
    let mut app = panel_app(InstrumentType::Synth);
    let before = steps(&app);
    let target = Target::Control(Control::Inst(1));
    let (x, y) = spot(&app, target);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (x, y), KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (x, y - 1), KeyModifiers::NONE);
    std::thread::sleep(std::time::Duration::from_millis(700));
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (x, y - 2), KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (x, y - 2), KeyModifiers::NONE);
    assert_eq!(steps(&app), before + 1);
    // A second drag is a second step, however soon it comes.
    drag(&mut app, target, 0, 1);
    assert_eq!(steps(&app), before + 2);
}

#[test]
fn a_double_click_on_a_control_types_a_value_as_enter_does() {
    let mut app = panel_app(InstrumentType::Synth);
    double_click(&mut app, Target::Control(Control::Inst(3)));
    assert!(app.nav.input_modal.open && app.nav.input_modal.kind == InputModalKind::ControlValue);
    assert_eq!(app.nav.clip_view.synth_param_cursor, 3);
}

#[test]
fn a_face_knob_and_its_pages_are_the_keys_on_the_face() {
    let mut clicked = inst_app(InstrumentType::Juno60);
    let mut keyed = inst_app(InstrumentType::Juno60);
    assert!(clicked.nav.face_here().is_some());
    click(&mut clicked, Target::Page(2));
    keys(&mut keyed, "]]");
    assert_eq!(clicked.nav.clip_view.synth_param_cursor, keyed.nav.clip_view.synth_param_cursor);
    let first = clicked.nav.clip_view.synth_param_cursor;
    drag(&mut clicked, Target::Control(Control::Inst(first + 1)), 0, 2);
    keys(&mut keyed, "jll");
    assert_eq!(clicked.nav.clip_view.synth_param_cursor, keyed.nav.clip_view.synth_param_cursor);
    assert_eq!(params(&clicked), params(&keyed));
}

#[test]
fn the_wheel_turns_only_the_control_the_keys_are_on() {
    let setup = || {
        let mut app = inst_app(InstrumentType::Synth);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        frame(&mut app);
        app
    };
    let mut app = setup();
    let untouched = params(&app);
    // Not picked: the wheel turns nothing.
    wheel(&mut app, Target::Control(Control::Strip(3)), true);
    assert_eq!(params(&app), untouched);
    // Picked by a click, after the scroll has rested: a notch is `l`.
    std::thread::sleep(std::time::Duration::from_millis(300));
    click(&mut app, Target::Control(Control::Strip(3)));
    wheel(&mut app, Target::Control(Control::Strip(3)), true);
    let mut keyed = setup();
    keys(&mut keyed, "jjjl");
    assert_eq!(params(&app), params(&keyed));
}

#[test]
fn a_list_effect_knob_is_picked_and_turned_as_its_keys_do() {
    let mut clicked = fx_app(&[FxType::Reverb], false);
    let mut keyed = fx_app(&[FxType::Reverb], false);
    drag(&mut clicked, Target::Control(Control::Fx(3)), 0, 2);
    keys(&mut keyed, "jjjll");
    assert_eq!(clicked.nav.clip_view.fx.band, 3);
    assert_eq!(fx_params(&clicked, 0), fx_params(&keyed, 0));
    assert_eq!(steps(&clicked), steps(&keyed));
}

#[test]
fn an_eq_band_drags_its_frequency_across_and_its_gain_up() {
    let mut clicked = fx_app(&[FxType::Eq], false);
    let mut keyed = fx_app(&[FxType::Eq], false);
    click(&mut clicked, Target::Control(Control::EqBand(2)));
    keys(&mut keyed, "3");
    assert_eq!(clicked.nav.clip_view.fx.band, keyed.nav.clip_view.fx.band);

    drag(&mut clicked, Target::Control(Control::EqBand(2)), 2, 0);
    keys(&mut keyed, "ll");
    assert_eq!(fx_params(&clicked, 0), fx_params(&keyed, 0));

    drag(&mut clicked, Target::Control(Control::EqBand(2)), 0, 1);
    press(&mut keyed, KeyCode::Enter);
    keys(&mut keyed, "jL");
    press(&mut keyed, KeyCode::Esc);
    assert_eq!(fx_params(&clicked, 0), fx_params(&keyed, 0));
    assert!(!clicked.nav.clip_view.fx.locked, "the drag left the band held");

    std::thread::sleep(std::time::Duration::from_millis(300));
    wheel(&mut clicked, Target::Control(Control::EqBand(2)), true);
    press(&mut keyed, KeyCode::Enter);
    keys(&mut keyed, "jjl");
    press(&mut keyed, KeyCode::Esc);
    assert_eq!(fx_params(&clicked, 0), fx_params(&keyed, 0), "the wheel is the band's Q");
}

#[test]
fn a_track_fader_drags_along_the_row_held_and_let_go_as_enter_and_esc() {
    let mut clicked = app();
    let track = clicked.nav.track_cursor;
    let before = steps(&clicked);
    drag(&mut clicked, Target::Track(track, TrackElement::Volume), 3, 0);

    let mut keyed = app();
    press(&mut keyed, KeyCode::Enter);
    while keyed.nav.track_element != TrackElement::Volume {
        press(&mut keyed, KeyCode::Char('l'));
    }
    press(&mut keyed, KeyCode::Enter);
    keys(&mut keyed, "lll");
    press(&mut keyed, KeyCode::Esc);
    assert_eq!(clicked.nav.tracks[track].volume, keyed.nav.tracks[track].volume);
    assert_ne!(clicked.nav.tracks[track].volume, app().nav.tracks[track].volume);
    assert!(!clicked.nav.element_locked);
    assert_eq!(steps(&clicked), before + 1);
}

#[test]
fn the_tempo_drags_down_as_enter_h_and_esc() {
    // The tempo is on the top row: down is the way a drag can go there.
    let mut clicked = app();
    let bpm = clicked.nav.tempo_bpm;
    drag(&mut clicked, Target::Transport(TransportElement::Bpm), 0, -2);
    assert!((clicked.nav.tempo_bpm - (bpm - 2.0)).abs() < 0.01, "{bpm} became {}", clicked.nav.tempo_bpm);
    assert!(!clicked.nav.transport_ui.editing);
}

// ── Lists ──

#[test]
fn the_rack_picks_switches_reorders_and_opens_as_its_keys_do() {
    let mut clicked = fx_app(&[FxType::Eq, FxType::Reverb], true);
    let mut keyed = fx_app(&[FxType::Eq, FxType::Reverb], true);
    // Back to the chain for the keys, as Esc goes back.
    press(&mut keyed, KeyCode::Esc);

    click(&mut clicked, Target::RowKey(List::Rack, 1, 'b'));
    keys(&mut keyed, "jb");
    let bypass = |app: &App| app.nav.current_track().unwrap().fx_chain.iter().map(|f| f.bypass).collect::<Vec<_>>();
    assert_eq!(bypass(&clicked), bypass(&keyed));
    assert_eq!(bypass(&clicked), vec![false, true]);

    drag(&mut clicked, Target::Row(List::Rack, 0), 0, -1);
    keys(&mut keyed, "k]");
    let order = |app: &App| app.nav.current_track().unwrap().fx_chain.iter().map(|f| f.fx_type).collect::<Vec<_>>();
    assert_eq!(order(&clicked), order(&keyed));
    assert_eq!(order(&clicked)[0], FxType::Reverb);

    std::thread::sleep(std::time::Duration::from_millis(450));
    double_click(&mut clicked, Target::Row(List::Rack, 0));
    press(&mut keyed, KeyCode::Char('k'));
    press(&mut keyed, KeyCode::Enter);
    assert_eq!(clicked.nav.clip_view.fx.slot, keyed.nav.clip_view.fx.slot);
    assert_eq!(clicked.nav.clip_view.clip_tab, ClipTab::Fx);
}

/// Once a click past a held knob was refused, as Tab is. Now it lets go
/// of the knob as Esc does — its value kept — and then does its job: the
/// drag moves the slot along the chain, and never turns the knob.
#[test]
fn a_click_past_a_held_knob_lets_go_of_it_and_acts() {
    let mut app = fx_app(&[FxType::Reverb, FxType::Eq], false);
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.clip_view.fx.locked);
    frame(&mut app);
    let order = |app: &App| app.nav.current_track().unwrap().fx_chain.iter().map(|f| f.fx_type).collect::<Vec<_>>();
    let (before, params) = (order(&app), fx_params(&app, 0));
    drag(&mut app, Target::Row(List::Rack, 0), 0, -1);
    assert!(!app.nav.clip_view.fx.locked, "the knob is still held");
    assert_eq!(order(&app), before.into_iter().rev().collect::<Vec<_>>(), "the slot did not move as ] moves it");
    assert_eq!(fx_params(&app, 1), params, "the held knob turned");
}

/// A clip-view tab clicked with an instrument's knob held: let go, then
/// the tab, where Tab is refused while the knob is held.
#[test]
fn a_tab_clicked_past_a_held_knob_is_reached() {
    let mut app = panel_app(InstrumentType::Synth);
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.clip_view.synth_locked);
    let before = params(&app);
    frame(&mut app);
    click(&mut app, Target::Tab(crate::ui::hit::ViewTab::Main(ClipTab::PianoRoll)));
    assert!(!app.nav.clip_view.synth_locked);
    assert_eq!(app.nav.clip_view.clip_tab, ClipTab::PianoRoll);
    assert_eq!(params(&app), before, "letting go changed the sound");
}

#[test]
fn no_hint_bar_click_answers_a_question_yes() {
    let ask = || {
        let mut app = app();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('d'));
        frame(&mut app);
        assert!(app.nav.confirm_modal.open);
        app
    };
    let tracks = ask().nav.tracks.len();
    let bar = crate::test_mouse::H - 1;
    for x in 0..crate::test_mouse::W {
        let mut app = ask();
        // Let the click that asked go stale: only the bar is under test.
        std::thread::sleep(std::time::Duration::from_millis(1));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (x, bar), KeyModifiers::NONE);
        if let Some((_, Target::Key(KeyCode::Char(c), _))) = app.mouse.hits.at(x, bar) {
            assert!(matches!(c, 'y' | 'n'), "the bar offered {c:?} over a question");
        }
        // A press with no click before it is not hasty: `y` on the bar
        // answers yes as the key does — the only cell that may.
        let answered_yes = app.nav.tracks.len() < tracks;
        let on_y = app.mouse.hits.at(x, bar).is_some_and(|h| h.1 == Target::Key(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(!answered_yes || on_y, "column {x} of the bar answered yes");
    }
    // And `y` on the bar straight after another click waits its moment.
    let mut app = ask();
    let y = (0..crate::test_mouse::W)
        .find(|&x| app.mouse.hits.at(x, bar).is_some_and(|h| h.1 == Target::Key(KeyCode::Char('y'), KeyModifiers::NONE)))
        .expect("the bar says y");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (0, 0), KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (y, bar), KeyModifiers::NONE);
    assert!(app.nav.confirm_modal.open, "a hasty click on the bar's y answered");
    assert_eq!(app.nav.tracks.len(), tracks);
}

#[test]
fn a_face_page_turns_from_the_rack_and_never_reorders_it() {
    // Two effects of two pages each, the first one's face showing.
    let mut app = fx_app(&[FxType::Reverb, FxType::Delay], true);
    let order = |app: &App| app.nav.current_track().unwrap().fx_chain.iter().map(|f| f.fx_type).collect::<Vec<_>>();
    let before = order(&app);
    // The keys over on the rack, the face still showing beside it.
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
    frame(&mut app);
    click(&mut app, Target::Page(1));
    assert_eq!(order(&app), before, "the page click reordered the chain");
    assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
    assert_eq!(app.nav.clip_view.fx.band / phosphor_app::device::sections::PAGE, 1);
}

#[test]
fn the_wheel_turns_a_held_bands_q_and_leaves_it_held_where_it_was() {
    let mut app = fx_app(&[FxType::Eq], false);
    click(&mut app, Target::Control(Control::EqBand(2)));
    // Held, and walked on to the slope, past the Q.
    press(&mut app, KeyCode::Enter);
    keys(&mut app, "jjj");
    let held_on = app.nav.clip_view.fx.control;
    let q = |app: &App| fx_params(app, 0)[2 * phosphor_app::state::FxView::CONTROLS + 3];
    let before = q(&app);
    std::thread::sleep(std::time::Duration::from_millis(300));
    wheel(&mut app, Target::Control(Control::EqBand(2)), true);
    assert!(q(&app) > before, "the wheel did not turn the held band's Q");
    assert!(app.nav.clip_view.fx.locked);
    assert_eq!(app.nav.clip_view.fx.control, held_on);
}

#[test]
fn a_device_on_the_chain_opens_as_the_braces_walk_to_it() {
    let mut clicked = fx_app(&[FxType::Eq], true);
    click(&mut clicked, Target::Row(List::Devices, 0));
    assert_eq!(clicked.nav.clip_view.clip_tab, ClipTab::InstConfig);
}

#[test]
fn the_section_index_jumps_as_its_keys_jump() {
    let mut app = inst_app(InstrumentType::Juno60);
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    frame(&mut app);
    assert!(app.nav.synth_column_is_index());
    click(&mut app, Target::Row(List::Sections, 3));
    let sections = app.nav.panel_sections();
    assert_eq!(app.nav.clip_view.synth_param_cursor, sections[3].start);
    assert_eq!(app.nav.clip_view.focus, ClipViewFocus::FxPanel);
}

#[test]
fn the_undo_history_moves_on_a_click_and_jumps_on_a_double() {
    let setup = || {
        let mut app = app();
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('m'));
        }
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('z'));
        frame(&mut app);
        assert!(app.nav.history.open);
        app
    };
    let mut clicked = setup();
    let mut keyed = setup();
    // A row a modal registers is what a click finds, above its cover.
    let at = spot(&clicked, Target::Row(List::History, 2));
    assert_eq!(clicked.mouse.hits.at(at.0, at.1).map(|h| h.1), Some(Target::Row(List::History, 2)));
    click(&mut clicked, Target::Row(List::History, 2));
    let cursor = |app: &App| app.nav.history.cursor(&app.nav.undo_stack);
    assert_eq!(cursor(&clicked), 2);
    assert_eq!(steps(&clicked), steps(&keyed), "a single click jumped");
    double_click(&mut clicked, Target::Row(List::History, 2));
    while cursor(&keyed) != 2 {
        press(&mut keyed, KeyCode::Down);
    }
    press(&mut keyed, KeyCode::Enter);
    assert_eq!(steps(&clicked), steps(&keyed));
    assert_eq!(clicked.nav.undo_stack.undone().len(), keyed.nav.undo_stack.undone().len());
}

#[test]
fn the_add_fx_menu_picks_and_adds_as_enter_does() {
    let setup = || {
        let mut app = inst_app(InstrumentType::Synth);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        press(&mut app, KeyCode::Char('a'));
        frame(&mut app);
        assert!(app.nav.fx_menu.open);
        app
    };
    let mut clicked = setup();
    let mut keyed = setup();
    // The browser opens on its EQ & filter section: the second row.
    double_click(&mut clicked, Target::Row(List::FxMenu, 1));
    keys(&mut keyed, "j");
    press(&mut keyed, KeyCode::Enter);
    let order = |app: &App| app.nav.current_track().unwrap().fx_chain.iter().map(|f| f.fx_type).collect::<Vec<_>>();
    assert_eq!(order(&clicked), order(&keyed));
    assert_eq!(order(&clicked).len(), 1);
}

#[test]
fn a_question_answers_on_its_buttons_but_never_to_a_hasty_click() {
    let ask = || {
        let mut app = app();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('d'));
        frame(&mut app);
        assert!(app.nav.confirm_modal.open);
        app
    };
    let mut app = ask();
    let tracks = app.nav.tracks.len();
    // The second half of a double click that landed on the button.
    let cover = (0, 0);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), cover, KeyModifiers::NONE);
    click(&mut app, Target::Answer('y'));
    assert!(app.nav.confirm_modal.open, "a hasty click answered the question");
    std::thread::sleep(std::time::Duration::from_millis(450));
    click(&mut app, Target::Answer('y'));
    let mut keyed = ask();
    press(&mut keyed, KeyCode::Char('y'));
    assert_eq!(app.nav.tracks.len(), keyed.nav.tracks.len());
    assert_eq!(app.nav.tracks.len(), tracks - 1);

    let mut app = ask();
    click(&mut app, Target::Answer('n'));
    assert!(!app.nav.confirm_modal.open);
    assert_eq!(app.nav.tracks.len(), tracks);
}

#[test]
fn the_add_browser_rows_and_stars_are_its_keys() {
    let setup = || {
        let mut app = app();
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('a'));
        frame(&mut app);
        assert!(app.nav.instrument_modal.open);
        app
    };
    let mut clicked = setup();
    let mut keyed = setup();
    click(&mut clicked, Target::Row(List::Items, 2));
    keys(&mut keyed, "jj");
    assert_eq!(clicked.nav.instrument_modal.cursor, keyed.nav.instrument_modal.cursor);
    assert_eq!(clicked.nav.instrument_modal.cursor, 2);

    let favourite = |app: &App| app.nav.add_choice().is_some_and(|p| app.nav.instrument_modal.prefs.is_favourite(p));
    let was = favourite(&clicked);
    click(&mut clicked, Target::RowKey(List::Items, 2, '*'));
    assert_ne!(favourite(&clicked), was, "the star did not star");
    // And back, so the player's own favourites are left as they were.
    std::thread::sleep(std::time::Duration::from_millis(450));
    click(&mut clicked, Target::RowKey(List::Items, 2, '*'));
    assert_eq!(favourite(&clicked), was);

    click(&mut clicked, Target::Row(List::Families, 0));
    press(&mut keyed, KeyCode::Char('h'));
    while keyed.nav.instrument_modal.family != clicked.nav.instrument_modal.family {
        press(&mut keyed, KeyCode::Char('k'));
    }
    assert_eq!(clicked.nav.instrument_modal.column, keyed.nav.instrument_modal.column);
}

#[test]
fn an_lfo_row_is_picked_and_turned_as_its_keys_do() {
    let mut app = panel_app(InstrumentType::Synth);
    // A knob, not a switch: switches take no LFO.
    app.nav.clip_view.synth_param_cursor = 2;
    press(&mut app, KeyCode::Char('~'));
    if app.nav.lfo.open.is_none() {
        press(&mut app, KeyCode::Char('~'));
    }
    frame(&mut app);
    assert!(app.nav.lfo.open.is_some(), "{:?}", app.live_status());
    let lfos = |app: &App| app.nav.current_track().unwrap().lfos;
    let before = lfos(&app);
    click(&mut app, Target::Control(Control::Lfo(2)));
    assert_eq!(app.nav.lfo.open.map(|o| o.row), Some(phosphor_app::lfo::panel::Row::ALL[2]));
    drag(&mut app, Target::Control(Control::Lfo(2)), 0, 2);
    let dragged = lfos(&app);
    assert_ne!(dragged, before);
    // Undone, then the same by the keys.
    app.perform_undo();
    assert_eq!(lfos(&app), before, "the drag was more than one undo step");
    keys(&mut app, "ll");
    assert_eq!(lfos(&app), dragged);
}

#[test]
fn the_overlay_lists_walk_as_their_arrows_walk() {
    // Presets.
    let mut app = inst_app(InstrumentType::Synth);
    let track = app.nav.track_cursor;
    app.nav.preset_modal.show(InstrumentType::Synth, track, vec!["warm".into(), "bright".into(), "dark".into()]);
    frame(&mut app);
    click(&mut app, Target::Row(List::Presets, 2));
    assert_eq!(app.nav.preset_modal.cursor, 2);
    assert!(app.nav.preset_modal.open, "a single click loaded or closed");

    // Files.
    let dir = std::env::temp_dir().join(format!("phosphor-mouse-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a.phos", "b.phos", "c.phos"] {
        std::fs::write(dir.join(name), "").unwrap();
    }
    let mut app = crate::test_mouse::app();
    app.nav.file_picker.show(phosphor_app::state::PickerPurpose::OpenSession, dir.clone(), None);
    frame(&mut app);
    let mut keyed = crate::test_mouse::app();
    keyed.nav.file_picker.show(phosphor_app::state::PickerPurpose::OpenSession, dir.clone(), None);
    click(&mut app, Target::Row(List::Files, 2));
    press(&mut keyed, KeyCode::Down);
    press(&mut keyed, KeyCode::Down);
    assert_eq!(app.nav.file_picker.cursor, keyed.nav.file_picker.cursor);
    assert_eq!(app.nav.file_picker.cursor, 2);
    let _ = std::fs::remove_dir_all(&dir);

    // The practice room's drills.
    let mut app = inst_app(InstrumentType::Synth);
    app.open_practice();
    frame(&mut app);
    assert!(app.nav.practice.open);
    click(&mut app, Target::Row(List::Drills, 3));
    assert_eq!(app.nav.practice.cursor, 3);
}

#[test]
fn the_tooltips_of_controls_and_lists_fit_the_smallest_screen() {
    let mut apps = vec![panel_app(InstrumentType::Synth), inst_app(InstrumentType::Juno60), fx_app(&[FxType::Eq], false), fx_app(&[FxType::Reverb], true)];
    for app in &mut apps {
        frame(app);
        let targets: Vec<Target> = (0..crate::test_mouse::W)
            .flat_map(|x| (0..crate::test_mouse::H).map(move |y| (x, y)))
            .filter_map(|(x, y)| app.mouse.hits.at(x, y).map(|h| h.1))
            .collect();
        for target in targets {
            if let Some(tip) = crate::ui::hit::tip(target, &app.nav) {
                assert!(tip.chars().count() <= 60, "{target:?}: {tip}");
            }
        }
    }
}

#[test]
fn every_control_screen_draws_its_map_at_the_smallest_size() {
    for mut app in [panel_app(InstrumentType::Teo5), inst_app(InstrumentType::DX7), fx_app(&[FxType::Eq], false), fx_app(&[FxType::Compressor], true)] {
        for (w, h) in [(60, 16), (61, 17), (200, 60)] {
            app.follow_layout(w, h);
            let backend = ratatui::backend::TestBackend::new(w, h);
            let mut terminal = ratatui::Terminal::new(backend).unwrap();
            let snapshot = app.engine.transport.snapshot();
            let hits = &mut app.mouse.hits;
            terminal.draw(|f| crate::ui::draw(f, &snapshot, &app.nav, None, hits)).unwrap();
            for y in 0..h {
                for x in 0..w {
                    if let Some((r, _)) = app.mouse.hits.at(x, y) {
                        assert!(r.right() <= w && r.bottom() <= h, "{r:?} past {w}x{h}");
                    }
                }
            }
        }
    }
}
