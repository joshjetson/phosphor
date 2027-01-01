//! The mouse in the window, as a terminal reports it to the app: in cells,
//! a move only when the pointer reaches another cell, a drag while a
//! button is held, one wheel event a line.
//!
//! The right button is the window's own, so a right-click reaches the app
//! whatever the terminal it was started from would have done with it.

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use winit::event::{MouseButton as Button, MouseScrollDelta};
use winit::keyboard::ModifiersState;

/// The most wheel events one turn of it sends: a hard fling on a trackpad
/// is a lot of pixels, and the app scrolls a screen's worth well before.
const MOST_PER_TURN: u32 = 12;

#[derive(Debug, Default)]
pub struct Pointer {
    /// The cell the pointer is over, once it has moved over the window.
    at: Option<(u16, u16)>,
    /// Which of left, right and middle are held.
    held: [bool; 3],
    /// A trackpad's scroll not yet a whole line: across, then down.
    wheel: (f64, f64),
}

/// The modifiers a terminal reports with the mouse.
pub fn modifiers(m: ModifiersState) -> KeyModifiers {
    let mut out = KeyModifiers::NONE;
    out.set(KeyModifiers::SHIFT, m.shift_key());
    out.set(KeyModifiers::CONTROL, m.control_key());
    out.set(KeyModifiers::ALT, m.alt_key());
    out
}

fn which(button: Button) -> Option<(usize, MouseButton)> {
    match button {
        Button::Left => Some((0, MouseButton::Left)),
        Button::Right => Some((1, MouseButton::Right)),
        Button::Middle => Some((2, MouseButton::Middle)),
        _ => None,
    }
}

const BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

impl Pointer {
    fn event(&self, kind: MouseEventKind, (column, row): (u16, u16), mods: ModifiersState) -> MouseEvent {
        MouseEvent { kind, column, row, modifiers: modifiers(mods) }
    }

    /// The pointer is over `cell`: a move or a drag, when it is a new cell.
    pub fn moved(&mut self, cell: (u16, u16), mods: ModifiersState) -> Option<MouseEvent> {
        if self.at == Some(cell) {
            return None;
        }
        self.at = Some(cell);
        let kind = match self.held.iter().position(|&h| h) {
            Some(i) => MouseEventKind::Drag(BUTTONS[i]),
            None => MouseEventKind::Moved,
        };
        Some(self.event(kind, cell, mods))
    }

    /// A button went down or came up where the pointer is.
    pub fn button(&mut self, button: Button, down: bool, mods: ModifiersState) -> Option<MouseEvent> {
        let (i, button) = which(button)?;
        let at = self.at?;
        // An up for a press the window never saw (it began outside) is
        // nothing to the app.
        if !down && !self.held[i] {
            return None;
        }
        self.held[i] = down;
        let kind = if down { MouseEventKind::Down(button) } else { MouseEventKind::Up(button) };
        Some(self.event(kind, at, mods))
    }

    /// A turn of the wheel or a trackpad's scroll, `line` device pixels to
    /// a line of it.
    pub fn wheel(&mut self, delta: MouseScrollDelta, line: f64, mods: ModifiersState) -> Vec<MouseEvent> {
        let Some(at) = self.at else { return Vec::new() };
        let (across, down) = match delta {
            MouseScrollDelta::LineDelta(x, y) => {
                // A notch is at least a line, however small the system says.
                let whole = |v: f32| if v == 0.0 { 0.0 } else { v.signum() as f64 * v.abs().round().max(1.0) as f64 };
                (whole(x), whole(y))
            }
            MouseScrollDelta::PixelDelta(p) => {
                self.wheel.0 += p.x / line;
                self.wheel.1 += p.y / line;
                let take = |v: &mut f64| {
                    let whole = v.trunc();
                    *v -= whole;
                    whole
                };
                (take(&mut self.wheel.0), take(&mut self.wheel.1))
            }
        };
        let mut out = Vec::new();
        // Positive is the content moving right and down: what was above
        // and to the left comes into view.
        for (amount, more, less) in [
            (down, MouseEventKind::ScrollUp, MouseEventKind::ScrollDown),
            (across, MouseEventKind::ScrollLeft, MouseEventKind::ScrollRight),
        ] {
            let kind = if amount > 0.0 { more } else { less };
            for _ in 0..(amount.abs() as u32).min(MOST_PER_TURN) {
                out.push(self.event(kind, at, mods));
            }
        }
        out
    }

    /// The window lost the focus: whatever was held is let go, as the app
    /// lets go of a drag when a terminal loses it.
    pub fn let_go(&mut self) {
        self.held = [false; 3];
    }

    /// The pointer left the window; the next move reports wherever it is.
    pub fn left(&mut self) {
        if !self.held.iter().any(|&h| h) {
            self.at = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    const NONE: ModifiersState = ModifiersState::empty();

    fn kinds(events: &[MouseEvent]) -> Vec<MouseEventKind> {
        events.iter().map(|e| e.kind).collect()
    }

    #[test]
    fn moves_are_per_cell() {
        let mut p = Pointer::default();
        assert_eq!(p.moved((3, 4), NONE).map(|e| (e.kind, e.column, e.row)), Some((MouseEventKind::Moved, 3, 4)));
        assert_eq!(p.moved((3, 4), NONE), None, "the same cell is not a move");
        assert!(p.moved((4, 4), NONE).is_some());
    }

    #[test]
    fn every_button_presses_drags_and_comes_up_where_the_pointer_is() {
        for (button, expect) in [(Button::Left, MouseButton::Left), (Button::Right, MouseButton::Right), (Button::Middle, MouseButton::Middle)] {
            let mut p = Pointer::default();
            p.moved((10, 2), NONE);
            let down = p.button(button, true, ModifiersState::SHIFT).unwrap();
            assert_eq!((down.kind, down.column, down.row), (MouseEventKind::Down(expect), 10, 2));
            assert_eq!(down.modifiers, KeyModifiers::SHIFT);
            assert_eq!(p.moved((11, 2), NONE).unwrap().kind, MouseEventKind::Drag(expect));
            let up = p.button(button, false, NONE).unwrap();
            assert_eq!((up.kind, up.column), (MouseEventKind::Up(expect), 11));
            assert_eq!(p.moved((12, 2), NONE).unwrap().kind, MouseEventKind::Moved);
        }
    }

    #[test]
    fn buttons_before_the_pointer_is_known_and_strays_are_nothing() {
        let mut p = Pointer::default();
        assert_eq!(p.button(Button::Left, true, NONE), None, "nowhere to press yet");
        p.moved((1, 1), NONE);
        assert_eq!(p.button(Button::Left, false, NONE), None, "an up with no down");
        assert_eq!(p.button(Button::Back, true, NONE), None);
    }

    #[test]
    fn ctrl_and_alt_ride_along_but_not_cmd() {
        let mods = ModifiersState::CONTROL | ModifiersState::ALT | ModifiersState::SUPER;
        assert_eq!(modifiers(mods), KeyModifiers::CONTROL | KeyModifiers::ALT);
    }

    #[test]
    fn a_wheel_notch_is_a_line_each_way() {
        let mut p = Pointer::default();
        p.moved((5, 5), NONE);
        assert_eq!(kinds(&p.wheel(MouseScrollDelta::LineDelta(0.0, 1.0), 18.0, NONE)), vec![MouseEventKind::ScrollUp]);
        assert_eq!(kinds(&p.wheel(MouseScrollDelta::LineDelta(0.0, -3.0), 18.0, NONE)), vec![MouseEventKind::ScrollDown; 3]);
        assert_eq!(kinds(&p.wheel(MouseScrollDelta::LineDelta(0.0, 0.1), 18.0, NONE)), vec![MouseEventKind::ScrollUp]);
        assert_eq!(kinds(&p.wheel(MouseScrollDelta::LineDelta(1.0, 0.0), 18.0, NONE)), vec![MouseEventKind::ScrollLeft]);
        assert_eq!(kinds(&p.wheel(MouseScrollDelta::LineDelta(-1.0, 0.0), 18.0, NONE)), vec![MouseEventKind::ScrollRight]);
        assert_eq!(p.wheel(MouseScrollDelta::LineDelta(0.0, -500.0), 18.0, NONE).len(), MOST_PER_TURN as usize);
    }

    /// A trackpad's pixels add up to lines, and what is left over carries
    /// on to the next scroll.
    #[test]
    fn trackpad_pixels_gather_into_lines() {
        let mut p = Pointer::default();
        p.moved((5, 5), NONE);
        let px = |y| MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, y));
        assert!(p.wheel(px(10.0), 18.0, NONE).is_empty());
        assert_eq!(kinds(&p.wheel(px(10.0), 18.0, NONE)), vec![MouseEventKind::ScrollUp]);
        // 0.11 of a line left, then 2.22 the other way: two lines down.
        assert_eq!(kinds(&p.wheel(px(-40.0), 18.0, NONE)), vec![MouseEventKind::ScrollDown; 2]);
        let e = &p.wheel(px(36.0), 18.0, ModifiersState::SHIFT)[0];
        assert_eq!((e.column, e.row, e.modifiers), (5, 5, KeyModifiers::SHIFT));
    }

    #[test]
    fn losing_the_focus_lets_go() {
        let mut p = Pointer::default();
        p.moved((1, 1), NONE);
        p.button(Button::Left, true, NONE);
        p.let_go();
        assert_eq!(p.moved((2, 1), NONE).unwrap().kind, MouseEventKind::Moved);
    }
}
