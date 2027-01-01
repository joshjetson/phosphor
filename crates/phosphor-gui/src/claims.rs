//! Which cells the frame's pictures take over, and which they must leave.
//!
//! A picture says, for every cell of its area, what the cell looked like
//! when its widget drew it and whether the picture draws its symbol. Here
//! each is checked against the screen as it finally is: a cell still as
//! its widget left it is the picture's (its symbol is not drawn, and it
//! stands on the picture's ground), or stays its own symbol drawn over the
//! picture; a cell something drew over since — a menu, a flash, the
//! pointer's mark — is drawn as a cell over the picture, whole. So is
//! every cell of a cover (a menu, a card, a question) over a picture made
//! before it, even where the cover's cells look just like what was under
//! them.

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
/// `first` is room for which picture first reached each cell.
pub fn claims(cells: &[Cell], cols: u16, rows: u16, overlays: &Overlays, out: &mut Vec<Claim>, first: &mut Vec<u32>) {
    out.clear();
    if overlays.is_empty() {
        return;
    }
    let (cols, rows) = (usize::from(cols), usize::from(rows));
    out.resize(cols * rows, Claim::Free);
    first.clear();
    first.resize(cols * rows, u32::MAX);
    for (index, overlay) in overlays.overlays.iter().enumerate() {
        let area = overlay.area;
        let w = usize::from(area.w).max(1);
        for (i, owned) in overlays.cells_of(overlay).iter().enumerate() {
            let (x, y) = (usize::from(area.x) + i % w, usize::from(area.y) + i / w);
            if x >= cols || y >= rows {
                continue;
            }
            let at = y * cols + x;
            first[at] = first[at].min(index as u32);
            if pixels::print(&cells[at]) != owned.print {
                out[at] = Claim::Over;
            } else if owned.takes {
                out[at] = Claim::Taken(owned.ground.map(|g| colour::rgb(g, colour::DEFAULT_BG)));
            }
            // A cell a picture leaves to itself keeps what an earlier
            // picture made of it: a see-through box over the roll leaves
            // the roll's notes the roll's.
        }
    }
    for cover in &overlays.covers {
        let a = cover.area;
        for y in usize::from(a.y)..(usize::from(a.y) + usize::from(a.h)).min(rows) {
            for x in usize::from(a.x)..(usize::from(a.x) + usize::from(a.w)).min(cols) {
                let at = y * cols + x;
                if first[at] < cover.after {
                    out[at] = Claim::Over;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_tui::pixels::{Area, Cover, Ink, Overlay, Owned, Shape};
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
        overlays.overlays.push(Overlay { area: Area { x: 0, y: 0, w: 3, h: 1 }, cells: [0, 3], shapes: [0, 1], under: false });
        let mut screen = drawn.to_vec();
        screen[2] = cell("m");
        let (mut out, mut first) = (Vec::new(), Vec::new());
        claims(&screen, 3, 1, &overlays, &mut out, &mut first);
        assert_eq!(out, vec![Claim::Taken(Some([1, 2, 3])), Claim::Free, Claim::Over]);
        claims(&screen, 3, 1, &Overlays::new(), &mut out, &mut first);
        assert!(out.is_empty(), "no pictures, no claims");
    }

    fn one_picture() -> (Vec<Cell>, Overlays) {
        let drawn = vec![cell(" "), cell(" ")];
        let mut overlays = Overlays::new();
        for c in &drawn {
            overlays.cells.push(Owned { print: pixels::print(c), takes: true, ground: None });
        }
        let dot = Shape::Dot { x: 1.0, y: 0.5, size: 2.0, ink: Ink::solid(Color::White) };
        overlays.shapes.push(dot);
        overlays.overlays.push(Overlay { area: Area { x: 0, y: 0, w: 2, h: 1 }, cells: [0, 2], shapes: [0, 1], under: false });
        (drawn, overlays)
    }

    /// A menu whose blank inside looks just like the blank under it still
    /// hides the picture made before it; one opened before the picture was
    /// made does not.
    #[test]
    fn a_cover_hides_the_pictures_made_before_it_however_alike_its_cells() {
        let (screen, mut overlays) = one_picture();
        overlays.covers.push(Cover { area: Area { x: 1, y: 0, w: 5, h: 3 }, after: 1 });
        let (mut out, mut first) = (Vec::new(), Vec::new());
        claims(&screen, 2, 1, &overlays, &mut out, &mut first);
        assert_eq!(out, vec![Claim::Taken(None), Claim::Over]);
        overlays.covers[0].after = 0;
        claims(&screen, 2, 1, &overlays, &mut out, &mut first);
        assert_eq!(out, vec![Claim::Taken(None), Claim::Taken(None)], "a cover before the picture hid it");
    }

    /// A see-through picture over another leaves the first one's cells its
    /// own.
    #[test]
    fn a_picture_that_takes_nothing_leaves_the_one_under_it() {
        let (screen, mut overlays) = one_picture();
        for c in &screen {
            overlays.cells.push(Owned { print: pixels::print(c), takes: false, ground: None });
        }
        overlays.overlays.push(Overlay { area: Area { x: 0, y: 0, w: 2, h: 1 }, cells: [2, 4], shapes: [0, 1], under: false });
        let (mut out, mut first) = (Vec::new(), Vec::new());
        claims(&screen, 2, 1, &overlays, &mut out, &mut first);
        assert_eq!(out, vec![Claim::Taken(None); 2]);
    }
}
