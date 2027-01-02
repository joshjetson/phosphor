//! Joining clips through the real App: `g` on a selection, on a held clip,
//! from the menu of several; the refusals in words; one undo step and its
//! redo; the joined clip copied and pasted; recordings rendered into one.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::state::TrackElement;
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;

use crate::test_clip_drag::event;
use crate::test_clip_editing::{beats, Lanes, BIG, SMALL};
use crate::test_support::{press, press_ctrl, press_shift, screen};
use crate::ui::hit::Target;

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;
const SIXTEENTH: i64 = PPQ / 4;

/// Track A with clips on bars 1, 3 and 4, track B with one on bar 1.
fn lanes(size: (u16, u16)) -> Lanes {
    let mut lanes = Lanes::new(size);
    let (a, b) = (lanes.a, lanes.b);
    for bar in [0, 2, 3] {
        lanes.lay(a, beats(bar * BAR, 1, 60 + bar as u8));
    }
    lanes.lay(b, beats(0, 1, 36));
    lanes
}

/// Every note the track plays, in song ticks.
fn heard(lanes: &Lanes, track: usize) -> Vec<(i64, u8)> {
    let mut all: Vec<(i64, u8)> =
        lanes.app.nav.tracks[track].clips.iter().flat_map(|c| c.notes.iter().map(move |n| (c.start_tick + n.start_tick, n.note))).collect();
    all.sort_unstable();
    all
}

/// H/L widens, g joins: one clip over the three, the gap silent, every
/// note where it was; u gives the three back, Ctrl+R the one; the joined
/// clip copies and pastes like any clip.
#[test]
fn g_joins_the_selection_in_one_step() {
    for size in [BIG, SMALL] {
        let mut lanes = lanes(size);
        let a = lanes.a;
        let before = (lanes.spans(a), heard(&lanes, a));
        lanes.select(a, 0);
        press_shift(&mut lanes.app, 'L');
        press_shift(&mut lanes.app, 'L');
        assert_eq!(lanes.app.nav.selected_clips().len(), 3);
        let steps = lanes.steps();
        press(&mut lanes.app, KeyCode::Char('g'));
        assert_eq!(lanes.spans(a), vec![(0, 4 * BAR)], "{size:?}");
        assert_eq!(heard(&lanes, a), before.1, "a note moved in the join");
        assert_eq!(lanes.steps(), steps + 1, "the join was not one step");
        assert_eq!(lanes.status(), "3 clips joined into clip 1 \u{00b7} 4 bars \u{00b7} u undoes");
        assert_eq!(lanes.app.nav.cursor_clip(), Some((a, 0)), "the joined clip is not selected");
        assert!(!lanes.app.nav.several_selected());

        press(&mut lanes.app, KeyCode::Char('u'));
        assert_eq!((lanes.spans(a), heard(&lanes, a)), before, "u did not give the clips back");
        press_ctrl(&mut lanes.app, 'r');
        assert_eq!(lanes.spans(a), vec![(0, 4 * BAR)], "redo did not join again");

        // The joined clip is a clip: y then p pastes it after itself.
        lanes.select(a, 0);
        press(&mut lanes.app, KeyCode::Char('y'));
        press(&mut lanes.app, KeyCode::Char('p'));
        assert_eq!(lanes.spans(a), vec![(0, 4 * BAR), (4 * BAR, 4 * BAR)]);
        assert_eq!(heard(&lanes, a).len(), 2 * before.1.len());
    }
}

/// A held clip: g joins the next one and stays held, so g g takes in one
/// clip after another; the last clip says there is nothing after it.
#[test]
fn g_on_a_held_clip_joins_the_next() {
    let mut lanes = lanes(BIG);
    let a = lanes.a;
    lanes.hold(a, 0);
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.spans(a), vec![(0, 3 * BAR), (3 * BAR, BAR)]);
    assert!(lanes.app.nav.element_locked, "the joined clip was let go");
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.spans(a), vec![(0, 4 * BAR)]);
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.status(), "clip 1 is the last on its track \u{00b7} nothing after it to join");
}

/// Refused in words, and nothing changes: one clip alone, clips on two
/// tracks, a clip left out between.
#[test]
fn a_join_says_why_it_will_not() {
    let mut lanes = lanes(BIG);
    let (a, b) = (lanes.a, lanes.b);
    let all = |l: &Lanes| (l.spans(a), l.spans(b));
    let before = all(&lanes);
    lanes.select(a, 0);
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.status(), "select two or more clips to join \u{00b7} H/L widens the selection");
    press_shift(&mut lanes.app, 'J');
    assert_eq!(lanes.app.nav.selected_clips().len(), 2);
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.status(), "join works on one track \u{00b7} select clips on one track");
    lanes.app.nav.clip_marks.clear();
    lanes.select(a, 0);
    let third = lanes.app.nav.clip_name(a, 2).unwrap();
    lanes.app.nav.clip_marks.push(third);
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.status(), "clip 2 sits between them \u{00b7} select it too (L) or move it");
    assert_eq!(all(&lanes), before, "a refused join changed the song");
    assert_eq!(lanes.steps(), 0);
}

/// The menu of several selected clips has join clips, with its key, and
/// choosing it is g.
#[test]
fn the_menu_of_several_joins_them() {
    let mut lanes = lanes(BIG);
    let a = lanes.a;
    lanes.select(a, 1);
    press_shift(&mut lanes.app, 'L');
    lanes.frame();
    let rect = lanes.app.mouse.hits.find(Target::Track(a, TrackElement::Clip(1))).unwrap();
    let at = (rect.x + 1, rect.y);
    event(&mut lanes.app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
    lanes.frame();
    let shown = screen(&lanes.app, BIG.0, BIG.1);
    assert!(shown.contains("join clips"), "no join on the menu:\n{shown}");
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.spans(a), vec![(0, BAR), (2 * BAR, 2 * BAR)]);
}

/// The owner's fill: four sixteenths stamped side by side on a drum track,
/// joined into one clip a beat long that plays the four hits.
#[test]
fn stamped_sixteenths_join_into_one_fill() {
    let mut lanes = Lanes::new(BIG);
    let a = lanes.a;
    let hit = |pitch| crate::state::Clip::of_notes(0, SIXTEENTH, vec![NoteSnapshot::new(pitch, 110, 0, SIXTEENTH / 2)]);
    for k in 0..4 {
        lanes.lay(a, crate::state::Clip { start_tick: 7 * BAR + 3 * PPQ + k * SIXTEENTH, ..hit(38 + k as u8) });
    }
    lanes.select(a, 0);
    for _ in 0..3 {
        press_shift(&mut lanes.app, 'L');
    }
    press(&mut lanes.app, KeyCode::Char('g'));
    assert_eq!(lanes.spans(a), vec![(7 * BAR + 3 * PPQ, PPQ)]);
    assert_eq!(heard(&lanes, a).iter().map(|&(t, _)| t - (7 * BAR + 3 * PPQ)).collect::<Vec<_>>(), vec![0, 240, 480, 720]);
    assert!(lanes.status().ends_with("1 beat \u{00b7} u undoes"), "{}", lanes.status());
}
