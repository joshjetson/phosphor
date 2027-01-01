//! The mouse: every click lands where the frame drew its target, and does
//! exactly what the keys for it do — the state after a click is the state
//! after the keys.

use crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use phosphor_app::state::{ClipTab, ClipViewFocus, FxPanelTab, InstrumentType, Pane, TrackElement, TransportElement};
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_support::{press, press_shift};
use crate::ui::hit::{Target, ViewTab};

pub(crate) const W: u16 = 120;
pub(crate) const H: u16 = 40;
const BAR: i64 = 4 * Transport::PPQ;

/// Two synth tracks, the first with a one-bar clip and an eight-bar one,
/// and the tracks pane focused with nothing selected.
pub(crate) fn app() -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let first = app.nav.track_cursor;
    for (start, bars) in [(0, 1), (BAR, 8)] {
        let number = app.nav.tracks[first].clips.len() + 1;
        app.nav.tracks[first].clips.push(crate::state::Clip {
            number,
            width: (bars * 4) as u16,
            has_content: false,
            start_tick: start,
            length_ticks: bars * BAR,
            notes: Vec::new(),
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        });
    }
    app.create_instrument_track(InstrumentType::Synth);
    app.nav.focused_pane = Pane::Tracks;
    app.nav.track_selected = false;
    app.nav.track_cursor = first;
    app.nav.clip_view_visible = false;
    frame(&mut app);
    app
}

/// Draw a frame the way the main loop does, filling the app's hit map.
pub(crate) fn frame(app: &mut App) {
    frame_at(app, W, H);
}

/// [`frame`] on a screen of `w` × `h`.
pub(crate) fn frame_at(app: &mut App, w: u16, h: u16) {
    app.follow_layout(w, h);
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let snapshot = app.engine.transport.snapshot();
    let status = app.live_status().map(str::to_string);
    let at = app.mouse.at;
    let nav = &app.nav;
    let hits = &mut app.mouse.hits;
    terminal
        .draw(|f| {
            crate::ui::draw(f, &snapshot, nav, status.as_deref(), hits);
            hits.settle(f.buffer_mut(), at);
        })
        .unwrap();
}

pub(crate) fn mouse(app: &mut App, kind: MouseEventKind, (x, y): (u16, u16), modifiers: KeyModifiers) {
    app.handle_event(Event::Mouse(MouseEvent { kind, column: x, row: y, modifiers }));
}

/// Where `target` was drawn: a cell inside it.
pub(crate) fn spot(app: &App, target: Target) -> (u16, u16) {
    let r: Rect = app.mouse.hits.find(target).unwrap_or_else(|| panic!("{target:?} is not on the screen"));
    (r.x + r.width / 2, r.y)
}

/// Click `target` where the last frame drew it, then draw the next frame.
pub(crate) fn click(app: &mut App, target: Target) {
    let at = spot(app, target);
    mouse(app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    frame(app);
}

/// Two clicks, each a press and a release, as a terminal reports them: a
/// value that drags answers its double click when the button comes up.
pub(crate) fn double_click(app: &mut App, target: Target) {
    let at = spot(app, target);
    for _ in 0..2 {
        mouse(app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        mouse(app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
    }
    frame(app);
}

pub(crate) fn space(app: &mut App, ch: char) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char(ch));
}

/// Everything a click could have moved, for comparing a click with keys.
pub(crate) fn state(app: &App) -> String {
    let n = &app.nav;
    let cv = &n.clip_view;
    format!(
        "pane={:?} cursor={} selected={} element={:?} locked={} view={} target={:?} focus={:?} side={:?} tab={:?} \
         transport={:?} editing={} met={} rec={} menu={} muted={:?} solo={:?} armed={:?} playing={}",
        n.focused_pane, n.track_cursor, n.track_selected, n.track_element, n.element_locked,
        n.clip_view_visible, n.clip_view_target, cv.focus, cv.fx_panel_tab, cv.clip_tab,
        n.transport_ui.element, n.transport_ui.editing,
        app.engine.transport.is_metronome_on(), app.engine.transport.is_recording(), n.space_menu.open,
        n.tracks.iter().map(|t| t.muted).collect::<Vec<_>>(),
        n.tracks.iter().map(|t| t.soloed).collect::<Vec<_>>(),
        n.tracks.iter().map(|t| t.armed).collect::<Vec<_>>(),
        app.engine.transport.is_playing(),
    )
}

#[test]
fn clicking_a_track_selects_it_as_enter_does() {
    let mut clicked = app();
    let second = clicked.nav.next_shown(clicked.nav.track_cursor).unwrap();
    click(&mut clicked, Target::Track(second, TrackElement::Label));

    let mut keyed = app();
    press(&mut keyed, KeyCode::Char('j'));
    press(&mut keyed, KeyCode::Enter);
    assert_eq!(state(&clicked), state(&keyed));
    assert!(clicked.nav.track_selected);
}

#[test]
fn clicking_a_clip_selects_it_as_h_and_l_reach_it() {
    let mut clicked = app();
    let track = clicked.nav.track_cursor;
    click(&mut clicked, Target::Track(track, TrackElement::Clip(1)));

    let mut keyed = app();
    press(&mut keyed, KeyCode::Enter);
    while keyed.nav.track_element != TrackElement::Clip(1) {
        press(&mut keyed, KeyCode::Char('l'));
    }
    assert_eq!(state(&clicked), state(&keyed));
    assert!(!clicked.nav.element_locked, "a click selects, it does not grab");
}

#[test]
fn a_double_click_on_a_clip_is_enter_on_it() {
    let mut clicked = app();
    let track = clicked.nav.track_cursor;
    double_click(&mut clicked, Target::Track(track, TrackElement::Clip(0)));

    let mut keyed = app();
    press(&mut keyed, KeyCode::Enter);
    while keyed.nav.track_element != TrackElement::Clip(0) {
        press(&mut keyed, KeyCode::Char('l'));
    }
    press(&mut keyed, KeyCode::Enter);
    assert_eq!(state(&clicked), state(&keyed));
    assert!(clicked.nav.element_locked);
    assert_eq!(clicked.nav.clip_view.clip_tab, ClipTab::PianoRoll);
}

#[test]
fn clicking_m_s_and_the_arm_switches_them_as_the_letters_do_and_undoes() {
    let mut clicked = app();
    let track = clicked.nav.track_cursor;
    for element in [TrackElement::Mute, TrackElement::Solo, TrackElement::RecordArm] {
        click(&mut clicked, Target::Track(track, element));
    }

    let mut keyed = app();
    press(&mut keyed, KeyCode::Enter);
    for (element, letter) in [(TrackElement::Mute, 'm'), (TrackElement::Solo, 's'), (TrackElement::RecordArm, 'r')] {
        keyed.nav.track_element = element;
        press(&mut keyed, KeyCode::Char(letter));
    }
    assert_eq!(state(&clicked), state(&keyed));
    assert!(clicked.nav.tracks[track].muted && clicked.nav.tracks[track].soloed);

    // The mute went through the key's own undoable step.
    press(&mut clicked, KeyCode::Char('u'));
    press(&mut keyed, KeyCode::Char('u'));
    assert_eq!(state(&clicked), state(&keyed));
}

#[test]
fn a_transport_switch_is_enter_on_it() {
    let mut clicked = app();
    click(&mut clicked, Target::Transport(TransportElement::Metronome));

    let mut keyed = app();
    space(&mut keyed, '1');
    while keyed.nav.transport_ui.element != TransportElement::Metronome {
        press(&mut keyed, KeyCode::Char('l'));
    }
    press(&mut keyed, KeyCode::Enter);
    assert_eq!(state(&clicked), state(&keyed));
    assert!(clicked.engine.transport.is_metronome_on());
}

#[test]
fn the_tempo_holds_only_on_a_double_click() {
    let mut app = app();
    click(&mut app, Target::Transport(TransportElement::Bpm));
    assert_eq!(app.nav.focused_pane, Pane::Transport);
    assert!(!app.nav.transport_ui.editing, "a stray click never arms a tempo change");
    double_click(&mut app, Target::Transport(TransportElement::Bpm));
    assert!(app.nav.transport_ui.editing);
    // Another cell lets go of the tempo first, as Esc does.
    click(&mut app, Target::Transport(TransportElement::Metronome));
    assert!(!app.nav.transport_ui.editing);
    assert!(app.engine.transport.is_metronome_on());
}

#[test]
fn a_clip_view_tab_is_reached_as_tab_reaches_it() {
    let mut clicked = app();
    press(&mut clicked, KeyCode::Enter);
    frame(&mut clicked);
    click(&mut clicked, Target::Tab(ViewTab::Main(ClipTab::Settings)));

    let mut keyed = app();
    press(&mut keyed, KeyCode::Enter);
    space(&mut keyed, '3');
    while !(keyed.nav.clip_view.focus == ClipViewFocus::PianoRoll && keyed.nav.clip_view.clip_tab == ClipTab::Settings) {
        press(&mut keyed, KeyCode::Tab);
    }
    assert_eq!(state(&clicked), state(&keyed));

    // And back to the left side's chain.
    click(&mut clicked, Target::Tab(ViewTab::Side(FxPanelTab::TrackFx)));
    assert_eq!(clicked.nav.clip_view.focus, ClipViewFocus::FxPanel);
    assert_eq!(clicked.nav.clip_view.fx_panel_tab, FxPanelTab::TrackFx);
}

#[test]
fn the_transport_bar_off_its_cells_focuses_it_as_space_and_its_number() {
    let mut clicked = app();
    // The branding, at the bar's left: the pane, no cell.
    assert_eq!(clicked.mouse.hits.at(0, 0).map(|h| h.1), Some(Target::Pane(Pane::Transport)));
    mouse(&mut clicked, MouseEventKind::Down(MouseButton::Left), (0, 0), KeyModifiers::NONE);
    let mut keyed = app();
    space(&mut keyed, '1');
    assert_eq!(state(&clicked), state(&keyed));
}

#[test]
fn a_hint_on_the_bottom_bar_presses_its_key() {
    let mut app = app();
    press(&mut app, KeyCode::Enter);
    frame(&mut app);
    assert!(app.nav.track_selected);
    // The tracks pane's hints offer Esc to back out.
    click(&mut app, Target::Key(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.nav.track_selected);
}

#[test]
fn a_space_menu_row_runs_it_and_a_click_outside_closes_the_menu() {
    let mut clicked = app();
    press(&mut clicked, KeyCode::Char(' '));
    frame(&mut clicked);
    let row = phosphor_app::state::SPACE_ACTIONS.iter().position(|(key, ..)| *key == "spc+m").unwrap();
    click(&mut clicked, Target::MenuRow(row));

    let mut keyed = app();
    space(&mut keyed, 'm');
    assert_eq!(state(&clicked), state(&keyed));
    assert!(clicked.engine.transport.is_metronome_on());

    press(&mut clicked, KeyCode::Char(' '));
    frame(&mut clicked);
    click(&mut clicked, Target::Dismiss);
    assert!(!clicked.nav.space_menu.open);
    assert!(clicked.engine.transport.is_metronome_on(), "the click outside did nothing else");
}

#[test]
fn a_help_topic_row_opens_its_card() {
    let mut app = app();
    space(&mut app, 'h');
    frame(&mut app);
    click(&mut app, Target::MenuRow(1));
    assert_eq!(app.nav.space_menu.topic, Some(1));
}

#[test]
fn a_question_covers_the_screen_and_a_stray_click_answers_nothing() {
    let mut app = app();
    let track = app.nav.track_cursor;
    press(&mut app, KeyCode::Enter);
    space(&mut app, 'd');
    frame(&mut app);
    assert!(app.nav.confirm_modal.open);
    let before = state(&app);
    // The mute switch is under the question's cover.
    let at = spot(&app, Target::Track(track, TrackElement::Mute));
    assert_eq!(app.mouse.hits.at(at.0, at.1).map(|h| h.1), Some(Target::Cover));
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    assert!(app.nav.confirm_modal.open);
    assert_eq!(state(&app), before);
}

#[test]
fn a_row_a_modal_registers_lies_above_every_cover() {
    // The undo history is open and the Space menu over it: the menu's rows
    // are what a click finds, not a cover beneath them.
    let mut app = app();
    press(&mut app, KeyCode::Char('m'));
    space(&mut app, 'z');
    press(&mut app, KeyCode::Char(' '));
    frame(&mut app);
    assert!(app.nav.history.open && app.nav.space_menu.open, "{:?}", app.live_status());
    let at = spot(&app, Target::MenuRow(0));
    assert_eq!(app.mouse.hits.at(at.0, at.1).map(|h| h.1), Some(Target::MenuRow(0)));
}

#[test]
fn the_wheel_over_a_search_moves_it_and_never_types() {
    let mut app = app();
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('/'));
    crate::test_support::type_line(&mut app, "lo");
    frame(&mut app);
    let at = spot(&app, Target::MenuRow(0));
    mouse(&mut app, MouseEventKind::ScrollDown, at, KeyModifiers::NONE);
    assert_eq!(app.nav.space_menu.search.as_deref(), Some("lo"));
    assert_eq!(app.nav.space_menu.cursor, 1);
}

#[test]
fn a_click_after_a_turn_of_the_wheel_waits_for_the_frame() {
    let mut app = app();
    let track = app.nav.track_cursor;
    let at = spot(&app, Target::Track(track, TrackElement::Label));
    let scroll = |kind| Event::Mouse(MouseEvent { kind, column: at.0, row: at.1, modifiers: KeyModifiers::NONE });
    let mut queue = vec![
        scroll(MouseEventKind::ScrollDown),
        scroll(MouseEventKind::ScrollDown),
        scroll(MouseEventKind::Down(MouseButton::Left)),
    ]
    .into_iter();
    // Both turns of the wheel together, the click held for the next frame.
    assert_eq!(app.drain_input((W, H), || queue.next()), 3);
    assert!(app.mouse.waiting.is_some());
}

/// Once a mode held the clicks and said "esc first, then click". Now the
/// click leaves it the way Esc does and then does its job, in one go.
#[test]
fn a_click_leaves_the_ruler_as_esc_does_and_then_acts() {
    let mut clicked = app();
    space(&mut clicked, 't');
    frame(&mut clicked);
    assert!(clicked.nav.ruler.open);
    let second = clicked.nav.next_shown(clicked.nav.track_cursor).unwrap();
    click(&mut clicked, Target::Track(second, TrackElement::Label));
    assert!(!clicked.nav.ruler.open);

    let mut keyed = app();
    space(&mut keyed, 't');
    press(&mut keyed, KeyCode::Esc);
    press(&mut keyed, KeyCode::Char('j'));
    press(&mut keyed, KeyCode::Enter);
    assert_eq!(state(&clicked), state(&keyed));
}

#[test]
fn the_wheel_over_the_tracks_moves_as_j_and_k() {
    let mut wheeled = app();
    let track = wheeled.nav.track_cursor;
    let at = spot(&wheeled, Target::Track(track, TrackElement::Label));
    mouse(&mut wheeled, MouseEventKind::ScrollDown, at, KeyModifiers::NONE);
    let mut keyed = app();
    press(&mut keyed, KeyCode::Char('j'));
    assert_eq!(state(&wheeled), state(&keyed));

    // Shift and the wheel go along the song, as ] does.
    let mut keyed = app();
    press(&mut keyed, KeyCode::Char(']'));
    mouse(&mut wheeled, MouseEventKind::ScrollUp, at, KeyModifiers::NONE);
    mouse(&mut wheeled, MouseEventKind::ScrollDown, at, KeyModifiers::SHIFT);
    assert_eq!(wheeled.nav.timeline.first_bar, keyed.nav.timeline.first_bar);
}

#[test]
fn moves_are_only_where_the_pointer_is_and_never_end_a_pass() {
    let mut app = app();
    let moves: Vec<Event> = (0..100)
        .map(|i| Event::Mouse(MouseEvent { kind: MouseEventKind::Moved, column: i % W, row: 3, modifiers: KeyModifiers::NONE }))
        .chain(std::iter::once(Event::Key(crossterm::event::KeyEvent::from(KeyCode::Char('j')))))
        .collect();
    let mut queue = moves.into_iter();
    let before = app.nav.track_cursor;
    // The cap on one pass is the only thing that stops it; the key past
    // the moves waits for the next.
    let handled = app.drain_input((W, H), || queue.next());
    assert_eq!(handled, 64);
    assert_eq!(app.mouse.at, Some((63, 3)));
    assert_eq!(app.nav.track_cursor, before);
    app.drain_input((W, H), || queue.next());
    assert_ne!(app.nav.track_cursor, before, "the key after the flood landed");
    assert_eq!(app.mouse.at, None, "a key puts the hints back");
}

#[test]
fn a_click_after_a_key_waits_for_the_frame_that_shows_it() {
    let mut app = app();
    let second = app.nav.next_shown(app.nav.track_cursor).unwrap();
    let at = spot(&app, Target::Track(second, TrackElement::Label));
    let events = vec![
        Event::Key(crossterm::event::KeyEvent::from(KeyCode::Char('k'))),
        Event::Mouse(MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: at.0, row: at.1, modifiers: KeyModifiers::NONE }),
    ];
    let mut queue = events.into_iter();
    assert_eq!(app.drain_input((W, H), || queue.next()), 2);
    assert!(app.mouse.waiting.is_some());
    assert!(!app.nav.track_selected);
    frame(&mut app);
    app.drain_input((W, H), || queue.next());
    assert!(app.mouse.waiting.is_none());
    assert_eq!((app.nav.track_cursor, app.nav.track_selected), (second, true));
}

#[test]
fn space_capital_m_turns_the_mouse_off_and_on() {
    let mut app = app();
    app.mouse.on = true;
    press(&mut app, KeyCode::Char(' '));
    press_shift(&mut app, 'M');
    assert!(!app.mouse.on);
    assert!(app.live_status().is_some_and(|s| s.starts_with("mouse off")));
    press(&mut app, KeyCode::Char(' '));
    press_shift(&mut app, 'M');
    assert!(app.mouse.on);
    assert!(app.live_status().is_some_and(|s| s.starts_with("mouse on")));
}

#[test]
fn hovering_rings_a_cell_and_says_what_a_click_does() {
    let mut app = app();
    let track = app.nav.track_cursor;
    let at = spot(&app, Target::Track(track, TrackElement::Mute));
    mouse(&mut app, MouseEventKind::Moved, at, KeyModifiers::NONE);
    // Two frames: the first finds what the pointer rests on, the second
    // says it on the bar.
    frame(&mut app);
    let backend = ratatui::backend::TestBackend::new(W, H);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let snapshot = app.engine.transport.snapshot();
    let mouse_at = app.mouse.at;
    let nav = &app.nav;
    let hits = &mut app.mouse.hits;
    terminal
        .draw(|f| {
            crate::ui::draw(f, &snapshot, nav, None, hits);
            hits.settle(f.buffer_mut(), mouse_at);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let bar: String = (0..W).map(|x| buffer[(x, H - 1)].symbol()).collect();
    assert!(bar.contains("mute \u{00b7} click toggles \u{00b7} key m"), "{bar}");
    assert!(buffer[at].modifier.contains(ratatui::style::Modifier::UNDERLINED));
}

#[test]
fn every_screen_size_draws_its_map_without_a_hole() {
    // From the smallest supported terminal up, the frame registers and
    // a click anywhere finds something or nothing — never a panic.
    for (w, h) in [(60, 16), (80, 24), (160, 45)] {
        let mut app = app();
        press(&mut app, KeyCode::Enter);
        let backend = ratatui::backend::TestBackend::new(w, h);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        let nav = &app.nav;
        let hits = &mut app.mouse.hits;
        terminal.draw(|f| crate::ui::draw(f, &snapshot, nav, None, hits)).unwrap();
        for y in 0..h {
            for x in 0..w {
                if let Some((r, _)) = app.mouse.hits.at(x, y) {
                    assert!(r.right() <= w && r.bottom() <= h, "{r:?} past {w}x{h}");
                }
            }
        }
        assert!(app.mouse.hits.find(Target::Transport(TransportElement::Bpm)).is_some(), "{w}x{h}");
    }
}

/// The bytes iTerm2 sends for a left click at a cell, `ESC [ < 0 ; x ; y M`
/// and its `m`, as crossterm reads them: 1-based on the wire, 0-based here.
fn sgr_click((x, y): (u16, u16)) -> [Event; 2] {
    let at = |kind| Event::Mouse(MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE });
    [at(MouseEventKind::Down(MouseButton::Left)), at(MouseEventKind::Up(MouseButton::Left))]
}

/// A click on a sampler track's name selects it in the tracks pane and the
/// keys stay there — its pads open below, and the next `l` walks the row
/// rather than the pad map.
#[test]
fn a_click_on_a_sampler_tracks_name_keeps_the_keys_in_the_tracks_pane() {
    let mut app = app();
    app.create_instrument_track(InstrumentType::Sampler);
    let sampler = app.nav.track_cursor;
    app.nav.focus_pane(Pane::Tracks);
    app.nav.track_selected = false;
    app.nav.track_cursor = 0;
    frame(&mut app);
    for event in sgr_click(spot(&app, Target::Track(sampler, TrackElement::Label))) {
        let mut one = Some(event);
        app.drain_input((W, H), || one.take());
        frame(&mut app);
    }
    assert_eq!(app.nav.track_cursor, sampler);
    assert_eq!(app.nav.focused_pane, Pane::Tracks, "the click sent the keys to the pad map");
    assert!(app.nav.track_selected);
    assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Pads, "the pads did not open below");
    press(&mut app, KeyCode::Char('l'));
    assert_ne!(app.nav.track_element, TrackElement::Label, "l did not walk the row");
    assert_eq!(app.nav.focused_pane, Pane::Tracks);
}
