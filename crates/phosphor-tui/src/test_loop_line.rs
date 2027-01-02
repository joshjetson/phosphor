//! The loop line — the bar numbers over the lanes — under the mouse and the
//! keys: the brace's ends on the lanes' grid at every zoom (a sixteenth
//! close in, bars far out, free with Alt), a brace drawn by a drag, the
//! playhead put by a click, the brace's menu copying, stamping and
//! repeating every track's music, every cell of the line pressed with a
//! terminal's own bytes, and the window's picture of the brace where it
//! really is.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;

use crate::test_clip_drag::event;
use crate::test_clip_editing::{beats, Lanes, BIG, SMALL};
use crate::test_support::press;
use crate::ui::hit::{BracePart, Target};

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;
const SIXTEENTH: i64 = PPQ / 4;

/// The lanes zoomed to show `bars` from the top, the brace on `brace`,
/// loop on.
fn braced(size: (u16, u16), bars: i64, brace: (i64, i64)) -> Lanes {
    let mut lanes = Lanes::new(size);
    let a = lanes.a;
    lanes.lay(a, beats(0, 8, 60));
    let tempo = std::sync::Arc::clone(&lanes.app.nav.tempo);
    lanes.app.nav.timeline.fit(0, bars * BAR, &tempo);
    lanes.app.nav.loop_editor.set_region(brace.0, brace.1);
    lanes.app.nav.loop_editor.enabled = true;
    lanes.app.sync_loop_to_transport();
    lanes.frame();
    lanes
}

fn ruler(lanes: &Lanes) -> ratatui::layout::Rect {
    lanes.app.mouse.hits.find(Target::Ruler).expect("no bar numbers")
}

fn brace(lanes: &Lanes) -> (i64, i64) {
    (lanes.app.nav.loop_editor.start, lanes.app.nav.loop_editor.end)
}

fn drag(lanes: &mut Lanes, from: (u16, u16), to: (u16, u16), modifiers: KeyModifiers) {
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), from, modifiers);
    lanes.frame();
    event(&mut lanes.app, MouseEventKind::Drag(MouseButton::Left), to, modifiers);
    lanes.frame();
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), to, modifiers);
    lanes.frame();
}

/// Where the brace's end handle is drawn.
fn end_handle(lanes: &Lanes) -> (u16, u16) {
    let r = lanes.app.mouse.hits.find(Target::Brace(BracePart::End)).expect("no end handle");
    (r.x, r.y)
}

/// Close in (four bars across), the end dragged to the cell a sixteenth
/// in lands the brace a sixteenth long; far out (sixty-four bars), the
/// end lands on a bar line; with Alt held it lands where the cell ends.
#[test]
fn the_braces_ends_follow_the_lanes_grid_at_every_zoom() {
    let mut lanes = braced(BIG, 4, (0, BAR));
    let (cell, y) = (lanes.column(0), ruler(&lanes).y);
    let from = end_handle(&lanes);
    drag(&mut lanes, from, (cell + 1, y), KeyModifiers::NONE);
    let (start, end) = brace(&lanes);
    assert_eq!(start, 0);
    assert_eq!(end % SIXTEENTH, 0, "the end is off the sixteenths: {end}");
    assert!(end <= 2 * SIXTEENTH, "close in the brace would not go below a bar: {end}");
    assert!(lanes.status().starts_with("loop 1-1.1."), "{}", lanes.status());
    // Down to the floor and no further.
    let from = end_handle(&lanes);
    drag(&mut lanes, from, (cell, y), KeyModifiers::NONE);
    assert!(brace(&lanes).1 - brace(&lanes).0 >= phosphor_app::state::MIN_LOOP_TICKS);

    let mut far = braced(BIG, 64, (0, 4 * BAR));
    let (from, to, y) = (end_handle(&far), far.column(9 * BAR + BAR / 3), ruler(&far).y);
    drag(&mut far, from, (to, y), KeyModifiers::NONE);
    assert_eq!(brace(&far).1 % BAR, 0, "far out the end is not on a bar line: {:?}", brace(&far));

    let mut free = braced(BIG, 4, (0, BAR));
    let (from, to, y) = (end_handle(&free), free.column(BAR + 5 * SIXTEENTH), ruler(&free).y);
    drag(&mut free, from, (to, y), KeyModifiers::ALT);
    let moved = free.tick_at(to) - free.tick_at(from.0);
    assert_eq!(brace(&free).1, BAR + moved, "Alt did not free the end from the grid");
    assert_ne!(brace(&free).1 % SIXTEENTH, 0, "this drag lands on the grid anyway: the test lost its point");
}

/// A drag along the bar numbers off the brace draws a new one there, loop
/// on, the loop editor on it; Esc mid-drag takes it back, loop off again.
#[test]
fn a_drag_on_the_bar_numbers_draws_a_brace() {
    let mut lanes = braced(BIG, 4, (0, BAR));
    lanes.app.nav.loop_editor.enabled = false;
    lanes.app.nav.loop_editor.set_region(0, BAR);
    lanes.frame();
    let y = ruler(&lanes).y;
    let (from, to) = (lanes.column(2 * BAR + PPQ), lanes.column(2 * BAR + PPQ + SIXTEENTH));
    drag(&mut lanes, (from, y), (to, y), KeyModifiers::NONE);
    let (start, end) = brace(&lanes);
    assert!(lanes.app.nav.loop_editor.enabled && lanes.app.nav.loop_editor.active);
    assert_eq!(start % SIXTEENTH, 0);
    assert!((2 * BAR + PPQ - SIXTEENTH..=2 * BAR + PPQ).contains(&start), "{start}");
    assert!(end - start <= 3 * SIXTEENTH && end > start, "{start}..{end}");
    assert!(lanes.app.engine.transport.is_looping(), "the transport is not looping the brace");

    // Esc mid-drag: nothing happened.
    let mut lanes = braced(BIG, 4, (0, BAR));
    lanes.app.nav.loop_editor.enabled = false;
    lanes.app.sync_loop_to_transport();
    lanes.frame();
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), (from, y), KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Drag(MouseButton::Left), (to + 4, y), KeyModifiers::NONE);
    lanes.app.settle_grab();
    press(&mut lanes.app, KeyCode::Esc);
    assert_eq!(brace(&lanes), (0, BAR), "Esc kept the drawn brace");
    assert!(!lanes.app.nav.loop_editor.enabled, "Esc left the loop on");
}

/// A click on the bar numbers off the brace puts the playhead on the grid
/// line there; a click on the brace puts its editor on it; a double click
/// turns the loop off and on.
#[test]
fn clicks_on_the_loop_line() {
    let mut lanes = braced(BIG, 4, (0, BAR));
    let y = ruler(&lanes).y;
    let x = lanes.column(2 * BAR + PPQ);
    drag(&mut lanes, (x, y), (x, y), KeyModifiers::NONE);
    let at = lanes.app.engine.transport.position_ticks();
    assert_eq!(at % SIXTEENTH, 0);
    assert!((2 * BAR + PPQ - SIXTEENTH..=2 * BAR + PPQ + SIXTEENTH).contains(&at), "the playhead went to {at}");
    assert_eq!(brace(&lanes), (0, BAR), "a click drew a brace");

    let on = lanes.app.mouse.hits.find(Target::Brace(BracePart::Body)).map(|r| (r.x + r.width / 2, r.y)).unwrap();
    drag(&mut lanes, on, on, KeyModifiers::NONE);
    assert!(lanes.app.nav.loop_editor.active, "a click on the brace did not give it the keys");
    drag(&mut lanes, on, on, KeyModifiers::NONE);
    assert!(!lanes.app.nav.loop_editor.enabled, "a double click did not turn the loop off");
    assert_eq!(brace(&lanes), (0, BAR));
}

/// The brace's menu, on the owner's fill: a sixteenth of drums copied,
/// stamped three times at the end of bar 8 by p p p, the bars after it
/// untouched; D repeats four bars after themselves; one undo each.
#[test]
fn the_brace_menu_copies_stamps_and_repeats_every_track() {
    let mut lanes = braced(BIG, 16, (0, SIXTEENTH));
    let (a, b) = (lanes.a, lanes.b);
    lanes.lay(b, crate::state::Clip::of_notes(0, BAR, vec![NoteSnapshot::new(36, 120, 0, PPQ), NoteSnapshot::new(38, 100, PPQ, SIXTEENTH)]));
    let menu = |lanes: &mut Lanes, key: char| {
        lanes.frame();
        let at = lanes.app.mouse.hits.find(Target::Brace(BracePart::Body)).map(|r| (r.x, r.y)).unwrap();
        event(&mut lanes.app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
        lanes.frame();
        assert!(lanes.app.nav.context_menu.is_some(), "no menu on the brace");
        press(&mut lanes.app, KeyCode::Char(key));
        lanes.frame();
    };
    menu(&mut lanes, 'y');
    let section = lanes.app.nav.section_clip.clone().expect("copy section copied nothing");
    assert_eq!(section.len_ticks, SIXTEENTH);
    assert!(section.tracks.iter().flat_map(|t| &t.notes).all(|n| n.duration_ticks <= SIXTEENTH), "a tail rang past the brace");
    let fill = 7 * BAR + 3 * PPQ;
    lanes.app.nav.loop_editor.set_region(fill, fill + SIXTEENTH);
    let steps = lanes.steps();
    for _ in 0..3 {
        menu(&mut lanes, 'p');
    }
    assert_eq!(lanes.steps(), steps + 3);
    assert_eq!(brace(&lanes).0, fill + 3 * SIXTEENTH, "the brace did not leapfrog");
    let kicks: Vec<i64> = lanes.app.nav.tracks[b].clips.iter().flat_map(|c| c.notes.iter().filter(|n| n.note == 36).map(move |n| c.start_tick + n.start_tick)).collect();
    assert_eq!(kicks, vec![0, fill, fill + SIXTEENTH, fill + 2 * SIXTEENTH]);
    // D: bars 1-4 copied after themselves, the brace onto the copy.
    let notes = |lanes: &Lanes, from: i64, to: i64| {
        let clips = &lanes.app.nav.tracks[a].clips;
        clips.iter().flat_map(|c| c.notes.iter().map(move |n| c.start_tick + n.start_tick)).filter(|t| (from..to).contains(t)).count()
    };
    let later = notes(&lanes, 4 * BAR, 8 * BAR);
    assert_eq!(later, 16 - 1 + 3, "the fill's three stamps, one over a beat's note");
    lanes.app.nav.loop_editor.set_region(0, 4 * BAR);
    menu(&mut lanes, 'D');
    assert_eq!(brace(&lanes), (4 * BAR, 8 * BAR));
    assert_eq!(notes(&lanes, 4 * BAR, 8 * BAR), notes(&lanes, 0, 4 * BAR));
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(notes(&lanes, 4 * BAR, 8 * BAR), later, "u did not take the duplicate back");
}

/// Every cell of the loop line pressed the way a terminal sends it —
/// iTerm2's SGR bytes — a click and a drag two cells on, at the largest
/// and the smallest screen: nothing breaks, the brace never turns inside
/// out or below its floor, a click off the brace moves the playhead and
/// one on it gives the brace the keys. The tally is printed.
#[test]
fn every_cell_of_the_loop_line_answers() {
    for size in [BIG, SMALL] {
        let mut lanes = braced(size, 8, (BAR, 2 * BAR));
        let line = ruler(&lanes);
        let (mut on, mut off, mut drawn) = (0, 0, 0);
        for x in line.x..line.right() {
            let mut fresh = braced(size, 8, (BAR, 2 * BAR));
            // Off every grid, so any click moves it.
            fresh.app.engine.transport.set_position(BAR * 7 + 7);
            let target = fresh.app.mouse.hits.at(x, line.y).map(|(_, t)| t);
            for (cb, up) in [(0, false), (0, true)] {
                fresh.app.handle_event(crate::test_sgr::sgr(&crate::test_sgr::report(cb, (x, line.y), up)));
            }
            fresh.frame();
            match target {
                Some(Target::Brace(_)) => {
                    assert!(fresh.app.nav.loop_editor.active, "{size:?} x {x}: a click on the brace did nothing");
                    on += 1;
                }
                Some(Target::Ruler) => {
                    assert_ne!(fresh.app.engine.transport.position_ticks(), BAR * 7 + 7, "{size:?} x {x}: a click off the brace did not move the playhead");
                    off += 1;
                }
                _ => {}
            }
            // A drag two cells on from here.
            let to = (x + 2).min(line.right() - 1);
            for (cb, at, up) in [(0, x, false), (32, to, false), (0, to, true)] {
                fresh.app.handle_event(crate::test_sgr::sgr(&crate::test_sgr::report(cb, (at, line.y), up)));
                fresh.app.settle_grab();
            }
            fresh.frame();
            let (s, e) = brace(&fresh);
            assert!(s >= 0 && e - s >= phosphor_app::state::MIN_LOOP_TICKS, "{size:?} x {x}: the brace broke: {s}..{e}");
            if (s, e) != (BAR, 2 * BAR) {
                drawn += 1;
            }
        }
        lanes.frame();
        println!("{size:?}: {} cells · {on} on the brace · {off} off it · {drawn} drags moved or drew it", line.width);
        assert!(on > 0 && off > 0 && drawn > 0);
    }
}

/// The window's picture of the brace: its band from the very place its
/// start falls to where its end does, not a whole cell either side, and
/// the window's cells the terminal's own.
#[test]
fn the_window_draws_the_brace_where_it_is() {
    use crate::pixels::Shape;
    use crate::test_pixels_scenes::tests::{draw, drawn_in_a_window};
    let scene = || {
        let mut lanes = braced(BIG, 32, (3 * BAR + PPQ + SIXTEENTH, 3 * BAR + 2 * PPQ));
        lanes.app.nav.loop_editor.focus();
        lanes
    };
    let terminal = draw(&mut scene().app, BIG.0, BIG.1);
    let _window = crate::pixels::tests::Window::open();
    let mut lanes = scene();
    let (window, pictures) = drawn_in_a_window(&mut lanes.app, BIG.0, BIG.1);
    assert!(terminal == window, "the window's cells differ from the terminal's");
    let line = ruler(&lanes);
    let view = lanes.app.nav.timeline.window(&lanes.app.nav.tempo);
    let w = usize::from(line.width);
    let x0 = f32::from(line.x) + view.place(3 * BAR + PPQ + SIXTEENTH, w) as f32;
    let band = pictures.shapes.iter().find_map(|s| match s {
        Shape::Box { at, .. } if (at[1] - f32::from(line.y)).abs() < 0.01 => Some(*at),
        _ => None,
    });
    let at = band.expect("no band on the bar numbers");
    assert!((at[0] - x0).abs() < 1e-3, "the band starts at {}, the brace at {x0}", at[0]);
    assert!(at[0].fract() > 0.01, "this brace starts inside a cell: the test lost its point");
    let lines = pictures.shapes.iter().filter(|s| matches!(s, Shape::Line { at, .. } if (at[0] - x0).abs() < 1e-3)).count();
    assert_eq!(lines, 1, "the start's edge is not drawn where it is");
}

/// The loop line's screens for the window's screenshots: a sixteenth
/// braced close in, the brace's menu, and a fill's pieces selected with
/// their menu, at both sizes. `PHOS_PIXELS_DUMP` is the folder; run by
/// hand with `--ignored`.
#[test]
#[ignore]
fn dump_the_loop_line_for_the_window() {
    use crate::test_pixels_scenes::tests::{drawn_in_a_window, save};
    let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
    let _window = crate::pixels::tests::Window::open();
    let right_click = |lanes: &mut Lanes, at: (u16, u16)| {
        event(&mut lanes.app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
        lanes.frame();
    };
    for size in [BIG, SMALL] {
        let mut sixteenth = braced(size, 4, (PPQ + SIXTEENTH, PPQ + 2 * SIXTEENTH));
        sixteenth.app.nav.loop_editor.focus();
        let (cells, pictures) = drawn_in_a_window(&mut sixteenth.app, size.0, size.1);
        save(&dir, &format!("loop-sixteenth-{}x{}", size.0, size.1), &cells, &pictures);

        let at = sixteenth.app.mouse.hits.find(Target::Brace(BracePart::Body)).map(|r| (r.x, r.y)).unwrap();
        right_click(&mut sixteenth, at);
        let (cells, pictures) = drawn_in_a_window(&mut sixteenth.app, size.0, size.1);
        save(&dir, &format!("brace-menu-{}x{}", size.0, size.1), &cells, &pictures);

        let mut pieces = Lanes::new(size);
        let a = pieces.a;
        for k in 0..4 {
            pieces.lay(a, crate::state::Clip::of_notes(k * SIXTEENTH, SIXTEENTH, vec![NoteSnapshot::new(38 + k as u8, 110, 0, SIXTEENTH / 2)]));
        }
        let tempo = std::sync::Arc::clone(&pieces.app.nav.tempo);
        pieces.app.nav.timeline.fit(0, BAR, &tempo);
        pieces.select(a, 0);
        for _ in 0..3 {
            press(&mut pieces.app, KeyCode::Char('L'));
        }
        pieces.frame();
        let rect = pieces.app.mouse.hits.find(Target::Track(a, phosphor_app::state::TrackElement::Clip(1))).unwrap();
        right_click(&mut pieces, (rect.x, rect.y));
        let (cells, pictures) = drawn_in_a_window(&mut pieces.app, size.0, size.1);
        save(&dir, &format!("join-menu-{}x{}", size.0, size.1), &cells, &pictures);
    }
}
