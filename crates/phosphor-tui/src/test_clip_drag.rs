//! A clip pressed and dragged moves, from wherever on it the press lands
//! and whatever the screen was doing before: every drawn cell of a clip
//! takes hold of it, a click straight before the press does not swallow
//! the drag, and the events arrive as a terminal sends them.

use crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use phosphor_app::state::{InstrumentType, Pane, TrackElement};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_mouse::frame_at;
use crate::test_support::press;
use crate::ui::hit::Target;

const PPQ: i64 = Transport::PPQ;
const BIG: (u16, u16) = (120, 40);
const SMALL: (u16, u16) = (60, 16);
/// The column the test clips start in, along the lanes.
const FROM_COLUMN: usize = 10;

/// A synth track holding one clip `cells` columns wide on a screen of
/// `size`, the tracks pane focused and nothing selected — a song just
/// opened.
pub(crate) fn clip_app(cells: usize, size: (u16, u16)) -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Synth);
    let track = app.nav.track_cursor;
    app.nav.focused_pane = Pane::Tracks;
    app.nav.track_selected = false;
    frame_at(&mut app, size.0, size.1);
    let width = usize::from(app.mouse.hits.find(Target::Ruler).expect("no lanes on the screen").width);
    let view = app.nav.timeline.window(&app.nav.tempo);
    // On a line of the grid a drag lands clips on, so a drag of whole
    // steps moves it whole steps.
    let at = view.tick_at(FROM_COLUMN, width);
    let start = phosphor_app::state::razor::snap(app.clip_grid(), &app.nav.tempo, at);
    let length = view.tick_at(FROM_COLUMN + cells, width) - at;
    let notes = vec![NoteSnapshot::new(60, 100, 0, length.min(PPQ))];
    app.place_clip(track, crate::state::Clip::of_notes(start, length, notes));
    app.nav.track_selected = false;
    app.nav.track_element = TrackElement::Label;
    frame_at(&mut app, size.0, size.1);
    app
}

/// Where the clip is drawn: every cell a press can land on.
fn drawn(app: &App) -> Rect {
    app.mouse.hits.find(Target::Track(app.nav.track_cursor, TrackElement::Clip(0))).expect("the clip is not on the screen")
}

/// The clip's start and length.
pub(crate) fn span(app: &App) -> (i64, i64) {
    let c = &app.nav.tracks[app.nav.track_cursor].clips[0];
    (c.start_tick, c.length_ticks)
}

/// `x` moved along the lanes by `beats` beats' worth of columns.
pub(crate) fn along(app: &App, x: u16, beats: i64) -> u16 {
    let ruler = app.mouse.hits.find(Target::Ruler).unwrap();
    let view = app.nav.timeline.window(&app.nav.tempo);
    let at = view.tick_at(usize::from(x - ruler.x), usize::from(ruler.width));
    ruler.x + view.column(at + beats * PPQ, usize::from(ruler.width)) as u16
}

/// The ticks a drag from column `a` to column `b` takes a clip that
/// starts on the grid: whole steps of the grid the lanes are drawn at —
/// a beat, or on a narrow screen, where a column is more than a beat, a
/// bar — the nearest to what lies between the two columns.
pub(crate) fn moved(app: &App, a: u16, b: u16) -> i64 {
    let ruler = app.mouse.hits.find(Target::Ruler).unwrap();
    let view = app.nav.timeline.window(&app.nav.tempo);
    let tick = |x: u16| view.tick_at(usize::from(x - ruler.x), usize::from(ruler.width));
    let step = app.clip_grid().step_at(&app.nav.tempo, 0).unwrap_or(4 * PPQ);
    ((tick(b) - tick(a)) as f64 / step as f64).round() as i64 * step
}

pub(crate) fn event(app: &mut App, kind: MouseEventKind, (column, row): (u16, u16), modifiers: KeyModifiers) {
    app.handle_event(Event::Mouse(MouseEvent { kind, column, row, modifiers }));
}

/// Press at `from`, drag cell by cell to `to`, let go there, and draw the
/// next frame on a screen of `size`.
pub(crate) fn drag_on(app: &mut App, size: (u16, u16), from: (u16, u16), to: (u16, u16), modifiers: KeyModifiers) {
    event(app, MouseEventKind::Down(MouseButton::Left), from, modifiers);
    for at in path(from, to) {
        event(app, MouseEventKind::Drag(MouseButton::Left), at, modifiers);
    }
    event(app, MouseEventKind::Up(MouseButton::Left), to, modifiers);
    frame_at(app, size.0, size.1);
}

/// The cells a hand passes through from `from` to `to`, as a terminal
/// reports them: one event for each cell entered.
fn path(from: (u16, u16), to: (u16, u16)) -> Vec<(u16, u16)> {
    let steps = from.0.abs_diff(to.0).max(from.1.abs_diff(to.1)).max(1);
    let lerp = |a: u16, b: u16, i: u16| (i32::from(a) + (i32::from(b) - i32::from(a)) * i32::from(i) / i32::from(steps)) as u16;
    (1..=steps).map(|i| (lerp(from.0, to.0, i), lerp(from.1, to.1, i))).collect()
}

/// What a press-and-drag of eight beats to the right did to the clip,
/// pressed on each of its drawn cells in turn: only the first and last
/// cell of the body's bottom row on a clip four cells wide or more trim
/// and stretch it; every other cell — the start edge and the number on
/// the top row, the underline under it — moves it.
fn every_cell_takes_hold(size: (u16, u16)) {
    for cells in [1, 2, 3, 4, 8, 20] {
        let probe = clip_app(cells, size);
        let rect = drawn(&probe);
        assert_eq!((rect.width, rect.height), (cells as u16, 3), "a {cells}-cell clip is drawn {rect:?}");
        for y in rect.top()..rect.bottom() {
            for x in rect.left()..rect.right() {
                let mut app = clip_app(cells, size);
                let (start, length) = span(&app);
                let to = along(&app, x, 8);
                drag_on(&mut app, size, (x, y), (to, y), KeyModifiers::NONE);
                let (s, l) = span(&app);
                let handle = cells >= 4 && y == rect.y + 1;
                let at = format!("{cells}-cell clip pressed at ({}, {}) of it", x - rect.x, y - rect.y);
                if handle && x == rect.left() {
                    assert!(s > start && s + l == start + length, "{at}: the front was not trimmed ({s}, {l})");
                } else if handle && x == rect.right() - 1 {
                    assert!(s == start && l > length, "{at}: the end was not stretched ({s}, {l})");
                } else {
                    assert_eq!((s, l), (start + moved(&app, x, to), length), "{at}: the clip did not move");
                }
                assert!(!app.nav.element_locked, "{at}: the drag left the clip held");
            }
        }
    }
}

#[test]
fn every_drawn_cell_of_a_clip_takes_hold_of_it() {
    every_cell_takes_hold(BIG);
}

#[test]
fn every_drawn_cell_takes_hold_on_the_smallest_screen() {
    every_cell_takes_hold(SMALL);
}

/// A click on a clip and, straight after it, a press that drags: the two
/// presses are a double click by the clock, but the second travelled, so
/// it is a drag — the clip moves, and does not open.
#[test]
fn a_click_then_a_quick_press_and_drag_moves_the_clip() {
    let mut app = clip_app(8, BIG);
    let rect = drawn(&app);
    let from = (rect.x + 3, rect.y);
    event(&mut app, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
    event(&mut app, MouseEventKind::Up(MouseButton::Left), from, KeyModifiers::NONE);
    frame_at(&mut app, BIG.0, BIG.1);
    let (start, length) = span(&app);
    let to = along(&app, from.0, 4);
    drag_on(&mut app, BIG, from, (to, from.1), KeyModifiers::NONE);
    assert_eq!(span(&app), (start + 4 * PPQ, length), "the second press's drag was swallowed");
    assert!(!app.nav.element_locked, "the drag opened the clip as a double click");

    // Two clicks that stay put are still the double click that opens it.
    let mut app = clip_app(8, BIG);
    for _ in 0..2 {
        event(&mut app, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
        event(&mut app, MouseEventKind::Up(MouseButton::Left), from, KeyModifiers::NONE);
    }
    assert!(app.nav.element_locked, "a double click no longer opens the clip");
    assert_eq!(app.nav.track_element, TrackElement::Clip(0));
}

/// The events of a drag as the main loop takes them — in bursts, the
/// motion coalesced — and as crossterm reads them from iTerm2 under
/// any-motion tracking (1003, SGR): the pointer's moves with no button
/// first (code 35, a move), the press (0, a left press), a report for each
/// cell entered with the button held (32, a left drag), the release (0
/// with a lower-case m). The clip moves on the first try from every state
/// a player meets it in.
#[test]
fn a_drag_through_the_event_loop_moves_the_clip_from_any_state() {
    type State = (&'static str, fn(&mut App));
    let states: [State; 6] = [
        ("song just opened", |_| {}),
        ("transport focused", |app| app.nav.focused_pane = Pane::Transport),
        ("clip view focused", |app| app.nav.focused_pane = Pane::ClipView),
        ("track selected", |app| press(app, KeyCode::Enter)),
        ("clip selected", |app| {
            app.nav.track_selected = true;
            app.nav.track_element = TrackElement::Clip(0);
            app.nav.open_clip_view(app.nav.track_cursor, 0);
        }),
        ("clip held", |app| {
            app.nav.track_selected = true;
            app.nav.track_element = TrackElement::Clip(0);
            press(app, KeyCode::Enter);
        }),
    ];
    for (state, set) in states {
        for size in [BIG, SMALL] {
            let mut app = clip_app(8, size);
            set(&mut app);
            frame_at(&mut app, size.0, size.1);
            let rect = drawn(&app);
            let from = (rect.x + 3, rect.y);
            let to = along(&app, from.0, 6);
            let (start, length) = span(&app);
            let at = |(column, row): (u16, u16), kind| Event::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE });
            let mut events = vec![at((from.0 - 2, from.1), MouseEventKind::Moved), at(from, MouseEventKind::Moved)];
            events.push(at(from, MouseEventKind::Down(MouseButton::Left)));
            events.extend(path(from, (to, from.1)).into_iter().map(|p| at(p, MouseEventKind::Drag(MouseButton::Left))));
            events.push(at((to, from.1), MouseEventKind::Up(MouseButton::Left)));
            let mut queue = events.into_iter();
            while app.drain_input(size, &mut || queue.next()) > 0 {
                frame_at(&mut app, size.0, size.1);
            }
            assert_eq!(span(&app), (start + moved(&app, from.0, to), length), "{state} at {size:?}: the clip did not move");
        }
    }
}
