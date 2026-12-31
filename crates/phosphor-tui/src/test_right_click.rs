//! The right-click menu, as reliable as a right-click anywhere else: fed
//! through the real event loop (`App::drain_input`, a frame drawn after
//! each pass, as the main loop draws one), the way a terminal sends it —
//! the press and the release waiting together, or arriving a frame apart,
//! or with the hand drifting a cell while the button is down. Every cell
//! of a clip from one cell wide to twenty, of an empty lane, of a track's
//! header and of the bar numbers opens its menu and the menu stays up; a
//! right-click elsewhere moves it; on a Mac a Ctrl+click is a right-click.

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use phosphor_app::state::context_menu::{MenuAction, Scope};
use phosphor_app::state::TrackElement;
use phosphor_core::transport::Transport;

use crate::state::Clip;
use crate::test_clip_editing::{beats, Lanes, BIG, SMALL};
use crate::ui::hit::Target;

const BAR: i64 = 4 * Transport::PPQ;

fn mouse(kind: MouseEventKind, (column, row): (u16, u16), modifiers: KeyModifiers) -> Event {
    Event::Mouse(MouseEvent { kind, column, row, modifiers })
}

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent { code, modifiers: KeyModifiers::NONE, kind: KeyEventKind::Press, state: KeyEventState::NONE })
}

/// `events` all waiting at once, taken as the main loop takes them: pass
/// after pass until none are left, a frame drawn after each.
fn arrive(lanes: &mut Lanes, events: Vec<Event>) {
    let mut waiting = events.into_iter();
    let size = lanes.size;
    loop {
        let handled = lanes.app.drain_input(size, || waiting.next());
        lanes.frame();
        if handled == 0 && lanes.app.mouse.waiting.is_none() {
            break;
        }
    }
}

/// How a hand and a terminal send a right-click.
#[derive(Debug, Clone, Copy)]
enum How {
    /// Press and release in one read, as a quick tap does.
    Together,
    /// Each in a read of its own, a frame or more apart.
    Apart,
    /// The button held while the pointer drifts a cell, let go there.
    Drifting,
}

const HOWS: [How; 3] = [How::Together, How::Apart, How::Drifting];

fn right_click_with(lanes: &mut Lanes, at: (u16, u16), how: How, modifiers: KeyModifiers) {
    let down = mouse(MouseEventKind::Down(MouseButton::Right), at, modifiers);
    let up_at = match how {
        How::Drifting => (if at.0 + 1 < lanes.size.0 { at.0 + 1 } else { at.0 - 1 }, at.1),
        _ => at,
    };
    let up = mouse(MouseEventKind::Up(MouseButton::Right), up_at, modifiers);
    match how {
        How::Together => arrive(lanes, vec![down, up]),
        How::Apart => {
            arrive(lanes, vec![down]);
            arrive(lanes, vec![up]);
        }
        How::Drifting => {
            arrive(lanes, vec![down]);
            arrive(lanes, vec![mouse(MouseEventKind::Drag(MouseButton::Right), up_at, modifiers)]);
            arrive(lanes, vec![up]);
        }
    }
}

fn right_click(lanes: &mut Lanes, at: (u16, u16), how: How) {
    right_click_with(lanes, at, how, KeyModifiers::NONE);
}

/// The menu that is up: its scope and title, after a pass more with
/// nothing waiting, so a menu that opened and closed again is not taken
/// for one up.
fn menu_up(lanes: &mut Lanes) -> Option<(Scope, String)> {
    arrive(lanes, Vec::new());
    lanes.app.nav.context_menu.as_ref().map(|m| (m.scope, m.title.clone()))
}

/// A cell off the menu that is up: its cover there, the song under it.
fn off_menu(lanes: &Lanes) -> (u16, u16) {
    let (w, h) = lanes.size;
    (0..h).flat_map(|y| (0..w).map(move |x| (x, y)))
        .find(|&(x, y)| lanes.app.mouse.hits.at(x, y).is_some_and(|(_, t)| t == Target::Dismiss))
        .expect("no cell off the menu")
}

fn close(lanes: &mut Lanes) {
    arrive(lanes, vec![key(KeyCode::Esc)]);
    assert!(lanes.app.nav.context_menu.is_none(), "Esc left the menu up");
}

/// The menu a right-click on `target` should open.
fn scope_for(lanes: &Lanes, target: Target, x: u16) -> Option<Scope> {
    match target {
        Target::Track(_, TrackElement::Clip(_)) | Target::ClipEdge(..) => Some(Scope::Clip),
        Target::Track(..) => Some(if lanes.app.lane_tick_within(x).is_some() { Scope::Lane } else { Scope::Track }),
        Target::Ruler | Target::Brace(_) | Target::Section(_) => Some(Scope::Ruler),
        _ => None,
    }
}

/// Clips from one cell wide to twenty: every cell of each — its number,
/// its body, its handles, the floor under it — opens its menu, by every
/// way a right-click arrives, on the largest screen and the smallest.
#[test]
fn every_cell_of_a_clip_one_to_twenty_wide_opens_its_menu() {
    for size in [BIG, SMALL] {
        for width in 1..=20u16 {
            let mut lanes = Lanes::new(size);
            let a = lanes.a;
            let x0 = lanes.column(BAR);
            let per = lanes.tick_at(x0 + 1) - lanes.tick_at(x0);
            let start = lanes.tick_at(x0);
            lanes.lay(a, Clip::of_notes(start, per * i64::from(width), Vec::new()));
            let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).expect("the clip is not drawn");
            assert_eq!(rect.width, width, "{size:?}: a clip of {width} cells drawn {} wide", rect.width);
            for y in rect.y..rect.bottom() {
                for x in rect.x..rect.right() {
                    // Every way on the largest screen; on the smallest the
                    // ways take turns cell by cell, so the test stays quick.
                    let turn = usize::from(x + y) % HOWS.len();
                    let hows = if size == BIG { &HOWS[..] } else { &HOWS[turn..=turn] };
                    for &how in hows {
                        let at = format!("{size:?} width {width} cell {x},{y} {how:?}");
                        right_click(&mut lanes, (x, y), how);
                        let (scope, title) = menu_up(&mut lanes).unwrap_or_else(|| panic!("{at}: no menu"));
                        assert_eq!((scope, title.as_str()), (Scope::Clip, "clip 1"), "{at}");
                        close(&mut lanes);
                    }
                }
            }
        }
    }
}

/// Every cell of a track's row — its header, every switch in it, its
/// empty lane — and every cell of the bar numbers opens the menu of what
/// it is, by every way a right-click arrives.
#[test]
fn every_cell_of_a_track_row_and_the_bar_numbers_opens_its_menu() {
    for size in [BIG, SMALL] {
        let mut lanes = Lanes::new(size);
        let a = lanes.a;
        lanes.lay(a, beats(2 * BAR, 1, 60));
        let row = lanes.app.mouse.hits.tallest(Target::Track(a, TrackElement::Label)).unwrap();
        let ruler = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
        let mut cells: Vec<(u16, u16)> = (row.y..row.bottom()).flat_map(|y| (0..size.0).map(move |x| (x, y))).collect();
        cells.extend((ruler.x..ruler.right()).map(|x| (x, ruler.y)));
        let mut opened = 0;
        for (i, (x, y)) in cells.into_iter().enumerate() {
            // The ways a right-click arrives take turns, cell by cell.
            let how = HOWS[i % HOWS.len()];
            // What the frame shows there now: a menu before it, or the
            // cursor moved by one, changes how the row is drawn.
            let Some((_, target)) = lanes.app.mouse.hits.at(x, y) else { continue };
            let Some(want) = scope_for(&lanes, target, x) else { continue };
            let at = format!("{size:?} cell {x},{y} {target:?} {how:?}");
            right_click(&mut lanes, (x, y), how);
            let (scope, _) = menu_up(&mut lanes).unwrap_or_else(|| panic!("{at}: no menu"));
            assert_eq!(scope, want, "{at}");
            close(&mut lanes);
            opened += 1;
        }
        assert!(opened > usize::from(size.0), "{size:?}: only {opened} cells were tried");
    }
}

/// With the menu up, a right-click on another clip, a lane, a header or
/// the bar numbers moves the menu there — the menu of what it landed on —
/// as every desktop does; on the menu itself it stays; on a place with no
/// menu it goes. Never two right-clicks for one menu.
#[test]
fn a_right_click_with_the_menu_up_moves_it() {
    for how in HOWS {
        let mut lanes = Lanes::new(BIG);
        let (a, b) = (lanes.a, lanes.b);
        lanes.lay(a, beats(0, 1, 60));
        lanes.lay(a, beats(4 * BAR, 1, 60));
        let first = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
        let second = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(1))).unwrap();
        right_click(&mut lanes, (first.x + 1, first.y), how);
        assert_eq!(menu_up(&mut lanes), Some((Scope::Clip, "clip 1".into())), "{how:?}");
        right_click(&mut lanes, (second.x + 1, second.y), how);
        assert_eq!(menu_up(&mut lanes), Some((Scope::Clip, "clip 2".into())), "{how:?}: the menu did not move to clip 2");
        assert_eq!(lanes.app.nav.cursor_clip(), Some((a, 1)), "{how:?}: clip 2 was not selected");
        // Onto the empty lane of the other track, then its header.
        let lane = (lanes.column(10 * BAR), lanes.row(b));
        right_click(&mut lanes, lane, how);
        assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(Scope::Lane), "{how:?}");
        let header = (1, lanes.row(b));
        right_click(&mut lanes, header, how);
        assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(Scope::Track), "{how:?}");
        // Onto the bar numbers.
        let ruler = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
        let bar = (lanes.column(6 * BAR + BAR / 2), ruler.y);
        right_click(&mut lanes, bar, how);
        assert_eq!(menu_up(&mut lanes), Some((Scope::Ruler, "bar 7".into())), "{how:?}");
        // On the menu itself: it stays.
        let line = lanes.app.mouse.hits.find(Target::ContextRow(0)).unwrap();
        right_click(&mut lanes, (line.x + 1, line.y), how);
        assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(Scope::Ruler), "{how:?}: a right-click on the menu closed it");
        // Where nothing has a menu — the transport along the top: it goes,
        // and nothing else happens.
        let steps = lanes.steps();
        right_click(&mut lanes, (40, 0), how);
        assert_eq!(menu_up(&mut lanes), None, "{how:?}");
        assert_eq!(lanes.steps(), steps);
        // And the next right-click opens one again.
        right_click(&mut lanes, (first.x + 1, first.y), how);
        assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(Scope::Clip), "{how:?}: no menu after one closed");
    }
}

/// After the menu is put away — by Esc, by a click off it, by running an
/// item — the very next right-click opens one.
#[test]
fn the_next_right_click_after_a_menu_opens_one() {
    let mut lanes = Lanes::new(SMALL);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    let clip = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
    let at = (clip.x + 1, clip.y);
    for how in HOWS {
        right_click(&mut lanes, at, how);
        close(&mut lanes);
        right_click(&mut lanes, at, how);
        assert!(menu_up(&mut lanes).is_some(), "{how:?}: after Esc");
        // A click off it, where its cover lies over the song.
        let off = off_menu(&lanes);
        arrive(&mut lanes, vec![
            mouse(MouseEventKind::Down(MouseButton::Left), off, KeyModifiers::NONE),
            mouse(MouseEventKind::Up(MouseButton::Left), off, KeyModifiers::NONE),
        ]);
        assert!(lanes.app.nav.context_menu.is_none(), "{how:?}: a click off it left it up");
        right_click(&mut lanes, at, how);
        assert!(menu_up(&mut lanes).is_some(), "{how:?}: after a click off it");
        // An item run: snap, which changes nothing but the setting.
        let snap = lanes.app.nav.clip_snap;
        arrive(&mut lanes, vec![Event::Key(KeyEvent::new(KeyCode::Char('#'), KeyModifiers::NONE))]);
        assert_ne!(lanes.app.nav.clip_snap, snap, "{how:?}: # in the menu did nothing");
        right_click(&mut lanes, at, how);
        assert!(menu_up(&mut lanes).is_some(), "{how:?}: after an item ran");
        close(&mut lanes);
    }
}

/// A right-click that arrives with a key or the wheel ahead of it in the
/// same read lands on the frame that shows what they did — the hit map is
/// never a frame behind the screen.
#[test]
fn a_right_click_behind_a_scroll_lands_on_what_the_scroll_shows() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    let row = lanes.row(a);
    let x = lanes.column(BAR / 2);
    // `]` moves the lanes' window along the song; the press after it in
    // the same read is about what is there after.
    arrive(&mut lanes, vec![
        key(KeyCode::Char(']')),
        key(KeyCode::Char(']')),
        key(KeyCode::Char(']')),
        mouse(MouseEventKind::Down(MouseButton::Right), (x, row), KeyModifiers::NONE),
        mouse(MouseEventKind::Up(MouseButton::Right), (x, row), KeyModifiers::NONE),
    ]);
    assert!(lanes.app.nav.timeline.first_bar > 0, "the keys did not move the lanes");
    let menu = lanes.app.nav.context_menu.as_ref().expect("no menu");
    assert_eq!(menu.scope, Scope::Lane, "the press landed on the clip the keys had scrolled away");
}

/// On a Mac a Ctrl+click is the right-click: on a header at once, on a
/// clip or a lane when the button comes up where it went down — so a
/// Ctrl+drag still copies a clip — and Shift+click adds a clip to the
/// selection instead. Elsewhere Ctrl+click adds, as it always has.
#[test]
fn a_ctrl_click_is_the_macs_right_click() {
    let ctrl = KeyModifiers::CONTROL;
    let click = |lanes: &mut Lanes, at: (u16, u16), modifiers: KeyModifiers, together: bool| {
        let down = mouse(MouseEventKind::Down(MouseButton::Left), at, modifiers);
        let up = mouse(MouseEventKind::Up(MouseButton::Left), at, modifiers);
        if together {
            arrive(lanes, vec![down, up]);
        } else {
            arrive(lanes, vec![down]);
            arrive(lanes, vec![up]);
        }
    };
    for together in [true, false] {
        let mut lanes = Lanes::new(BIG);
        let a = lanes.a;
        lanes.lay(a, beats(0, 1, 60));
        lanes.lay(a, beats(4 * BAR, 1, 60));
        let first = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
        let second = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(1))).unwrap();
        click(&mut lanes, (first.x + 1, first.y), KeyModifiers::NONE, together);
        click(&mut lanes, (second.x + 1, second.y), ctrl, together);
        if cfg!(target_os = "macos") {
            assert_eq!(menu_up(&mut lanes), Some((Scope::Clip, "clip 2".into())), "a Ctrl+click on a clip opened no menu");
            assert_eq!(lanes.app.nav.selected_clips(), vec![(a, 1)], "the menu's clip is not selected alone");
            close(&mut lanes);
            // On the header, at once; on the bar numbers too.
            let header = (1, lanes.row(a));
            click(&mut lanes, header, ctrl, together);
            assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(Scope::Track));
            let ruler = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
            // With the menu up, a Ctrl+click moves it, as a right-click does.
            click(&mut lanes, (ruler.x + 3, ruler.y), ctrl, together);
            assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(Scope::Ruler));
            close(&mut lanes);
            // Shift+click adds and takes away: clip 2 clicked, then clip
            // 1 added beside it.
            click(&mut lanes, (second.x + 1, second.y), KeyModifiers::NONE, together);
            click(&mut lanes, (first.x + 1, first.y), KeyModifiers::SHIFT, together);
            let mut picked = lanes.app.nav.selected_clips();
            picked.sort_unstable();
            assert_eq!(picked, vec![(a, 0), (a, 1)], "Shift+click did not add the clip");
            // Option+click, for a terminal that keeps Shift: takes it away.
            click(&mut lanes, (second.x + 1, second.y), KeyModifiers::ALT, together);
            assert_eq!(lanes.app.nav.selected_clips(), vec![(a, 0)], "Option+click did not take the clip away");
            // A Ctrl+click whose hand wobbles a cell along the row is
            // still the menu: no copy a column over, no song changed.
            let (clips, steps) = (lanes.app.nav.tracks[a].clips.len(), lanes.steps());
            let at = (second.x + 2, second.y);
            arrive(&mut lanes, vec![
                mouse(MouseEventKind::Down(MouseButton::Left), at, ctrl),
                mouse(MouseEventKind::Drag(MouseButton::Left), (at.0 + 1, at.1), ctrl),
                mouse(MouseEventKind::Up(MouseButton::Left), (at.0 + 1, at.1), ctrl),
            ]);
            assert_eq!(menu_up(&mut lanes), Some((Scope::Clip, "clip 2".into())), "a wobbled Ctrl+click opened no menu");
            assert_eq!((lanes.app.nav.tracks[a].clips.len(), lanes.steps()), (clips, steps), "a wobble laid a copy");
            close(&mut lanes);
            // On an empty lane too: no box of one column, the lane's menu.
            let lane = (lanes.column(10 * BAR), lanes.row(a));
            arrive(&mut lanes, vec![
                mouse(MouseEventKind::Down(MouseButton::Left), lane, ctrl),
                mouse(MouseEventKind::Drag(MouseButton::Left), (lane.0 - 1, lane.1), ctrl),
                mouse(MouseEventKind::Up(MouseButton::Left), (lane.0 - 1, lane.1), ctrl),
            ]);
            assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(Scope::Lane), "a wobbled Ctrl+click on a lane opened no menu");
            close(&mut lanes);
            click(&mut lanes, (first.x + 1, first.y), KeyModifiers::NONE, together);
            click(&mut lanes, (second.x + 1, second.y), KeyModifiers::SHIFT, together);
        } else {
            assert_eq!(menu_up(&mut lanes), None, "a Ctrl+click opened a menu off a Mac");
            let mut picked = lanes.app.nav.selected_clips();
            picked.sort_unstable();
            assert_eq!(picked, vec![(a, 0), (a, 1)], "Ctrl+click did not add the clip");
        }
        // A Ctrl+drag is a copy everywhere, and opens no menu.
        lanes.frame();
        let from = (first.x + 1, first.y);
        let to = (lanes.column(9 * BAR) + 1, first.y);
        let mut drag = vec![mouse(MouseEventKind::Down(MouseButton::Left), from, ctrl)];
        drag.extend((from.0 + 1..=to.0).map(|x| mouse(MouseEventKind::Drag(MouseButton::Left), (x, from.1), ctrl)));
        drag.push(mouse(MouseEventKind::Up(MouseButton::Left), to, ctrl));
        let clips = lanes.app.nav.tracks[a].clips.len();
        arrive(&mut lanes, drag);
        assert_eq!(menu_up(&mut lanes), None, "a Ctrl+drag opened the menu");
        assert!(lanes.app.nav.tracks[a].clips.len() > clips, "a Ctrl+drag did not copy");
    }
}

/// Where nothing has a menu, a right-click says so on the bar — never
/// silence, never a menu flashing up and away — and the editors keep
/// their right button: a note is deleted, with no word.
#[test]
fn a_right_click_where_no_menu_is_says_so() {
    let mut lanes = Lanes::new(BIG);
    right_click(&mut lanes, (40, 0), How::Together);
    assert!(menu_up(&mut lanes).is_none());
    assert!(lanes.status().starts_with("no menu here"), "{:?}", lanes.status());
    // Whole beside the mode tag on the smallest screen.
    assert!(lanes.status().chars().count() <= 44, "{:?}", lanes.status());
}

/// The bytes a terminal sends, as they arrive: `report`s for `cb` at
/// `at`, pressed then let go, with what iTerm2 (and tmux, which passes on
/// the mode Phosphor asks for) sends around them while reporting every
/// move — the pointer arriving (`35`, no button) and, for the right
/// button, a cell's wobble while it is down (`34`).
fn terminal_click(lanes: &mut Lanes, cb: u16, at: (u16, u16), how: How) {
    use crate::test_sgr::{report, sgr};
    let near = (if at.0 + 1 < lanes.size.0 { at.0 + 1 } else { at.0 - 1 }, at.1);
    let arriving = sgr(&report(35, at, false));
    let (down, up) = (sgr(&report(cb, at, false)), sgr(&report(cb, at, true)));
    match how {
        How::Together => arrive(lanes, vec![arriving, down, up]),
        How::Apart => {
            arrive(lanes, vec![arriving]);
            arrive(lanes, vec![down]);
            arrive(lanes, vec![up]);
        }
        How::Drifting => {
            arrive(lanes, vec![arriving, down]);
            arrive(lanes, vec![sgr(&report(cb | 32, near, false))]);
            arrive(lanes, vec![sgr(&report(cb, near, true))]);
        }
    }
}

/// A right-click as the terminal's bytes say it — `ESC [ < 2 ; x ; y M`
/// pressed, `m` let go; 2 is the right button, 1 the middle — opens the
/// menu on a clip, a lane, a header and the bar numbers, however the
/// press and the release arrive. A trackpad's two-finger click is the
/// same bytes: macOS makes it a right button before any terminal sees
/// it. The middle button's bytes open nothing and change nothing.
#[test]
fn a_right_clicks_bytes_open_the_menu() {
    for size in [BIG, SMALL] {
        let mut lanes = Lanes::new(size);
        let a = lanes.a;
        lanes.lay(a, beats(0, 1, 60));
        let clip = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
        let ruler = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
        let places = [
            ((clip.x + 1, clip.y), Scope::Clip),
            ((lanes.column(3 * BAR), lanes.row(a)), Scope::Lane),
            ((1, lanes.row(a)), Scope::Track),
            ((lanes.column(2 * BAR + BAR / 2), ruler.y), Scope::Ruler),
        ];
        for (at, scope) in places {
            for how in HOWS {
                terminal_click(&mut lanes, 2, at, how);
                assert_eq!(menu_up(&mut lanes).map(|m| m.0), Some(scope), "{size:?} {at:?} {how:?}");
                close(&mut lanes);
            }
            let steps = lanes.steps();
            terminal_click(&mut lanes, 1, at, How::Together);
            assert_eq!(menu_up(&mut lanes), None, "{size:?} {at:?}: the middle button opened a menu");
            assert_eq!(lanes.steps(), steps, "{size:?} {at:?}: the middle button changed the song");
        }
    }
}

/// A Ctrl+click as iTerm2 sends it once its "^-Click reported to apps" is
/// ticked — the left button with Ctrl's 16, `ESC [ < 16 ; x ; y M` — is
/// the right-click on a Mac, on a clip and a header alike.
#[test]
fn a_ctrl_clicks_bytes_are_the_macs_right_click() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    lanes.lay(a, beats(0, 1, 60));
    let clip = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
    for (at, scope) in [((clip.x + 1, clip.y), Scope::Clip), ((1, lanes.row(a)), Scope::Track)] {
        for how in [How::Together, How::Apart] {
            terminal_click(&mut lanes, 16, at, how);
            let up = menu_up(&mut lanes).map(|m| m.0);
            if cfg!(target_os = "macos") {
                assert_eq!(up, Some(scope), "{at:?} {how:?}: a Ctrl+click opened no menu");
                close(&mut lanes);
            } else {
                assert_eq!(up, None, "{at:?} {how:?}: a Ctrl+click opened a menu off a Mac");
            }
        }
    }
}

/// In a terminal that keeps its right-clicks (iTerm2 as it comes), the
/// run's first click says where the setting is and that `?` opens the
/// menu — once. The menu opened with `?`, or a right-click that arrives
/// after all, says it is known, and nothing more is said.
#[test]
fn a_terminal_that_keeps_right_clicks_is_named_once() {
    use phosphor_app::right_click::{ITERM_WORDS, ITERM_WORDS_SHORT};
    for size in [BIG, SMALL] {
        let mut lanes = Lanes::new(size);
        let a = lanes.a;
        lanes.lay(a, beats(0, 1, 60));
        let clip = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(0))).unwrap();
        let at = (clip.x + 1, clip.y);
        lanes.app.mouse.right_click_tip = true;
        terminal_click(&mut lanes, 0, at, How::Together);
        let words = if size == BIG { ITERM_WORDS } else { ITERM_WORDS_SHORT };
        assert_eq!(lanes.status(), words, "{size:?}");
        assert!(!lanes.app.mouse.right_click_tip, "{size:?}: said and still waiting to be said");
        // The menu opened with `?` puts the words away for the run.
        lanes.app.mouse.right_click_tip = true;
        arrive(&mut lanes, vec![key(KeyCode::Char('?'))]);
        assert!(menu_up(&mut lanes).is_some(), "{size:?}: ? opened no menu");
        assert!(!lanes.app.mouse.right_click_tip, "{size:?}: ? left the words waiting");
        close(&mut lanes);
        // So does a right-click that reaches Phosphor: the setting was
        // ticked after all, and the menu is what it shows.
        lanes.app.mouse.right_click_tip = true;
        terminal_click(&mut lanes, 2, at, How::Together);
        assert!(menu_up(&mut lanes).is_some(), "{size:?}");
        assert!(!lanes.app.mouse.right_click_tip, "{size:?}: a right-click arrived and the words still wait");
        assert_ne!(lanes.status(), words, "{size:?}: a right-click that arrived was told it would not");
        close(&mut lanes);
    }
}

/// The bar numbers' items: the loop on the bar, a section starting
/// there, the song's end there — each as its keys leave the song.
#[test]
fn the_bar_numbers_menu_loops_names_and_ends_a_bar() {
    let open = |lanes: &mut Lanes, bar: i64| {
        let ruler = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
        let x = lanes.column((bar - 1) * BAR + BAR / 2);
        right_click(lanes, (x, ruler.y), How::Apart);
        assert_eq!(menu_up(lanes), Some((Scope::Ruler, format!("bar {bar}"))));
    };
    let choose = |lanes: &mut Lanes, action: MenuAction| {
        let menu = lanes.app.nav.context_menu.as_ref().unwrap();
        let line = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(action)).unwrap();
        let rect = lanes.app.mouse.hits.find(Target::ContextRow(line)).unwrap();
        arrive(lanes, vec![
            mouse(MouseEventKind::Down(MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE),
            mouse(MouseEventKind::Up(MouseButton::Left), (rect.x + 1, rect.y), KeyModifiers::NONE),
        ]);
    };
    for size in [BIG, SMALL] {
        let mut lanes = Lanes::new(size);
        open(&mut lanes, 3);
        choose(&mut lanes, MenuAction::LoopBar);
        let le = &lanes.app.nav.loop_editor;
        assert_eq!((le.start, le.end, le.enabled, le.active), (2 * BAR, 3 * BAR, true, true), "{size:?}");
        assert!(lanes.app.engine.transport.is_looping());
        arrive(&mut lanes, vec![key(KeyCode::Esc)]);
        // A section at bar 5, named as `a` on the ruler asks.
        open(&mut lanes, 5);
        choose(&mut lanes, MenuAction::AddSection);
        assert!(lanes.app.nav.input_modal.open, "{size:?}: no name asked");
        arrive(&mut lanes, vec![key(KeyCode::Enter)]);
        let sections = lanes.app.nav.tempo.sections();
        assert_eq!(sections.iter().map(|s| s.tick).collect::<Vec<_>>(), vec![4 * BAR], "{size:?}");
        arrive(&mut lanes, vec![key(KeyCode::Esc)]);
        // Where one starts, the item is dim.
        open(&mut lanes, 5);
        let menu = lanes.app.nav.context_menu.as_ref().unwrap();
        let add = (0..menu.lines().len()).find(|&i| menu.item(i) == Some(MenuAction::AddSection)).unwrap();
        assert!(menu.standing[add].dim, "{size:?}: add section is not dim where one starts");
        // The song's end at bar 9.
        open(&mut lanes, 9);
        choose(&mut lanes, MenuAction::SongEnd);
        assert!(lanes.status().contains("the song ends at bar 9"), "{size:?}: {:?}", lanes.status());
        arrive(&mut lanes, vec![key(KeyCode::Esc)]);
        // Three undo steps: the loop, the section, the end — one u each.
        assert_eq!(lanes.steps(), 3, "{size:?}");
        let end = lanes.app.nav.tempo.clone();
        arrive(&mut lanes, vec![key(KeyCode::Char('u'))]);
        assert_ne!(lanes.app.nav.tempo, end, "{size:?}: u did not take the end mark back");
        assert_eq!(lanes.app.nav.tempo.sections().len(), 1, "{size:?}: u took the section too");
        arrive(&mut lanes, vec![key(KeyCode::Char('u'))]);
        assert!(lanes.app.nav.tempo.sections().is_empty(), "{size:?}: u did not take the section back");
        arrive(&mut lanes, vec![key(KeyCode::Char('u'))]);
        let le = &lanes.app.nav.loop_editor;
        assert_ne!((le.start, le.end), (2 * BAR, 3 * BAR), "{size:?}: u did not put the brace back");
    }
}
