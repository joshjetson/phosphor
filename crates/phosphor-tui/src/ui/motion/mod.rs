//! Drawing motion: the roll's sparks and glowing notes ([`sparks`]), the
//! transport's sounding notes and activity bars ([`readout`]), the scope
//! ([`scope`]), and, in a window, lines drawn as lit rods ([`beam`]).
//! What moves is worked out in `phosphor_app::motion` before the frame;
//! everything here reads it, takes its colours from the theme's roles and
//! draws straight into the buffer, allocating nothing.

pub(super) mod beam;
pub(super) mod readout;
pub(super) mod scope;
pub(super) mod sparks;

use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::kit::plot::{braille_bit, braille_char, is_braille};

/// Whether the motion setting draws anything new on this frame's screen.
pub(super) fn on(nav: &crate::state::NavState) -> bool {
    nav.motion.level.on()
}

/// One braille dot at `(x, y)` in dots from the top left of `area`, in
/// `fg`. A cell already holding braille takes the dot beside its others;
/// any other cell takes it only where `room` says the cell may be drawn
/// over — so a dot never covers a note, a cursor or a word. Off `area` is
/// nothing.
pub(super) fn dot(buf: &mut Buffer, area: Rect, (x, y): (i32, i32), fg: Color, room: impl Fn(&Cell) -> bool) -> bool {
    if x < 0 || y < 0 {
        return false;
    }
    let (cx, cy) = (x / 2, y / 4);
    if cx >= i32::from(area.width) || cy >= i32::from(area.height) {
        return false;
    }
    let at = (area.x + cx as u16, area.y + cy as u16);
    if !buf.area.contains(at.into()) {
        return false;
    }
    let cell = &mut buf[at];
    let bits = braille_of(cell.symbol());
    if bits.is_none() && !room(cell) {
        return false;
    }
    let bit = braille_bit((y % 4) as usize, x % 2 == 1);
    cell.set_char(braille_char(bits.unwrap_or(0) | bit)).set_fg(fg);
    true
}

/// The dots of a braille cell, or `None` for any other symbol — a blank
/// braille cell included, which holds no dots to add to.
fn braille_of(symbol: &str) -> Option<u8> {
    let c = symbol.chars().next()?;
    is_braille(c).then(|| (c as u32 - 0x2800) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two dots in one cell share it; a cell `room` refuses is left alone.
    #[test]
    fn dots_share_a_cell_and_respect_room() {
        let area = Rect::new(0, 0, 4, 2);
        let mut buf = Buffer::empty(area);
        dot(&mut buf, area, (0, 0), Color::Red, |c| c.symbol() == " ");
        dot(&mut buf, area, (1, 3), Color::Red, |_| false);
        assert_eq!(buf[(0, 0)].symbol(), braille_char(0x01 | 0x80).to_string());
        buf[(1, 0)].set_char('x');
        dot(&mut buf, area, (2, 0), Color::Red, |c| c.symbol() == " ");
        assert_eq!(buf[(1, 0)].symbol(), "x");
        dot(&mut buf, area, (99, 0), Color::Red, |_| true);
    }
}
