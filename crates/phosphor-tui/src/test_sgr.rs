//! A terminal's SGR mouse report — the bytes iTerm2, Terminal, tmux and
//! nearly every terminal send once Phosphor asks for mode 1006 — read into
//! the event crossterm makes of it, by the rules crossterm reads it with
//! (its parser is its own and cannot be called from here). The report is
//! `ESC [ < cb ; x ; y M` for a press or a move, `m` for a release, the
//! column and row counted from 1. In `cb` the low two bits are the button
//! — 0 left, 1 middle, 2 right, 3 none (a move) — and 64 more is the
//! wheel; 4 is Shift, 8 Alt, 16 Ctrl, and 32 the pointer moving. So a
//! right press is `<2;…M`, never `<1;…`, which is the middle button, and a
//! Ctrl+click is `<16;…M`.

use crossterm::event::{Event, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// The event `report` reads as.
pub(crate) fn sgr(report: &str) -> Event {
    let body = report.strip_prefix("\x1b[<").expect("an SGR report starts ESC [ <");
    let up = body.ends_with('m');
    assert!(up || body.ends_with('M'), "an SGR report ends M or m: {report:?}");
    let n: Vec<u16> = body[..body.len() - 1].split(';').map(|f| f.parse().expect("a number")).collect();
    let [cb, x, y] = n[..] else { panic!("three numbers in {report:?}") };
    let button = (cb & 0b11) | ((cb & 0b1100_0000) >> 4);
    let moving = cb & 32 != 0;
    let pressed = |b| if up { MouseEventKind::Up(b) } else { MouseEventKind::Down(b) };
    let kind = match (button, moving) {
        (0, false) => pressed(MouseButton::Left),
        (1, false) => pressed(MouseButton::Middle),
        (2, false) => pressed(MouseButton::Right),
        (0, true) => MouseEventKind::Drag(MouseButton::Left),
        (1, true) => MouseEventKind::Drag(MouseButton::Middle),
        (2, true) => MouseEventKind::Drag(MouseButton::Right),
        (3, false) => MouseEventKind::Up(MouseButton::Left),
        (3..=5, true) => MouseEventKind::Moved,
        (4, false) => MouseEventKind::ScrollUp,
        (5, false) => MouseEventKind::ScrollDown,
        (6, false) => MouseEventKind::ScrollLeft,
        (7, false) => MouseEventKind::ScrollRight,
        _ => panic!("no such button in {report:?}"),
    };
    let mut modifiers = KeyModifiers::NONE;
    for (bit, modifier) in [(4, KeyModifiers::SHIFT), (8, KeyModifiers::ALT), (16, KeyModifiers::CONTROL)] {
        if cb & bit != 0 {
            modifiers |= modifier;
        }
    }
    Event::Mouse(MouseEvent { kind, column: x - 1, row: y - 1, modifiers })
}

/// The report for `cb` at the 0-based cell `(x, y)`, pressed or let go.
pub(crate) fn report(cb: u16, (x, y): (u16, u16), up: bool) -> String {
    format!("\x1b[<{cb};{};{}{}", x + 1, y + 1, if up { 'm' } else { 'M' })
}
