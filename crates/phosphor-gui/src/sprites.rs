//! Blocks and braille, drawn rather than taken from a font.
//!
//! A font draws `█` and `⣿` as letters, with the side bearings and the
//! line spacing a letter has, so a run of them shows hairline seams and
//! braille's dots bunch up inside each cell. Drawn here to the cell's own
//! pixels instead, a block fills its cell exactly and braille's dots sit on
//! one even grid across every cell — a meter or a clip's picture reads as
//! one surface, which is what the window can do better than a terminal.
//! Box drawing is the same idea, in [`crate::lines`].

/// A coverage picture: 0 is clear, 255 is the text's colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Bitmap {
    pub fn new(w: u32, h: u32) -> Self {
        Self { w, h, px: vec![0; (w * h) as usize] }
    }

    pub fn at(&self, x: u32, y: u32) -> u8 {
        self.px[(y * self.w + x) as usize]
    }

    /// Cover the pixels `x0..x1` × `y0..y1` at `alpha`, clipped to the
    /// picture.
    pub fn fill(&mut self, (x0, y0): (u32, u32), (x1, y1): (u32, u32), alpha: u8) {
        for y in y0.min(self.h)..y1.min(self.h) {
            for x in x0.min(self.w)..x1.min(self.w) {
                let p = &mut self.px[(y * self.w + x) as usize];
                *p = (*p).max(alpha);
            }
        }
    }

    /// Cover what `inside` says is inside, smoothed at the edges by
    /// looking four by four times within each pixel. `inside` is asked in
    /// pixels, fractions included.
    pub fn paint(&mut self, inside: impl Fn(f32, f32) -> bool) {
        const N: u32 = 4;
        for y in 0..self.h {
            for x in 0..self.w {
                let mut hits = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let fx = x as f32 + (sx as f32 + 0.5) / N as f32;
                        let fy = y as f32 + (sy as f32 + 0.5) / N as f32;
                        hits += u32::from(inside(fx, fy));
                    }
                }
                let alpha = (hits * 255 / (N * N)) as u8;
                let p = &mut self.px[(y * self.w + x) as usize];
                *p = (*p).max(alpha);
            }
        }
    }
}

/// Where the `i`th of `parts` splits `len` pixels: the same rounding for
/// every picture, so halves, quarters and eighths line up with each other.
pub fn split(len: u32, i: u32, parts: u32) -> u32 {
    (len * i + parts / 2) / parts
}

/// A block element (U+2580–U+259F) at `w`×`h`, or `None` for anything else.
pub fn block(c: char, w: u32, h: u32) -> Option<Bitmap> {
    let code = c as u32;
    if !(0x2580..=0x259f).contains(&code) {
        return None;
    }
    let mut b = Bitmap::new(w, h);
    let (mx, my) = (split(w, 1, 2), split(h, 1, 2));
    // Quadrants: upper left, upper right, lower left, lower right.
    let quads = |b: &mut Bitmap, q: [bool; 4]| {
        let spots = [((0, 0), (mx, my)), ((mx, 0), (w, my)), ((0, my), (mx, h)), ((mx, my), (w, h))];
        for (on, (from, to)) in q.into_iter().zip(spots) {
            if on {
                b.fill(from, to, 255);
            }
        }
    };
    match code {
        0x2580 => b.fill((0, 0), (w, my), 255),
        // Lower one eighth to seven eighths, then the full block — their
        // tops measured from the top, as the upper half's bottom is.
        0x2581..=0x2588 => b.fill((0, split(h, 8 - (code - 0x2580), 8)), (w, h), 255),
        // Left seven eighths down to one eighth.
        0x2589..=0x258f => b.fill((0, 0), (split(w, 8 - (code - 0x2588), 8), h), 255),
        0x2590 => b.fill((mx, 0), (w, h), 255),
        // Shades: an even tint, where a font dithers.
        0x2591 => b.fill((0, 0), (w, h), 64),
        0x2592 => b.fill((0, 0), (w, h), 128),
        0x2593 => b.fill((0, 0), (w, h), 191),
        0x2594 => b.fill((0, 0), (w, split(h, 1, 8)), 255),
        0x2595 => b.fill((split(w, 7, 8), 0), (w, h), 255),
        0x2596 => quads(&mut b, [false, false, true, false]),
        0x2597 => quads(&mut b, [false, false, false, true]),
        0x2598 => quads(&mut b, [true, false, false, false]),
        0x2599 => quads(&mut b, [true, false, true, true]),
        0x259a => quads(&mut b, [true, false, false, true]),
        0x259b => quads(&mut b, [true, true, true, false]),
        0x259c => quads(&mut b, [true, true, false, true]),
        0x259d => quads(&mut b, [false, true, false, false]),
        0x259e => quads(&mut b, [false, true, true, false]),
        _ => quads(&mut b, [false, true, true, true]),
    }
    Some(b)
}

/// A braille pattern (U+2800–U+28FF) at `w`×`h`: two columns of four dots,
/// each dot centred in its own eighth of the cell, so the dots keep one
/// pitch from cell to cell.
pub fn braille(c: char, w: u32, h: u32) -> Option<Bitmap> {
    let code = c as u32;
    if !(0x2800..=0x28ff).contains(&code) {
        return None;
    }
    let bits = code - 0x2800;
    let mut b = Bitmap::new(w, h);
    // Unicode's dot numbering: 1 2 3 down the left, 4 5 6 down the right,
    // then 7 and 8 under them.
    const DOTS: [(u32, u32); 8] = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)];
    let pitch = (w as f32 / 2.0).min(h as f32 / 4.0);
    let radius = (pitch * 0.36).max(0.6);
    for (bit, (col, row)) in DOTS.into_iter().enumerate() {
        if bits & (1 << bit) == 0 {
            continue;
        }
        let cx = (split(w, col, 2) + split(w, col + 1, 2)) as f32 / 2.0;
        let cy = (split(h, row, 4) + split(h, row + 1, 4)) as f32 / 2.0;
        b.paint(|x, y| (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius);
    }
    Some(b)
}

/// `∿`, the LFO's mark, which neither bundled face has: one period of a
/// sine across the cell, in a line as thick as box drawing's.
pub fn wave(c: char, w: u32, h: u32) -> Option<Bitmap> {
    if c != '\u{223f}' {
        return None;
    }
    let mut b = Bitmap::new(w, h);
    let (wf, cy) = (w as f32, h as f32 * 0.5);
    let amplitude = (wf * 0.22).min(h as f32 * 0.2);
    let half = ((w + 4) / 8).max(1) as f32 * 0.6;
    let k = std::f32::consts::TAU / wf;
    b.paint(|x, y| {
        let slope = amplitude * k * (k * x).cos();
        (y - (cy - amplitude * (k * x).sin())).abs() / (1.0 + slope * slope).sqrt() <= half
    });
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_is_drawn_up_then_down() {
        let b = wave('∿', 16, 32).unwrap();
        let ink_row = |x: u32| (0..b.h).find(|&y| b.at(x, y) > 128);
        assert!(ink_row(4).unwrap() < ink_row(12).unwrap(), "the crest before the trough");
        assert!(wave('~', 16, 32).is_none());
    }

    fn covered(b: &Bitmap) -> usize {
        b.px.iter().filter(|&&p| p == 255).count()
    }

    /// The full block leaves no pixel of its cell uncovered, at any size:
    /// that is what lets a row of them read as one bar.
    #[test]
    fn the_full_block_fills_every_pixel() {
        for (w, h) in [(8, 18), (16, 35), (7, 15), (1, 1)] {
            let b = block('█', w, h).unwrap();
            assert_eq!(covered(&b), (w * h) as usize, "{w}x{h}");
        }
    }

    /// Two halves, or four quadrants, make the whole block with nothing
    /// over or under: the split is shared.
    #[test]
    fn halves_and_quadrants_tile_the_cell() {
        let (w, h) = (9, 19);
        let top = block('▀', w, h).unwrap();
        let bottom = block('▄', w, h).unwrap();
        for i in 0..(w * h) as usize {
            assert_eq!(u16::from(top.px[i]) + u16::from(bottom.px[i]), 255, "pixel {i}");
        }
        let left = block('▌', w, h).unwrap();
        let right = block('▐', w, h).unwrap();
        for i in 0..(w * h) as usize {
            assert_eq!(u16::from(left.px[i]) + u16::from(right.px[i]), 255, "pixel {i}");
        }
        let (a, b) = (block('▘', w, h).unwrap(), block('▟', w, h).unwrap());
        for i in 0..(w * h) as usize {
            assert_eq!(u16::from(a.px[i]) + u16::from(b.px[i]), 255, "pixel {i}");
        }
    }

    /// The eighths rise from the bottom a step at a time, the last of them
    /// the whole cell: a meter's top is where the level is.
    #[test]
    fn the_eighths_climb_evenly() {
        let (w, h) = (8, 16);
        let heights: Vec<usize> = "▁▂▃▄▅▆▇█".chars().map(|c| covered(&block(c, w, h).unwrap()) / w as usize).collect();
        assert_eq!(heights, vec![2, 4, 6, 8, 10, 12, 14, 16]);
        assert_eq!(covered(&block('▏', w, h).unwrap()), h as usize, "one eighth of eight is a column");
    }

    #[test]
    fn shades_are_an_even_tint() {
        let b = block('▒', 8, 16).unwrap();
        assert!(b.px.iter().all(|&p| p == 128));
    }

    /// The empty pattern is empty, and each dot lands in its own eighth of
    /// the cell, where Unicode numbers it.
    #[test]
    fn braille_dots_sit_where_they_are_numbered() {
        let (w, h) = (16, 32);
        assert!(braille('⠀', w, h).unwrap().px.iter().all(|&p| p == 0));
        let dot1 = braille('⠁', w, h).unwrap();
        assert!(dot1.at(4, 4) > 200, "dot 1 is at the top left");
        assert_eq!(dot1.at(12, 4), 0);
        let dot8 = braille('\u{2880}', w, h).unwrap();
        assert!(dot8.at(12, 28) > 200, "dot 8 is at the bottom right");
        assert_eq!(dot8.at(4, 28), 0);
    }

    /// Dots keep one pitch across the border between two cells: the gap
    /// from the right column to the next cell's left column is the gap
    /// between a cell's own two columns.
    #[test]
    fn braille_keeps_its_pitch_from_cell_to_cell() {
        let (w, h) = (16, 32);
        let full = braille('⣿', w, h).unwrap();
        let centres: Vec<f32> = (0..w)
            .filter(|&x| full.at(x, 4) > 0)
            .map(|x| x as f32)
            .collect::<Vec<_>>()
            .chunk_by(|a, b| b - a <= 1.0)
            .map(|run| run.iter().sum::<f32>() / run.len() as f32)
            .collect();
        assert_eq!(centres.len(), 2);
        let inside = centres[1] - centres[0];
        let across = centres[0] + w as f32 - centres[1];
        assert!((inside - across).abs() < 0.01, "{inside} inside a cell, {across} across cells");
        assert!(full.px.contains(&0), "dots, not a block");
    }

    #[test]
    fn other_characters_are_the_fonts() {
        assert!(block('a', 8, 16).is_none());
        assert!(braille('─', 8, 16).is_none());
    }
}
