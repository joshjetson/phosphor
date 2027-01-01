//! Which cells the frame's pictures take over, and which they must leave.
//!
//! A picture says, for every cell of its area, what the cell looked like
//! when its widget drew it and whether the picture draws its symbol. Here
//! each is checked against the screen as it finally is: a cell still as
//! its widget left it is the picture's (its symbol is not drawn, and it
//! stands on the picture's ground), or stays its own symbol drawn over the
//! picture; a cell something drew over since — a menu, a flash, the
//! pointer's mark — is drawn as a cell over the picture, whole.

use phosphor_tui::pixels::{self, Overlays};
use ratatui::buffer::Cell;

use crate::colour::{self, Rgb};

/// What one cell of the screen is, under and over the pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// No picture's: drawn as a cell, its symbol over any picture.
    Free,
    /// A picture draws it: its background (or the picture's ground here)
    /// is drawn, its symbol is not.
    Taken(Option<Rgb>),
    /// Drawn over since its picture's widget drew it: drawn whole, over
    /// the pictures.
    Over,
}

/// The claims on `cells` (`cols` by `rows`) into `out`, a cell each — or
/// nothing at all when there are no pictures, which is every cell free.
pub fn claims(cells: &[Cell], cols: u16, rows: u16, overlays: &Overlays, out: &mut Vec<Claim>) {
    out.clear();
    if overlays.is_empty() {
        return;
    }
    let (cols, rows) = (usize::from(cols), usize::from(rows));
    out.resize(cols * rows, Claim::Free);
    for overlay in &overlays.overlays {
        let area = overlay.area;
        let w = usize::from(area.w).max(1);
        for (i, owned) in overlays.cells_of(overlay).iter().enumerate() {
            let (x, y) = (usize::from(area.x) + i % w, usize::from(area.y) + i / w);
            if x >= cols || y >= rows {
                continue;
            }
            let at = y * cols + x;
            out[at] = if pixels::print(&cells[at]) != owned.print {
                Claim::Over
            } else if owned.takes {
                Claim::Taken(owned.ground.map(|g| colour::rgb(g, colour::DEFAULT_BG)))
            } else {
                Claim::Free
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_tui::pixels::{Area, Ink, Overlay, Owned, Shape};
    use ratatui::style::Color;

    fn cell(symbol: &str) -> Cell {
        let mut c = Cell::default();
        c.set_symbol(symbol);
        c
    }

    /// Three cells: a dot the picture draws, a word it leaves, and a dot a
    /// menu has since drawn over.
    #[test]
    fn a_picture_takes_its_cells_and_gives_back_what_was_drawn_over() {
        let drawn = [cell("\u{2801}"), cell("7"), cell("\u{2802}")];
        let mut overlays = Overlays::new();
        for (c, takes) in drawn.iter().zip([true, false, true]) {
            overlays.cells.push(Owned { print: pixels::print(c), takes, ground: None });
        }
        overlays.cells[0].ground = Some(Color::Rgb(1, 2, 3));
        let dot = Shape::Arc { at: [0.0, 0.0, 3.0, 1.0], from: 0.0, to: 0.0, inset: 0.0, width: 1.0, ink: Ink::solid(Color::White) };
        overlays.shapes.push(dot);
        overlays.overlays.push(Overlay { area: Area { x: 0, y: 0, w: 3, h: 1 }, cells: [0, 3], shapes: [0, 1] });
        let mut screen = drawn.to_vec();
        screen[2] = cell("m");
        let mut out = Vec::new();
        claims(&screen, 3, 1, &overlays, &mut out);
        assert_eq!(out, vec![Claim::Taken(Some([1, 2, 3])), Claim::Free, Claim::Over]);
        claims(&screen, 3, 1, &Overlays::new(), &mut out);
        assert!(out.is_empty(), "no pictures, no claims");
    }
}
