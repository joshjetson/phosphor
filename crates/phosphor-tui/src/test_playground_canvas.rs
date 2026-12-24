//! The playground's canvas, driven the way the terminal drives it: a
//! circle dragged lands where the button comes up, one undo puts it back;
//! the keys carry it the same; the chains' wires run between the right
//! circles, round and back for a set that goes round; a wire drawn from a
//! port links as `L` does; the places go into the song, and a song never
//! moved opens in the grid it always had; and the screen draws at the
//! smallest size and a large one.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::layout::Rect;

use phosphor_app::playground::screen::Holding;

use crate::app::App;
use crate::test_mouse::{frame_at, mouse};
use crate::test_playground::{song, with_circles};
use crate::test_support::{press, press_ctrl, screen};
use crate::ui::hit::{Spot, Target};

const BIG: (u16, u16) = (140, 40);
const SMALL: (u16, u16) = (60, 16);

/// The playground with `count` circles — the two song clips' and copies —
/// drawn on a screen of `size`.
fn canvas(count: usize, size: (u16, u16)) -> App {
    let mut app = song();
    with_circles(&mut app);
    press(&mut app, KeyCode::Char('y'));
    while app.nav.playground.slots.len() < count {
        press(&mut app, KeyCode::Char('p'));
    }
    app.nav.playground_screen.cursor = 0;
    frame_at(&mut app, size.0, size.1);
    app
}

fn ring(app: &App, index: usize) -> Rect {
    app.mouse.hits.find(Target::Playground(Spot::Circle(index))).unwrap_or_else(|| panic!("circle {index} is not drawn"))
}

/// A press at `from`, the pointer dragged to `to` a cell at a time across
/// and then down, and let go there — then the next frame.
fn drag(app: &mut App, from: (u16, u16), to: (u16, u16), size: (u16, u16)) {
    let left = MouseButton::Left;
    mouse(app, MouseEventKind::Down(left), from, KeyModifiers::NONE);
    let mut at = from;
    while at != to {
        if at.0 != to.0 {
            at.0 = if to.0 > at.0 { at.0 + 1 } else { at.0 - 1 };
        } else {
            at.1 = if to.1 > at.1 { at.1 + 1 } else { at.1 - 1 };
        }
        mouse(app, MouseEventKind::Drag(left), at, KeyModifiers::NONE);
    }
    mouse(app, MouseEventKind::Up(left), to, KeyModifiers::NONE);
    frame_at(app, size.0, size.1);
}

fn places(app: &App) -> Vec<Option<phosphor_app::playground::canvas::Place>> {
    app.nav.playground.slots.iter().map(|s| s.at).collect()
}

/// Where circle `index`'s name — its handle — is drawn: a cell on it.
fn handle(app: &App, index: usize) -> (u16, u16) {
    let r = app.mouse.hits.find(Target::Playground(Spot::Name(index))).unwrap_or_else(|| panic!("no name for {index}"));
    (r.x + 2, r.y)
}

/// A circle dragged by its name a circle's room on lands there, snapped
/// to the canvas, every other circle where the grid had it; one `u` puts
/// the grid back exactly, and Ctrl+R the move. The ring launches on the
/// press, as a clip's button does.
#[test]
fn a_dragged_circle_lands_where_it_is_let_go_and_one_undo_puts_it_back() {
    for size in [BIG, SMALL] {
        let mut app = canvas(2, size);
        let before: Vec<Rect> = (0..2).map(|i| ring(&app, i)).collect();
        // The first a row down and across where there is room for one; at
        // the smallest size, the second across onto where the add circle
        // was — clear of the first by more than a unit.
        let index = if size == BIG { 0 } else { 1 };
        let r = before[index];
        let (across, down) = if size == BIG { (r.width + 2, r.height + 1) } else { (r.width + 2, 0) };
        let grab = handle(&app, index);
        drag(&mut app, grab, (grab.0 + across, grab.1 + down), size);
        assert!(app.nav.playground.pinned(), "{size:?}: the drag gave the circles no places");
        let moved = ring(&app, index);
        assert_eq!((moved.x, moved.y), (r.x + across, r.y + down), "{size:?}: it did not land where it was let go");
        let other = 1 - index;
        assert_eq!(ring(&app, other), before[other], "{size:?}: circle {other} moved with it");
        assert_eq!(app.nav.playground_screen.cursor, index);
        assert!(app.nav.playground_screen.held.is_none(), "{size:?}: the carry was left held");
        assert_eq!(app.nav.playground.on(phosphor_core::mixer::playground::PlayerId::A), None, "a drag launched it");

        press(&mut app, KeyCode::Char('u'));
        frame_at(&mut app, size.0, size.1);
        assert!(!app.nav.playground.pinned(), "{size:?}: undo kept the places");
        assert_eq!((0..2).map(|i| ring(&app, i)).collect::<Vec<_>>(), before, "{size:?}: undo did not bring the grid back");
        press_ctrl(&mut app, 'r');
        frame_at(&mut app, size.0, size.1);
        assert_eq!(ring(&app, index), moved, "{size:?}: redo did not move it again");

        // The ring launches on the press itself, before any release.
        let at = (moved.x + 1, moved.y + 1);
        let placed = places(&app);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        let id = app.nav.playground.slots[index].id;
        assert_eq!(app.nav.playground.on(phosphor_core::mixer::playground::PlayerId::A), Some(id), "{size:?}: the press did not launch");
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (at.0 + 6, at.1), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (at.0 + 6, at.1), KeyModifiers::NONE);
        assert_eq!(places(&app), placed, "{size:?}: a drag on the ring moved it");
    }
}

/// A click on a name that wobbles a cell picks the circle and moves
/// nothing: no places given, no undo step.
#[test]
fn a_wobbling_click_on_a_name_moves_nothing() {
    let mut app = canvas(3, BIG);
    let steps = app.nav.undo_stack.newest_id();
    let at = handle(&app, 1);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (at.0 + 1, at.1), KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (at.0 + 1, at.1), KeyModifiers::NONE);
    assert!(!app.nav.playground.pinned(), "a wobble gave the circles places");
    assert_eq!(app.nav.undo_stack.newest_id(), steps, "a wobble made an undo step");
    assert_eq!(app.nav.playground_screen.cursor, 1, "the click did not pick the circle");
    assert_eq!(app.nav.playground.on(phosphor_core::mixer::playground::PlayerId::A), None, "a click on a name launched");
}

/// `v` and the keys carry a circle exactly as the pointer does: the same
/// place, one undo step, the same grid back; Esc puts it back unmoved, and
/// the carry says so in its mode tag.
#[test]
fn the_keys_carry_a_circle_as_the_pointer_does() {
    let (mut keys, mut hand) = (canvas(3, BIG), canvas(3, BIG));
    let r = ring(&hand, 0);
    let grab = handle(&hand, 0);
    drag(&mut hand, grab, (grab.0 + r.width + 2, grab.1 + r.height + 1), BIG);
    press(&mut keys, KeyCode::Char('v'));
    frame_at(&mut keys, BIG.0, BIG.1);
    assert!(screen(&keys, BIG.0, BIG.1).contains("-- MOVE --"));
    // A circle's room is eight units across and four down.
    for _ in 0..2 {
        press(&mut keys, KeyCode::Char('L'));
    }
    press(&mut keys, KeyCode::Char('J'));
    press(&mut keys, KeyCode::Enter);
    assert!(keys.nav.playground_screen.held.is_none());
    assert_eq!(places(&keys), places(&hand), "the keys and the pointer put it in different places");
    press(&mut keys, KeyCode::Char('u'));
    assert!(!keys.nav.playground.pinned(), "the carry by keys was more than one step");

    // Esc puts it back as it was.
    press(&mut keys, KeyCode::Char('v'));
    press(&mut keys, KeyCode::Char('l'));
    press(&mut keys, KeyCode::Char('j'));
    press(&mut keys, KeyCode::Esc);
    assert!(!keys.nav.playground.pinned(), "Esc kept the carry");
    assert!(keys.nav.playground_screen.open, "Esc on a carry left the playground");
    // And Esc mid-drag puts a carried circle back too.
    let at = handle(&hand, 1);
    mouse(&mut hand, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
    mouse(&mut hand, MouseEventKind::Drag(MouseButton::Left), (at.0 + 4, at.1), KeyModifiers::NONE);
    let carried = places(&hand);
    assert!(matches!(hand.nav.playground_screen.held.as_ref().map(|h| &h.what), Some(Holding::Move)));
    press(&mut hand, KeyCode::Esc);
    assert_ne!(places(&hand), carried, "Esc mid-drag kept the move");
    assert!(hand.nav.playground_screen.held.is_none());
}

/// A circle let go on another is moved off it, to the place the empty ring
/// showed while it was carried.
#[test]
fn a_circle_dropped_on_another_moves_off_it() {
    let mut app = canvas(3, BIG);
    let b = ring(&app, 1);
    let grab = handle(&app, 0);
    let onto = (b.x + 4, grab.1);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), grab, KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), onto, KeyModifiers::NONE);
    let shown = app.nav.playground.landing(0).unwrap();
    assert_ne!(Some(shown), app.nav.playground.slots[0].at, "on another circle, it showed it would land there");
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), onto, KeyModifiers::NONE);
    frame_at(&mut app, BIG.0, BIG.1);
    assert_eq!(app.nav.playground.slots[0].at, Some(shown), "it landed elsewhere than it showed");
    let (now, other) = (ring(&app, 0), ring(&app, 1));
    assert!(now.intersection(other).is_empty(), "it was left on the other circle");
    assert!(app.live_status().unwrap_or_default().contains("moved off"));
}

/// Link 0 → 1 → 2 → 0 by `L`: a wire from each circle's port to an
/// arrowhead on the next one's left, the last one going round under the
/// circles and back into the first; deck A's link drawn heavy once it
/// plays. Each wire is a click on its link.
#[test]
fn wires_run_between_the_right_circles_and_a_set_that_goes_round_goes_round() {
    let mut app = canvas(3, BIG);
    let link = |app: &mut App, from: usize, to: usize| {
        app.nav.playground_screen.cursor = from;
        press(app, KeyCode::Char('L'));
        app.nav.playground_screen.cursor = to;
        press(app, KeyCode::Enter);
    };
    link(&mut app, 0, 1);
    link(&mut app, 1, 2);
    link(&mut app, 2, 0);
    frame_at(&mut app, BIG.0, BIG.1);
    let text: Vec<Vec<char>> = screen(&app, BIG.0, BIG.1).lines().map(|l| l.chars().collect()).collect();
    let at = |(x, y): (u16, u16)| text[usize::from(y)][usize::from(x)];
    let rings: Vec<Rect> = (0..3).map(|i| ring(&app, i)).collect();
    let mid = rings[0].height / 2;
    for (from, to) in [(0, 1), (1, 2), (2, 0)] {
        assert_eq!(at((rings[to].x - 1, rings[to].y + mid)), '\u{25B8}', "no arrowhead into circle {to}");
        assert_eq!(at((rings[from].right(), rings[from].y + mid)), '\u{25CF}', "no lit port on circle {from}");
    }
    // The wire back goes right of the last circle, down under the row,
    // along, and up into the first.
    let lane = rings[2].y + rings[2].height + 1;
    assert_eq!(at((rings[2].right() + 1, lane)), '\u{256F}', "the wire back does not turn under the last circle");
    assert_eq!(at((rings[0].x - 1, lane)), '\u{2570}', "the wire back does not turn up into the first");
    assert_eq!(at((rings[1].x + 2, lane)), '\u{2500}', "the wire back does not run under the circles");
    // A click on a wire holds its link.
    let wire = (rings[1].x - 1, rings[1].y + mid);
    assert!(matches!(app.mouse.hits.at(wire.0, wire.1), Some((_, Target::Playground(Spot::Link(0))))));
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), wire, KeyModifiers::NONE);
    assert_eq!(app.nav.playground_screen.held.as_ref().map(|h| (h.index, h.what.clone())), Some((0, Holding::Link)));
    press(&mut app, KeyCode::Esc);
    // Deck A playing circle 0: its wire into 1 in heavy line.
    app.nav.playground_screen.cursor = 0;
    press(&mut app, KeyCode::Enter);
    frame_at(&mut app, BIG.0, BIG.1);
    let text: Vec<Vec<char>> = screen(&app, BIG.0, BIG.1).lines().map(|l| l.chars().collect()).collect();
    let rings: Vec<Rect> = (0..3).map(|i| ring(&app, i)).collect();
    let gap = (rings[0].right() + 1..rings[1].x - 1).map(|x| text[usize::from(rings[0].y + mid)][usize::from(x)]);
    assert!(gap.clone().all(|c| c == '\u{2501}'), "deck A's link is not heavy: {:?}", gap.collect::<String>());
}

/// A wire drawn from a circle's port to another circle links them as `L`
/// and Enter do, one undo step; let go on empty canvas, nothing is linked.
#[test]
fn a_wire_drawn_from_a_port_links_as_l_does() {
    let (mut keys, mut hand) = (canvas(3, BIG), canvas(3, BIG));
    press(&mut keys, KeyCode::Char('L'));
    keys.nav.playground_screen.cursor = 2;
    press(&mut keys, KeyCode::Enter);
    let port = hand.mouse.hits.find(Target::Playground(Spot::Port(0))).unwrap();
    let into = ring(&hand, 2);
    let from = (port.x, port.y + 1);
    mouse(&mut hand, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
    mouse(&mut hand, MouseEventKind::Drag(MouseButton::Left), (into.x + 3, from.1), KeyModifiers::NONE);
    frame_at(&mut hand, BIG.0, BIG.1);
    assert!(screen(&hand, BIG.0, BIG.1).contains("-- LINK --"), "a wire being drawn has no mode tag");
    mouse(&mut hand, MouseEventKind::Drag(MouseButton::Left), (into.x + 3, into.y + 2), KeyModifiers::NONE);
    mouse(&mut hand, MouseEventKind::Up(MouseButton::Left), (into.x + 3, into.y + 2), KeyModifiers::NONE);
    let links = |app: &App| app.nav.playground.slots.iter().map(|s| s.link).collect::<Vec<_>>();
    assert!(links(&keys)[0].is_some());
    assert_eq!(links(&hand), links(&keys), "the wire and L linked differently");
    assert!(hand.nav.playground_screen.wiring.is_none());
    press(&mut hand, KeyCode::Char('u'));
    assert!(links(&hand).iter().all(Option::is_none), "the wire was more than one step");
    // Let go on the empty canvas: nothing.
    frame_at(&mut hand, BIG.0, BIG.1);
    let empty = (port.x + 1, BIG.1 - 8);
    mouse(&mut hand, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
    mouse(&mut hand, MouseEventKind::Drag(MouseButton::Left), empty, KeyModifiers::NONE);
    mouse(&mut hand, MouseEventKind::Up(MouseButton::Left), empty, KeyModifiers::NONE);
    assert!(links(&hand).iter().all(Option::is_none), "a wire let go on nothing linked");
    assert!(hand.live_status().unwrap_or_default().contains("no link made"));
}

/// The places go into the song and come back; a song whose circles were
/// never moved writes none, opens in the grid, and draws its circles where
/// the grid always drew them.
#[test]
fn a_session_keeps_the_places_and_an_old_one_keeps_its_grid() {
    let dir = std::env::temp_dir().join(format!("phosphor-playground-canvas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("canvas.phos");
    let mut app = canvas(3, BIG);
    assert!(app.do_save(path.to_str().unwrap()));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("\"at\""), "a grid never moved wrote places");
    let grid: Vec<Rect> = (0..3).map(|i| ring(&app, i)).collect();
    let mut back = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    back.do_load(path.to_str().unwrap());
    back.nav.playground_screen.show();
    frame_at(&mut back, BIG.0, BIG.1);
    assert!(!back.nav.playground.pinned());
    assert_eq!((0..3).map(|i| ring(&back, i)).collect::<Vec<_>>(), grid, "an old song's circles moved");
    // Where the old grid put them, to the cell: centred, a circle's room apart.
    let gap = grid[1].x - grid[0].x;
    assert_eq!(gap, grid[0].width + 2);

    let (r, at) = (grid[2], handle(&app, 2));
    drag(&mut app, at, (at.0, at.1 + r.height + 1), BIG);
    assert!(app.nav.playground.pinned(), "the drag moved nothing");
    assert!(app.do_save(path.to_str().unwrap()));
    let mut back = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    back.do_load(path.to_str().unwrap());
    assert_eq!(places(&back), places(&app), "the places did not come back");
    std::fs::remove_dir_all(&dir).ok();
}

/// At the smallest screen and a large one, a canvas of circles with a
/// chain draws without a cut ring, and a canvas larger than the screen
/// scrolls with the wheel — across with Shift — and says what it hides.
#[test]
fn the_canvas_draws_at_every_size_and_scrolls() {
    for size in [SMALL, BIG] {
        let mut app = canvas(12, size);
        app.nav.playground_screen.cursor = 0;
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Enter);
        frame_at(&mut app, size.0, size.1);
        let text = screen(&app, size.0, size.1);
        assert!(text.contains('\u{25B8}'), "{size:?}: no wire drawn:\n{text}");
        // Carry the first circle far down and right: past the screen.
        app.nav.playground_screen.cursor = 0;
        press(&mut app, KeyCode::Char('v'));
        for _ in 0..10 {
            press(&mut app, KeyCode::Char('J'));
            press(&mut app, KeyCode::Char('L'));
        }
        press(&mut app, KeyCode::Enter);
        frame_at(&mut app, size.0, size.1);
        assert!(
            app.mouse.hits.find(Target::Playground(Spot::Circle(0))).is_some(),
            "{size:?}: the carried circle went off the screen: {:?} {:?}",
            app.nav.playground.slots[0].at,
            app.nav.playground_screen.view
        );
        // Back to the top left: the far one hidden, and said.
        app.nav.playground_screen.view.pan = phosphor_app::playground::canvas::Place::default();
        app.nav.playground_screen.cursor = 1;
        frame_at(&mut app, size.0, size.1);
        let text = screen(&app, size.0, size.1);
        assert!(text.contains("more"), "{size:?}: the hidden circle is not counted:\n{text}");
        let pan = app.nav.playground_screen.view.pan;
        let canvas = app.mouse.hits.find(Target::Playground(Spot::Canvas)).unwrap();
        let empty = (canvas.right() - 2, canvas.y + 1);
        mouse(&mut app, MouseEventKind::ScrollDown, empty, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::ScrollDown, empty, KeyModifiers::SHIFT);
        frame_at(&mut app, size.0, size.1);
        let now = app.nav.playground_screen.view.pan;
        assert!(now.y > pan.y && now.x > pan.x, "{size:?}: the wheel did not scroll the canvas: {pan:?} to {now:?}");
    }
}

/// A wire reads as leaving its circle: level ports join straight, others
/// turn once in the column just past the source's port — never in the
/// port column of the circle before the target. A wire going back takes
/// the nearest row clear of circles, over or under, and comes in down
/// the arrow's own column.
#[test]
fn wires_turn_by_their_source_and_go_back_along_clear_rows() {
    use crate::ui::playground::wires::route;
    let room = Rect::new(0, 0, 100, 40);
    let ring = (6, 3);
    let all_open = |_: i32, _: i32, _: i32| true;
    // Level: straight across.
    let level = route((10, 10), (30, 10), ring, room, all_open);
    assert_eq!(level.points(), &[(16, 11), (29, 11)]);
    // A row down: the turn at the source's port + 1, not at the target's
    // left neighbour's port (to.x - 2).
    let down = route((10, 10), (40, 14), ring, room, all_open);
    assert_eq!(down.points(), &[(16, 11), (17, 11), (17, 15), (39, 15)]);
    // Back, with the row under blocked: the lane goes over instead.
    let under_blocked = |y: i32, _: i32, _: i32| y != 14;
    let back = route((40, 10), (10, 10), ring, room, under_blocked);
    assert_eq!(back.points(), &[(46, 11), (47, 11), (47, 9), (9, 9), (9, 11)]);
    // Nothing blocked: under the circles' names.
    let back = route((40, 10), (10, 10), ring, room, all_open);
    assert_eq!(back.points()[2], (47, 14));
}
