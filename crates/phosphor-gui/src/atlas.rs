//! Every picture the screen has drawn so far, packed into one texture.
//!
//! Each picture is one cell (or two, for a wide symbol), so the texture is
//! a grid of cell-sized slots filled in order. A symbol is drawn once and
//! found again by a hash lookup, one map for each way of drawing it (bold,
//! italic, wide — see `Renderer::build`), so the lookup takes the cell's
//! own `&str` and allocates nothing. A new text size starts the texture
//! again.

use std::collections::HashMap;

use crate::grid::CellSize;
use crate::sprites::Bitmap;

/// The texture's side, in pixels: room for thousands of cells at the
/// largest text size on a Retina display.
pub const SIZE: u32 = 2048;

/// Where a picture is in the texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

pub struct Atlas {
    cell: CellSize,
    /// The next free slot, counted along the rows.
    next: u32,
    pub pixels: Vec<u8>,
    /// The rows of the texture changed since the GPU last had them.
    dirty: Option<(u32, u32)>,
    found: [HashMap<String, Slot>; 8],
}

impl Atlas {
    pub fn new(cell: CellSize) -> Self {
        Self {
            cell,
            next: 0,
            pixels: vec![0; (SIZE * SIZE) as usize],
            dirty: None,
            found: Default::default(),
        }
    }

    /// Start again for cells of `cell`: a new text size.
    pub fn reset(&mut self, cell: CellSize) {
        self.cell = cell;
        self.next = 0;
        self.pixels.fill(0);
        self.dirty = Some((0, SIZE));
        self.found.iter_mut().for_each(HashMap::clear);
    }

    pub fn get(&self, symbol: &str, style: usize) -> Option<Slot> {
        self.found[style].get(symbol).copied()
    }

    /// Keep `bitmap` for `symbol`; `None` when the texture is full, and the
    /// caller starts it again.
    pub fn insert(&mut self, symbol: &str, style: usize, bitmap: &Bitmap) -> Option<Slot> {
        let per_row = (SIZE / self.cell.w).max(1);
        let cells = bitmap.w.div_ceil(self.cell.w).max(1);
        // A wide picture never straddles the end of a row.
        if self.next % per_row + cells > per_row {
            self.next += per_row - self.next % per_row;
        }
        let (col, row) = (self.next % per_row, self.next / per_row);
        let slot = Slot { x: col * self.cell.w, y: row * self.cell.h, w: bitmap.w, h: bitmap.h };
        if slot.y + slot.h > SIZE || slot.x + slot.w > SIZE {
            return None;
        }
        self.next += cells;
        for y in 0..bitmap.h {
            let from = (y * bitmap.w) as usize;
            let to = ((slot.y + y) * SIZE + slot.x) as usize;
            self.pixels[to..to + bitmap.w as usize].copy_from_slice(&bitmap.px[from..from + bitmap.w as usize]);
        }
        let (lo, hi) = self.dirty.unwrap_or((slot.y, slot.y + slot.h));
        self.dirty = Some((lo.min(slot.y), hi.max(slot.y + slot.h)));
        self.found[style].insert(symbol.to_string(), slot);
        Some(slot)
    }

    /// The rows to send to the GPU, once.
    pub fn take_dirty(&mut self) -> Option<(u32, u32)> {
        self.dirty.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: CellSize = CellSize { w: 100, h: 200, baseline: 150 };

    fn picture(w: u32, fill: u8) -> Bitmap {
        Bitmap { w, h: CELL.h, px: vec![fill; (w * CELL.h) as usize] }
    }

    #[test]
    fn a_picture_is_kept_and_found_again() {
        let mut atlas = Atlas::new(CELL);
        let slot = atlas.insert("a", 0, &picture(100, 7)).unwrap();
        assert_eq!(atlas.get("a", 0), Some(slot));
        assert_eq!(atlas.get("a", 1), None, "bold is another picture");
        assert_eq!(atlas.pixels[(slot.y * SIZE + slot.x) as usize], 7);
        assert_eq!(atlas.take_dirty(), Some((0, 200)));
        assert_eq!(atlas.take_dirty(), None, "sent once");
    }

    #[test]
    fn slots_do_not_overlap_and_wide_ones_stay_on_a_row() {
        let mut atlas = Atlas::new(CELL);
        let per_row = SIZE / CELL.w; // 20
        for i in 0..per_row - 1 {
            atlas.insert(&i.to_string(), 0, &picture(100, 1)).unwrap();
        }
        // One slot left on the row: a wide picture goes to the next one.
        let wide = atlas.insert("wide", 0, &picture(200, 2)).unwrap();
        assert_eq!((wide.x, wide.y), (0, CELL.h));
        let after = atlas.insert("next", 0, &picture(100, 3)).unwrap();
        assert_eq!((after.x, after.y), (200, CELL.h));
    }

    #[test]
    fn a_full_texture_says_so_and_a_reset_empties_it() {
        let mut atlas = Atlas::new(CELL);
        let slots = (SIZE / CELL.w) * (SIZE / CELL.h);
        for i in 0..slots {
            assert!(atlas.insert(&i.to_string(), 0, &picture(100, 1)).is_some());
        }
        assert!(atlas.insert("one more", 0, &picture(100, 1)).is_none());
        atlas.reset(CELL);
        assert_eq!(atlas.get("0", 0), None);
        assert!(atlas.pixels.iter().all(|&p| p == 0));
        assert!(atlas.insert("one more", 0, &picture(100, 1)).is_some());
    }
}
