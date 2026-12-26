//! Several clips selected at once — by Ctrl+click, by a box drawn on the
//! lanes, by H and L — and moved, copied, duplicated and deleted together,
//! their places and rows kept, each gesture one undo step.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::TrackElement;

use crate::test_clip_drag::{drag_on, event};
use crate::test_clip_editing::{beats, Lanes, BIG, SMALL};
use crate::test_support::{press, press_shift};
use crate::ui::hit::Target;

const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

/// Track A with clips on bars 1, 3 and 5, track B with one on bar 3.
fn three_and_one(size: (u16, u16)) -> Lanes {
    let mut lanes = Lanes::new(size);
    let (a, b) = (lanes.a, lanes.b);
    for bar in [0, 2, 4] {
        lanes.lay(a, beats(bar * BAR, 1, 60));
    }
    lanes.lay(b, beats(2 * BAR, 1, 48));
    lanes
}

fn click(lanes: &mut Lanes, track: usize, clip: usize, modifiers: KeyModifiers) {
    let rect = lanes.app.mouse.hits.find(Target::Track(track, TrackElement::Clip(clip))).unwrap();
    let at = (rect.x + 1, rect.y);
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), at, modifiers);
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), at, modifiers);
    lanes.frame();
}

/// Ctrl+click adds — Shift+click on a Mac, where Ctrl+click is the
/// right-click (see `test_right_click`).
#[test]
fn ctrl_click_adds_a_clip_and_takes_it_away_again() {
    let adds = if cfg!(target_os = "macos") { KeyModifiers::SHIFT } else { KeyModifiers::CONTROL };
    let mut lanes = three_and_one(BIG);
    let (a, b) = (lanes.a, lanes.b);
    click(&mut lanes, a, 0, KeyModifiers::NONE);
    click(&mut lanes, b, 0, adds);
    assert_eq!(lanes.app.nav.selected_clips().len(), 2);
    assert!(lanes.status().starts_with("2 clips selected"), "{}", lanes.status());
    click(&mut lanes, a, 2, adds);
    assert_eq!(lanes.app.nav.selected_clips().len(), 3);
    // Again on a selected one: it leaves.
    click(&mut lanes, b, 0, adds);
    let mut sel = lanes.app.nav.selected_clips();
    sel.sort_unstable();
    assert_eq!(sel, vec![(a, 0), (a, 2)]);
    // A plain click: the clip alone.
    click(&mut lanes, a, 1, KeyModifiers::NONE);
    assert_eq!(lanes.app.nav.selected_clips(), vec![(a, 1)]);
    assert_eq!(lanes.steps(), 0, "selecting changed the song");
}

#[test]
fn a_box_drawn_on_the_lanes_selects_the_clips_it_meets() {
    for size in [BIG, SMALL] {
        let mut lanes = three_and_one(size);
        let (a, b) = (lanes.a, lanes.b);
        if size == SMALL {
            // The smallest screen shows one track: the box stays on it.
            let from = (lanes.column(BAR + BAR / 2), lanes.row(a));
            let to = (lanes.column(4 * BAR + BAR / 2), lanes.row(a));
            drag_on(&mut lanes.app, size, from, to, KeyModifiers::NONE);
            assert_eq!(lanes.app.nav.selected_clips(), vec![(a, 1), (a, 2)], "{size:?}");
            continue;
        }
        // From the empty stretch after clip 1 on A, down to B, to bar 4.
        let from = (lanes.column(BAR + BAR / 2), lanes.row(a));
        let to = (lanes.column(3 * BAR + BAR / 2), lanes.row(b));
        drag_on(&mut lanes.app, size, from, to, KeyModifiers::NONE);
        let mut sel = lanes.app.nav.selected_clips();
        sel.sort_unstable();
        assert_eq!(sel, vec![(a, 1), (b, 0)], "the box took the wrong clips");
        assert!(lanes.status().starts_with("2 clips selected"), "{}", lanes.status());
        assert!(lanes.app.mouse.grab.is_none());
        // Esc lets the selection go, and only then backs out.
        press(&mut lanes.app, KeyCode::Esc);
        assert_eq!(lanes.app.nav.selected_clips().len(), 1);
        assert!(lanes.app.nav.track_selected);
    }
}

#[test]
fn h_and_l_capitals_widen_the_selection_along_a_track() {
    let mut lanes = three_and_one(BIG);
    let a = lanes.a;
    lanes.select(a, 0);
    press_shift(&mut lanes.app, 'L');
    press_shift(&mut lanes.app, 'L');
    assert_eq!(lanes.app.nav.selected_clips(), vec![(a, 0), (a, 1), (a, 2)]);
    assert_eq!(lanes.app.nav.track_element, TrackElement::Clip(2));
    press_shift(&mut lanes.app, 'H');
    assert_eq!(lanes.app.nav.selected_clips(), vec![(a, 0), (a, 1)], "coming back did not narrow it");
    // A plain l: the cursor moves on, the selection goes.
    press(&mut lanes.app, KeyCode::Char('l'));
    assert_eq!(lanes.app.nav.selected_clips().len(), 1);
}

/// y takes them all, rows and places kept; p lays them after the clip
/// under the cursor; d lays them again straight after the last one; and
/// Space+D deletes them after one question — each one undo step.
#[test]
fn several_clips_copy_duplicate_and_delete_together() {
    let mut lanes = three_and_one(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.select(a, 1);
    lanes.app.nav.toggle_mark(b, 0);
    press(&mut lanes.app, KeyCode::Char('d'));
    assert_eq!(lanes.spans(a), vec![(0, BAR), (2 * BAR, BAR), (3 * BAR, BAR), (4 * BAR, BAR)], "the duplicate on A is wrong");
    assert_eq!(lanes.spans(b), vec![(2 * BAR, BAR), (3 * BAR, BAR)], "the duplicate on B is wrong");
    assert_eq!(lanes.status(), "2 clips duplicated");
    assert_eq!(lanes.steps(), 1);
    // The copies are the selection now.
    assert_eq!(lanes.app.nav.selected_clips().len(), 2);
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.spans(a), vec![(0, BAR), (2 * BAR, BAR), (4 * BAR, BAR)]);

    // Yanked together, pasted after clip 3 of A.
    lanes.select(a, 1);
    lanes.app.nav.toggle_mark(b, 0);
    press(&mut lanes.app, KeyCode::Char('y'));
    assert_eq!(lanes.status(), "2 clips yanked \u{b7} p lays them after");
    lanes.select(a, 2);
    press(&mut lanes.app, KeyCode::Char('p'));
    assert_eq!(lanes.spans(a).last(), Some(&(5 * BAR, BAR)));
    assert_eq!(lanes.spans(b).last(), Some(&(5 * BAR, BAR)), "the clip yanked from B did not land on B");

    // Deleted together after one question.
    let mut lanes = three_and_one(BIG);
    lanes.select(a, 0);
    lanes.app.nav.toggle_mark(a, 2);
    lanes.app.nav.toggle_mark(b, 0);
    lanes.app.handle_delete_request();
    assert!(lanes.app.nav.confirm_modal.open);
    assert_eq!(lanes.app.nav.confirm_modal.message, "Delete 3 clips?  y/n");
    press(&mut lanes.app, KeyCode::Char('y'));
    assert_eq!(lanes.spans(a), vec![(2 * BAR, BAR)]);
    assert!(lanes.spans(b).is_empty());
    assert_eq!(lanes.steps(), 1);
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.spans(a).len(), 3);
    assert_eq!(lanes.spans(b).len(), 1);
}

/// A drag of one of several selected clips carries them all, each with
/// its outline, their places and rows kept, in one undo step.
#[test]
fn a_drag_carries_every_selected_clip() {
    let mut lanes = three_and_one(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.select(a, 1);
    lanes.app.nav.toggle_mark(b, 0);
    lanes.frame();
    let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(1))).unwrap();
    let from = (rect.x + 1, rect.y);
    let to = (from.0 + lanes.column(8 * BAR) - lanes.column(2 * BAR), from.1);
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
    event(&mut lanes.app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
    lanes.frame();
    lanes.app.refresh_copy_ghost();
    let grab = lanes.app.mouse.grab.as_ref().unwrap();
    assert!(grab.ghost.is_some() && grab.others.len() == 1, "every carried clip has no outline");
    event(&mut lanes.app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
    assert_eq!(lanes.spans(a), vec![(0, BAR), (4 * BAR, BAR), (8 * BAR, BAR)]);
    assert_eq!(lanes.spans(b), vec![(8 * BAR, BAR)]);
    assert_eq!(lanes.steps(), 1);
    assert!(lanes.status().starts_with("2 clips moved to beat 33"), "{}", lanes.status());
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.spans(b), vec![(2 * BAR, BAR)]);
}

/// Enter holds them all: h/l moves them together, J/K takes them a track
/// over together; a row past the last that can take them refuses.
#[test]
fn held_together_they_move_together() {
    let mut lanes = three_and_one(BIG);
    let (a, b) = (lanes.a, lanes.b);
    lanes.select(a, 1);
    lanes.app.nav.toggle_mark(a, 2);
    press(&mut lanes.app, KeyCode::Enter);
    assert!(lanes.app.nav.element_locked);
    for _ in 0..4 {
        press(&mut lanes.app, KeyCode::Char('l'));
    }
    assert_eq!(lanes.spans(a), vec![(0, BAR), (3 * BAR, BAR), (5 * BAR, BAR)]);
    press_shift(&mut lanes.app, if a < b { 'J' } else { 'K' });
    assert_eq!(lanes.spans(a), vec![(0, BAR)]);
    assert_eq!(lanes.spans(b), vec![(2 * BAR, BAR), (3 * BAR, BAR), (5 * BAR, BAR)]);
    press(&mut lanes.app, KeyCode::Esc);
    press(&mut lanes.app, KeyCode::Char('u'));
    assert_eq!(lanes.spans(a), vec![(0, BAR), (2 * BAR, BAR), (4 * BAR, BAR)], "the held run is more than two steps");
}

/// J and K on a selected clip, not held, widen the selection to the clip
/// on the track below or above that shares its bars — the nearest when
/// none does — and coming back narrows it; held, they still move it.
#[test]
fn j_and_k_widen_the_selection_across_tracks() {
    for size in [BIG, SMALL] {
        let mut lanes = three_and_one(size);
        let (a, b) = (lanes.a, lanes.b);
        lanes.select(a, 1);
        press_shift(&mut lanes.app, 'J');
        let mut sel = lanes.app.nav.selected_clips();
        sel.sort_unstable();
        assert_eq!(sel, vec![(a, 1), (b, 0)], "{size:?}: J did not take in the clip below");
        assert_eq!(lanes.app.nav.cursor_clip(), Some((b, 0)));
        assert!(lanes.status().starts_with("2 clips selected"), "{}", lanes.status());
        // Shift+↓ is J; there is nothing below B.
        crate::test_support::press_with(&mut lanes.app, KeyCode::Down, KeyModifiers::SHIFT);
        assert_eq!(lanes.status(), "no track below with clips");
        press_shift(&mut lanes.app, 'K');
        assert_eq!(lanes.app.nav.selected_clips(), vec![(a, 1)], "{size:?}: K did not narrow it again");
        // From bar 1, where B has nothing, the nearest: B's clip on bar 3.
        lanes.select(a, 0);
        press_shift(&mut lanes.app, 'J');
        assert_eq!(lanes.app.nav.cursor_clip(), Some((b, 0)));
        assert_eq!(lanes.steps(), 0, "{size:?}: widening changed the song");
        // Held, J still takes the clip to the track below.
        lanes.app.nav.clip_marks.clear();
        lanes.hold(a, 2);
        press_shift(&mut lanes.app, 'J');
        assert_eq!(lanes.spans(b), vec![(2 * BAR, BAR), (4 * BAR, BAR)], "{size:?}: held J no longer moves");
    }
}
