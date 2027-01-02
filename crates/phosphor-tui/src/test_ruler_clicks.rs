//! The bar numbers clicked where their labels are drawn: a click on "6"
//! puts the playhead on bar 6, a click on beat "2" of bar 8 on 8.2, a brace
//! drawn from "2" to "4" runs from bar 2 to bar 4 — at a far zoom, a middle
//! one and a close one, on the largest screen and the smallest. A label
//! sits somewhere in the cell its line falls in, so the cell's first tick
//! is no guide to which line the player aimed at; read from the screen,
//! as a player reads it.

use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};
use phosphor_core::transport::Transport;

use crate::test_clip_drag::event;
use crate::test_clip_editing::{Lanes, BIG, SMALL};
use crate::test_support::screen;
use crate::ui::hit::Target;

const PPQ: i64 = Transport::PPQ;
const BAR: i64 = 4 * PPQ;

/// The lanes showing `bars` from bar `first` + 1, the loop off.
fn lanes(size: (u16, u16), first: i64, bars: i64) -> Lanes {
    let mut lanes = Lanes::new(size);
    let tempo = std::sync::Arc::clone(&lanes.app.nav.tempo);
    lanes.app.nav.timeline.fit(first * BAR, (first + bars) * BAR, &tempo);
    lanes.frame();
    lanes
}

/// Each label the bar numbers show, where it is drawn: its column and the
/// tick it names. With beats drawn (a bar 16 cells wide or more), a bar's
/// number and then its 2, 3, 4.
fn labels(lanes: &Lanes, bars: i64) -> Vec<(u16, i64)> {
    let ruler = lanes.app.mouse.hits.find(Target::Ruler).unwrap();
    let beats = i64::from(ruler.width) / bars >= 16;
    let text = screen(&lanes.app, lanes.size.0, lanes.size.1);
    let row: Vec<char> = text.lines().nth(usize::from(ruler.y)).unwrap().chars().collect();
    let mut out = Vec::new();
    let (mut bar, mut next_beat, mut x) = (0, 2, usize::from(ruler.x));
    while x < usize::from(ruler.right()) {
        if !row[x].is_ascii_digit() {
            x += 1;
            continue;
        }
        let start = x;
        while x < row.len() && row[x].is_ascii_digit() {
            x += 1;
        }
        let value: i64 = row[start..x].iter().collect::<String>().parse().unwrap();
        let tick = if beats && value == next_beat && next_beat <= 4 && bar > 0 {
            next_beat += 1;
            (bar - 1) * BAR + (value - 1) * PPQ
        } else {
            (bar, next_beat) = (value, 2);
            (value - 1) * BAR
        };
        out.push((start as u16, tick));
    }
    out
}

fn press(lanes: &mut Lanes, kind: MouseEventKind, at: (u16, u16)) {
    event(&mut lanes.app, kind, at, KeyModifiers::NONE);
    lanes.app.settle_grab();
}

/// A click on every label puts the playhead on the line it names.
#[test]
fn a_click_on_a_label_puts_the_playhead_on_its_line() {
    for size in [BIG, SMALL] {
        for (first, bars) in [(0, 16), (4, 4), (7, 1)] {
            let mut lanes = lanes(size, first, bars);
            let y = lanes.app.mouse.hits.find(Target::Ruler).unwrap().y;
            let shown = labels(&lanes, bars);
            assert!(shown.len() >= 2, "{size:?} {bars} bars: no labels to click");
            for (x, tick) in shown {
                press(&mut lanes, MouseEventKind::Down(MouseButton::Left), (x, y));
                press(&mut lanes, MouseEventKind::Up(MouseButton::Left), (x, y));
                let at = lanes.app.engine.transport.position_ticks();
                assert_eq!(at, tick, "{size:?} {bars} bars: a click on the label at column {x} went to {at}, not {tick}");
            }
        }
    }
}

/// A right-click on a bar's number opens that bar's menu, not the one
/// before it.
#[test]
fn a_right_click_on_a_bar_number_is_about_that_bar() {
    for size in [BIG, SMALL] {
        let mut lanes = lanes(size, 0, 16);
        let y = lanes.app.mouse.hits.find(Target::Ruler).unwrap().y;
        for (x, tick) in labels(&lanes, 16).into_iter().filter(|&(_, t)| t % BAR == 0) {
            press(&mut lanes, MouseEventKind::Down(MouseButton::Right), (x, y));
            let title = lanes.app.nav.context_menu.as_ref().map(|m| m.title.clone());
            assert_eq!(title, Some(format!("bar {}", tick / BAR + 1)), "{size:?}: right-clicked the label at column {x}");
            lanes.app.nav.context_menu = None;
        }
    }
}

/// The brace's place, written on the bar numbers while it is edited, never
/// runs into a number: "1.4-3.2" and a bar's "5" after it would read
/// "3.25". Whatever number the words cut into goes.
#[test]
fn the_braces_words_never_run_into_a_number() {
    for size in [BIG, SMALL] {
        for (first, bars) in [(0, 16), (0, 8), (0, 4)] {
            let mut lanes = lanes(size, first, bars);
            lanes.app.nav.loop_editor.set_region(3 * PPQ, 2 * BAR + PPQ);
            lanes.app.nav.loop_editor.focus();
            lanes.frame();
            let words = lanes.app.nav.loop_editor.display(&lanes.app.nav.tempo);
            let y = usize::from(lanes.app.mouse.hits.find(Target::Ruler).unwrap().y);
            let text = screen(&lanes.app, size.0, size.1);
            let row = text.lines().nth(y).unwrap().to_string();
            let Some(at) = row.find(&words) else { continue };
            let before = row[..at].chars().last();
            let after = row[at + words.len()..].chars().next();
            assert!(!before.is_some_and(|c| c.is_ascii_digit()), "{size:?} {bars} bars: a number runs into the words: {row:?}");
            assert!(!after.is_some_and(|c| c.is_ascii_digit()), "{size:?} {bars} bars: the words run into a number: {row:?}");
        }
    }
}

/// A brace drawn from one label to another runs from the first's line to
/// the second's.
#[test]
fn a_brace_drawn_between_labels_runs_between_their_lines() {
    for size in [BIG, SMALL] {
        for (first, bars) in [(0, 16), (4, 4)] {
            let mut lanes = lanes(size, first, bars);
            let y = lanes.app.mouse.hits.find(Target::Ruler).unwrap().y;
            let shown = labels(&lanes, bars);
            let ((xa, a), (xb, b)) = (shown[1], shown[shown.len() - 2]);
            press(&mut lanes, MouseEventKind::Down(MouseButton::Left), (xa, y));
            press(&mut lanes, MouseEventKind::Drag(MouseButton::Left), (xb, y));
            press(&mut lanes, MouseEventKind::Up(MouseButton::Left), (xb, y));
            let le = &lanes.app.nav.loop_editor;
            assert_eq!((le.start, le.end), (a, b), "{size:?} {bars} bars: drawn from {xa} to {xb}");
        }
    }
}
