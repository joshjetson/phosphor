//! A cell's colours as the window paints them.
//!
//! Phosphor's themes are all exact RGB, and those are painted as they are.
//! The few named and indexed colours are the xterm palette's, and the
//! terminal's default foreground and background (`Reset`) are a plain light
//! grey on black — the screen paints its own background nearly everywhere,
//! so these are seldom seen.

use ratatui::buffer::Cell;
use ratatui::style::{Color, Modifier};

pub type Rgb = [u8; 3];

/// The terminal's own text and background, for `Color::Reset`.
pub const DEFAULT_FG: Rgb = [229, 229, 229];
pub const DEFAULT_BG: Rgb = [0, 0, 0];

/// xterm's sixteen.
const ANSI: [Rgb; 16] = [
    [0, 0, 0],
    [205, 0, 0],
    [0, 205, 0],
    [205, 205, 0],
    [0, 0, 238],
    [205, 0, 205],
    [0, 205, 205],
    [229, 229, 229],
    [127, 127, 127],
    [255, 0, 0],
    [0, 255, 0],
    [255, 255, 0],
    [92, 92, 255],
    [255, 0, 255],
    [0, 255, 255],
    [255, 255, 255],
];

/// One of the 256 colours a terminal knows by number.
fn indexed(n: u8) -> Rgb {
    match n {
        0..=15 => ANSI[n as usize],
        16..=231 => {
            let n = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            [level(n / 36), level((n / 6) % 6), level(n % 6)]
        }
        _ => {
            let grey = 8 + (n - 232) * 10;
            [grey; 3]
        }
    }
}

/// `colour`, or `default` where it is the terminal's own.
pub fn rgb(colour: Color, default: Rgb) -> Rgb {
    match colour {
        Color::Reset => default,
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Indexed(n) => indexed(n),
        Color::Black => ANSI[0],
        Color::Red => ANSI[1],
        Color::Green => ANSI[2],
        Color::Yellow => ANSI[3],
        Color::Blue => ANSI[4],
        Color::Magenta => ANSI[5],
        Color::Cyan => ANSI[6],
        Color::Gray => ANSI[7],
        Color::DarkGray => ANSI[8],
        Color::LightRed => ANSI[9],
        Color::LightGreen => ANSI[10],
        Color::LightYellow => ANSI[11],
        Color::LightBlue => ANSI[12],
        Color::LightMagenta => ANSI[13],
        Color::LightCyan => ANSI[14],
        Color::White => ANSI[15],
    }
}

/// What a cell's text and background are once its modifiers have had their
/// say: reversed swaps them, dim takes the text halfway to the background,
/// hidden paints the text in the background's colour.
pub fn resolve(cell: &Cell) -> (Rgb, Rgb) {
    let mut fg = rgb(cell.fg, DEFAULT_FG);
    let mut bg = rgb(cell.bg, DEFAULT_BG);
    if cell.modifier.contains(Modifier::REVERSED) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.modifier.contains(Modifier::DIM) {
        fg = [0, 1, 2].map(|i| ((fg[i] as u16 + bg[i] as u16) / 2) as u8);
    }
    if cell.modifier.contains(Modifier::HIDDEN) {
        fg = bg;
    }
    (fg, bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Style;

    fn cell(style: Style) -> Cell {
        let mut cell = Cell::default();
        cell.set_style(style);
        cell
    }

    #[test]
    fn rgb_is_painted_exactly() {
        assert_eq!(rgb(Color::Rgb(12, 200, 7), DEFAULT_FG), [12, 200, 7]);
    }

    #[test]
    fn reset_is_the_terminals_own() {
        assert_eq!(resolve(&Cell::default()), (DEFAULT_FG, DEFAULT_BG));
    }

    #[test]
    fn the_256_colours_follow_xterm() {
        assert_eq!(indexed(1), [205, 0, 0]);
        assert_eq!(indexed(16), [0, 0, 0]);
        assert_eq!(indexed(196), [255, 0, 0]);
        assert_eq!(indexed(231), [255, 255, 255]);
        assert_eq!(indexed(232), [8, 8, 8]);
        assert_eq!(indexed(255), [238, 238, 238]);
        assert_eq!(rgb(Color::Indexed(9), DEFAULT_FG), rgb(Color::LightRed, DEFAULT_FG));
    }

    #[test]
    fn reversed_swaps_and_dim_halves() {
        let style = Style::default().fg(Color::Rgb(200, 100, 0)).bg(Color::Rgb(0, 0, 100));
        assert_eq!(resolve(&cell(style.add_modifier(Modifier::REVERSED))), ([0, 0, 100], [200, 100, 0]));
        assert_eq!(resolve(&cell(style.add_modifier(Modifier::DIM))), ([100, 50, 50], [0, 0, 100]));
        assert_eq!(resolve(&cell(style.add_modifier(Modifier::HIDDEN))).0, [0, 0, 100]);
    }
}
