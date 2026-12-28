//! Resizing notes with the mouse, cell by cell: a note's last quarter
//! stretches its end, its first cell (on a note of five cells or more)
//! trims its start, its middle carries it, and a note too short to spare a
//! cell is stretched from the empty cell after it. Every cell of notes one
//! to twenty-odd cells wide, at four zooms, both ways; the edge lands on
//! the nearest grid line, or where it is dropped with the snap off; the
//! highlight resizes together; one undo step a drag; Esc calls it off; the
//! handles light under the pointer.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::style::Modifier;

use phosphor_core::transport::Transport;

use crate::app::App;
use crate::test_mouse::{frame, mouse};
use crate::test_mouse_edit::{drag, notes, roll_app, steps};
use crate::test_support::press;
use crate::ui::hit::Target;
use crate::ui::piano_roll::note_handles;

const PPQ: i64 = Transport::PPQ;
/// The roll's default grid step, an eighth: one column.
const STEP: i64 = PPQ / 2;

/// What pressing a note's cell and dragging did to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Did {
    End,
    Start,
    Move,
    Nothing,
}

fn note_tuple(app: &App, i: usize) -> (u8, i64, i64) {
    let n = &app.nav.active_clip().unwrap().notes[i];
    (n.note, n.start_tick, n.duration_ticks)
}

/// Press `at`, drag `dx` cells along the row by way of the row below (a
/// hand is never quite level), let go: what it did to note `i`. Then `u`,
/// and the clip is as it was.
fn try_drag(app: &mut App, i: usize, at: (u16, u16), dx: i16) -> Did {
    let before = notes(app);
    let (n0, s0, l0) = note_tuple(app, i);
    let to = (at.0.saturating_add_signed(dx), at.1);
    let path = [(at.0.saturating_add_signed(dx.signum()), at.1 + 1), to];
    drag(app, MouseButton::Left, at, &path, KeyModifiers::NONE);
    let (n1, s1, l1) = note_tuple(app, i);
    let did = match (n1 == n0, s1 == s0, s1 + l1 == s0 + l0) {
        (true, true, true) => Did::Nothing,
        (true, true, false) => Did::End,
        (true, false, true) => Did::Start,
        _ if l1 == l0 => Did::Move,
        _ => panic!("note {i} both moved and resized: {:?} -> {:?}", (n0, s0, l0), (n1, s1, l1)),
    };
    if did != Did::Nothing {
        assert_eq!(steps(app), 1, "the drag was more than one undo step");
        press(app, KeyCode::Char('u'));
        frame(app);
        assert_eq!(notes(app), before, "one u did not put the drag back");
    }
    app.nav.undo_stack = Default::default();
    did
}

/// Notes from a 64th to three bars long, each on its own row from C4 up,
/// each starting on the second column with room after it.
const LENGTHS: [i64; 10] = [PPQ / 16, PPQ / 8, PPQ / 4, STEP, 3 * STEP / 2, 2 * STEP, 3 * STEP, 4 * STEP, 6 * STEP, 8 * STEP];

fn lengths_app() -> App {
    let spec: Vec<(u8, i64, i64)> = LENGTHS.iter().enumerate().map(|(k, &len)| (60 + k as u8, STEP, len)).collect();
    let mut app = roll_app(&spec);
    // Four bars, so there is room to grow at every zoom.
    app.nav.active_clip_mut().unwrap().length_ticks = 16 * PPQ;
    app.nav.clip_view.piano_roll.update_column_count();
    app.nav.clip_view.piano_roll.cursor_to_note(64);
    frame(&mut app);
    app
}

/// Where note `i` is drawn: its row, its first cell and how many cells.
fn drawn(app: &App, i: usize) -> (u16, u16, usize) {
    let r = app.mouse.hits.find(Target::Note(i)).unwrap_or_else(|| panic!("note {i} is not on the screen"));
    (r.y, r.x, usize::from(r.width))
}

/// How many cells one grid step takes on row `y` at the zoom drawn.
fn cells_per_step(app: &App, y: u16) -> f64 {
    let (rect, target) = app.mouse.hits.nearest_drawn(y, |t| matches!(t, Target::RollRow { .. })).unwrap();
    let Target::RollRow { cols, .. } = target else { unreachable!() };
    f64::from(rect.width) / f64::from(cols)
}

/// Every cell of every note, at four zooms, dragged both ways: the end
/// handle resizes the end, the start handle the start, the middle moves —
/// every time — and the zones are the ones `note_handles` names.
#[test]
fn every_cell_of_every_note_does_what_its_zone_says() {
    let mut widths = std::collections::BTreeSet::new();
    for zoom in [0i32, 1, -1, -2] {
        let mut app = lengths_app();
        for _ in 0..zoom.unsigned_abs() {
            let col = app.nav.clip_view.piano_roll.column;
            app.nav.clip_view.piano_roll.zoom_step(zoom > 0, col);
        }
        app.nav.clip_view.piano_roll.scroll_to(0);
        frame(&mut app);
        for (i, &length) in LENGTHS.iter().enumerate() {
            let (y, first, w) = drawn(&app, i);
            let (start_cells, end_cells) = note_handles(w);
            widths.insert(w);
            // Far enough to cross a grid line at every zoom.
            let reach = cells_per_step(&app, y).ceil() as i16 + 1;
            let after = u16::from(w <= 2);
            for x in first..first + w as u16 + after {
                let pos = usize::from(x - first);
                let zone = match pos {
                    _ if pos >= w || pos >= w - end_cells => Did::End,
                    _ if pos < start_cells => Did::Start,
                    _ => Did::Move,
                };
                let want_target = match zone {
                    Did::End => Target::NoteEnd(i),
                    Did::Start => Target::NoteStart(i),
                    _ => Target::Note(i),
                };
                let here = format!("zoom {zoom}, note {i} ({w} cells), cell {pos}");
                assert_eq!(app.mouse.hits.at(x, y).map(|(_, t)| t), Some(want_target), "{here}");
                for dx in [reach, -reach] {
                    let did = try_drag(&mut app, i, (x, y), dx);
                    // A note a step long or shorter keeps its length against
                    // a drag that would close it; a start never runs off the
                    // clip's front.
                    let held = length <= STEP &&((zone == Did::End && dx < 0) || (zone == Did::Start && dx > 0));
                    let want = if held { Did::Nothing } else { zone };
                    assert_eq!(did, want, "{here}, dx {dx}");
                }
            }
        }
    }
    assert!(widths.contains(&1) && widths.iter().any(|&w| w >= 18), "the sweep missed short or long notes: {widths:?}");
}

/// Under a third of a step of travel is nearer the line the end is on, and
/// nothing moves; over two thirds is nearer the next, and the end lands
/// there — either way, at the opening zoom and at the default 4-bar one.
#[test]
fn the_end_lands_on_the_grid_line_nearest_the_pointer() {
    for (mut app, i) in [(roll_app(&[(60, STEP, 2 * STEP)]), 0), (lengths_app(), 5)] {
        let (y, first, w) = drawn(&app, i);
        let (pitch, start, len) = note_tuple(&app, i);
        let cps = cells_per_step(&app, y);
        let (near, far) = ((cps * 0.3).floor() as i16, (cps * 0.7).ceil() as i16);
        let end = first + w as u16 - 1;
        for (dx, want) in [(near, len), (far, len + STEP), (-near, len), (-far, len - STEP)] {
            if want < STEP {
                continue;
            }
            drag(&mut app, MouseButton::Left, (end, y), &[(end.saturating_add_signed(dx), y)], KeyModifiers::NONE);
            assert_eq!(note_tuple(&app, i), (pitch, start, want), "dragged {dx} cells of {cps} a step");
            if want != len {
                press(&mut app, KeyCode::Char('u'));
                frame(&mut app);
            }
        }
    }
}

/// With the snap off (`#`), an edge lands on the cell it is dropped on —
/// a fraction of a step — and `#` again puts the snap back on.
#[test]
fn with_the_snap_off_an_edge_lands_where_it_is_dropped() {
    let mut app = roll_app(&[(60, STEP, 2 * STEP)]);
    press(&mut app, KeyCode::Char('#'));
    assert!(!app.nav.clip_view.piano_roll.snap_enabled, "# did not turn the roll's snap off");
    frame(&mut app);
    let (y, first, w) = drawn(&app, 0);
    let end = first + w as u16 - 1;
    drag(&mut app, MouseButton::Left, (end, y), &[(end + 1, y)], KeyModifiers::NONE);
    let (_, start, len) = note_tuple(&app, 0);
    assert_eq!(start, STEP);
    assert!(len > 2 * STEP && len < 3 * STEP, "the end did not land a cell on: {len}");
    let (_, first, _) = drawn(&app, 0);
    drag(&mut app, MouseButton::Left, (first, y), &[(first + 1, y)], KeyModifiers::NONE);
    let (_, trimmed, _) = note_tuple(&app, 0);
    assert!(trimmed > STEP && trimmed < 2 * STEP, "the start did not trim a cell: {trimmed}");
    assert_eq!(note_tuple(&app, 0).1 + note_tuple(&app, 0).2, start + len, "the trim moved the end");
    press(&mut app, KeyCode::Char('#'));
    assert!(app.nav.clip_view.piano_roll.snap_enabled, "# did not turn it back on");
}

/// A highlight of several notes resizes together by the note held, each
/// by the same amount, in one undo step; a note outside it stays put.
#[test]
fn the_highlight_resizes_together_in_one_undo_step() {
    let mut app = roll_app(&[(60, 0, 2 * STEP), (62, 0, 2 * STEP), (64, 0, 2 * STEP), (72, 4 * STEP, STEP)]);
    let roll = &mut app.nav.clip_view.piano_roll;
    (roll.highlight_start, roll.highlight_end) = (Some(0), Some(1));
    (roll.row_highlight_low, roll.row_highlight_high) = (Some(60), Some(64));
    frame(&mut app);
    let (y, first, w) = drawn(&app, 1);
    let end = first + w as u16 - 1;
    let two = (2.0 * cells_per_step(&app, y)).round() as u16;
    drag(&mut app, MouseButton::Left, (end, y), &[(end + two / 2, y), (end + two, y)], KeyModifiers::NONE);
    assert_eq!(notes(&app), vec![(60, 0, 4 * STEP), (62, 0, 4 * STEP), (64, 0, 4 * STEP), (72, 4 * STEP, STEP)]);
    assert_eq!(steps(&app), 1);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(notes(&app), vec![(60, 0, 2 * STEP), (62, 0, 2 * STEP), (64, 0, 2 * STEP), (72, 4 * STEP, STEP)]);
}

/// Esc while the end is held: the note as it was, nothing to undo.
#[test]
fn esc_mid_drag_puts_the_note_back() {
    let mut app = roll_app(&[(60, STEP, STEP)]);
    let (y, first, w) = drawn(&app, 0);
    let end = first + w as u16 - 1;
    let to = end + (2.0 * cells_per_step(&app, y)).round() as u16;
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (end, y), KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (to, y), KeyModifiers::NONE);
    frame(&mut app);
    assert_eq!(notes(&app), vec![(60, STEP, 3 * STEP)], "the drag did not stretch the note");
    press(&mut app, KeyCode::Esc);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (to, y), KeyModifiers::NONE);
    assert_eq!(notes(&app), vec![(60, STEP, STEP)]);
    assert_eq!(steps(&app), 0, "a cancelled drag left an undo step");
}

/// The pointer resting on a handle lights it whole, the empty cell after
/// a short note included; on the middle, only the ring under the note.
#[test]
fn the_handles_light_under_the_pointer() {
    let mut app = roll_app(&[(60, STEP, 4 * STEP), (62, STEP, PPQ / 24)]);
    let lit = |app: &mut App, at: (u16, u16)| {
        mouse(app, MouseEventKind::Moved, at, KeyModifiers::NONE);
        let backend = ratatui::backend::TestBackend::new(120, 40);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        app.follow_layout(120, 40);
        let (nav, hits, at) = (&app.nav, &mut app.mouse.hits, app.mouse.at);
        let buf = terminal
            .draw(|f| {
                crate::ui::draw(f, &snapshot, nav, None, hits);
                hits.settle(f.buffer_mut(), at);
            })
            .unwrap()
            .buffer
            .clone();
        let y = at.unwrap().1;
        (0..120).filter(|&x| buf[(x, y)].modifier.contains(Modifier::REVERSED)).collect::<Vec<u16>>()
    };
    let (y, first, w) = drawn(&app, 0);
    let end_cells = note_handles(w).1 as u16;
    let last = first + w as u16 - 1;
    assert_eq!(lit(&mut app, (last, y)), (last + 1 - end_cells..=last).collect::<Vec<_>>(), "the end handle");
    assert_eq!(lit(&mut app, (first, y)), vec![first], "the start handle");
    assert!(lit(&mut app, (first + 2, y)).is_empty(), "the middle lit up as a handle");
    let (y, first, w) = drawn(&app, 1);
    assert_eq!(w, 1, "the short note is not one cell at this zoom");
    assert_eq!(lit(&mut app, (first + 1, y)), vec![first + 1], "the cell after a short note");
}

/// Hi-hats drawn click by click, zoomed out so each is one cell: every
/// click on the cell after the last note draws the next, never selects
/// the one before; a drag from that cell still stretches it.
#[test]
fn clicks_draw_a_run_of_one_cell_notes_and_a_drag_still_stretches() {
    let mut app = roll_app(&[]);
    app.nav.active_clip_mut().unwrap().length_ticks = 64 * PPQ;
    app.nav.clip_view.piano_roll.update_column_count();
    frame(&mut app);
    while app.nav.clip_view.piano_roll.zoom_step(false, 0) {
        frame(&mut app);
    }
    app.nav.clip_view.piano_roll.scroll_to(0);
    frame(&mut app);
    let row = drawn_row(&app, 60);
    let cps = cells_per_step(&app, row);
    assert!(cps <= 1.0, "not zoomed out to a step a cell: {cps}");
    let first = (0..120).find(|&x| matches!(app.mouse.hits.at(x, row), Some((_, Target::RollCell { .. })))).unwrap();
    for k in 0..3 {
        drag(&mut app, MouseButton::Left, (first + k, row), &[], KeyModifiers::NONE);
    }
    let drawn = notes(&app);
    assert_eq!(drawn.len(), 3, "three clicks drew {drawn:?}");
    assert!(drawn.windows(2).all(|w| w[1].1 > w[0].1), "the notes are not one after another: {drawn:?}");
    // A drag from the cell after the last one stretches it.
    let (y, x0, w) = drawn_by_start(&app, drawn[2].1);
    let before = notes(&app);
    drag(&mut app, MouseButton::Left, (x0 + w as u16, y), &[(x0 + w as u16 + 2, y)], KeyModifiers::NONE);
    let after = notes(&app);
    assert_eq!(after.len(), 3, "the drag drew a note");
    assert!(after[2].2 > before[2].2 && after[2].1 == before[2].1, "the drag did not stretch the last note: {after:?}");
}

/// The roll's row for `pitch`.
fn drawn_row(app: &App, pitch: u8) -> u16 {
    (0..40).find(|&y| (0..120).any(|x| matches!(app.mouse.hits.at(x, y), Some((_, Target::RollCell { pitch: p, .. })) if p == pitch))).unwrap()
}

/// Where the note starting at `start` is drawn.
fn drawn_by_start(app: &App, start: i64) -> (u16, u16, usize) {
    let i = app.nav.active_clip().unwrap().notes.iter().position(|n| n.start_tick == start).unwrap();
    drawn(app, i)
}

/// A note carried across another note's row — by the mouse with a hand
/// that strays a row, and by the keys — leaves that note where it was; a
/// selection of several moves together and nothing else joins it.
#[test]
fn a_carried_note_never_sweeps_up_the_notes_it_passes() {
    let start = [(62, STEP, 6 * STEP), (61, STEP, 4 * STEP)];
    // The mouse.
    let mut app = roll_app(&start);
    let (y, first, _) = drawn(&app, 0);
    let cps = cells_per_step(&app, y).round() as u16;
    let at = (first + cps, y);
    drag(&mut app, MouseButton::Left, at, &[(at.0 + 1, y + 1), (at.0 + cps, y)], KeyModifiers::NONE);
    assert_eq!(notes(&app), vec![(61, STEP, 4 * STEP), (62, 2 * STEP, 6 * STEP)], "the mouse swept a note up");
    // The keys: down onto the other note's row, along, and back up.
    let mut app = roll_app(&start);
    let roll = &mut app.nav.clip_view.piano_roll;
    (roll.highlight_start, roll.highlight_end) = (Some(1), Some(6));
    (roll.row_highlight_low, roll.row_highlight_high) = (Some(62), Some(62));
    for key in ['j', 'l', 'k'] {
        press(&mut app, KeyCode::Char(key));
    }
    assert_eq!(notes(&app), vec![(61, STEP, 4 * STEP), (62, 2 * STEP, 6 * STEP)], "the keys swept a note up");
    // Several together: two carried over a third's row; the third stays.
    let mut app = roll_app(&[(64, 0, STEP), (65, 0, STEP), (63, 0, STEP)]);
    let roll = &mut app.nav.clip_view.piano_roll;
    (roll.highlight_start, roll.highlight_end) = (Some(0), Some(0));
    (roll.row_highlight_low, roll.row_highlight_high) = (Some(64), Some(65));
    for key in ['j', 'j', 'l', 'k', 'k'] {
        press(&mut app, KeyCode::Char(key));
    }
    assert_eq!(notes(&app), vec![(63, 0, STEP), (64, STEP, STEP), (65, STEP, STEP)]);
}

/// The keys resize as they always have: Enter on a highlight, then `L`
/// stretches the end a step and `h` trims the start back a step.
#[test]
fn the_keys_resize_as_before() {
    let mut app = roll_app(&[(60, STEP, STEP)]);
    let roll = &mut app.nav.clip_view.piano_roll;
    (roll.highlight_start, roll.highlight_end) = (Some(1), Some(1));
    (roll.row_highlight_low, roll.row_highlight_high) = (Some(60), Some(60));
    press(&mut app, KeyCode::Enter);
    crate::test_support::press_shift(&mut app, 'L');
    assert_eq!(notes(&app), vec![(60, STEP, 2 * STEP)]);
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(notes(&app), vec![(60, 0, 3 * STEP)]);
}
