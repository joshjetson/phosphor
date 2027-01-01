//! The bundled fonts, and a cell's symbol turned into its picture.
//!
//! JetBrains Mono (SIL Open Font License) is the face, regular and bold.
//! What it has no glyph for falls back to DejaVu Sans Mono (the Bitstream
//! Vera licence, free to bundle), which covers the arrows, the music signs
//! and the odd symbols Phosphor uses. Blocks, braille and box drawing are
//! drawn, not taken from either (see [`crate::sprites`]).

use ab_glyph::{Font, FontRef, GlyphId, PxScale};

use crate::grid::{CellSize, Metrics};
use crate::sprites::{self, Bitmap};

const REGULAR: &[u8] = include_bytes!("../fonts/JetBrainsMono-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../fonts/JetBrainsMono-Bold.ttf");
const FALLBACK: &[u8] = include_bytes!("../fonts/DejaVuSansMono.ttf");

/// How a symbol is drawn besides its character: the bits of
/// [`Style::index`] pick one of four pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
}

impl Style {
    pub fn index(self) -> usize {
        usize::from(self.bold) | usize::from(self.italic) << 1
    }
}

/// How far an italic leans: a fifth of a pixel over for each pixel up.
const SLANT: f32 = 0.2;

pub struct Fonts {
    regular: FontRef<'static>,
    bold: FontRef<'static>,
    fallback: FontRef<'static>,
}

impl Fonts {
    pub fn bundled() -> Self {
        let load = |bytes: &'static [u8]| FontRef::try_from_slice(bytes).expect("a bundled font reads");
        Self { regular: load(REGULAR), bold: load(BOLD), fallback: load(FALLBACK) }
    }

    /// The face's measurements at `px` pixels to the em.
    pub fn metrics(&self, px: f32) -> Metrics {
        let font = &self.regular;
        let per_unit = px / font.units_per_em().unwrap_or(1000.0);
        Metrics {
            advance: font.h_advance_unscaled(font.glyph_id('M')) * per_unit,
            ascent: font.ascent_unscaled() * per_unit,
            descent: font.descent_unscaled() * per_unit,
            line_gap: font.line_gap_unscaled() * per_unit,
        }
    }

    /// Whether any bundled face has a glyph for `c`.
    #[cfg(test)]
    pub fn has(&self, c: char) -> bool {
        [&self.regular, &self.fallback].iter().any(|f| f.glyph_id(c) != GlyphId(0))
    }

    /// The picture of `symbol` in a cell of `cell`, `cells` wide, at `px`
    /// pixels to the em.
    pub fn draw(&self, symbol: &str, style: Style, cell: CellSize, cells: u32, px: f32) -> Bitmap {
        let w = cell.w * cells;
        let Some(c) = symbol.chars().next() else { return Bitmap::new(w, cell.h) };
        let drawn = sprites::block(c, cell.w, cell.h)
            .or_else(|| sprites::braille(c, cell.w, cell.h))
            .or_else(|| crate::lines::box_drawing(c, cell.w, cell.h))
            .or_else(|| sprites::wave(c, cell.w, cell.h));
        if let Some(bitmap) = drawn {
            return bitmap;
        }
        let wanted = if style.bold { &self.bold } else { &self.regular };
        let (font, faux_bold) = [(wanted, false), (&self.regular, style.bold), (&self.fallback, style.bold)]
            .into_iter()
            .find(|(f, _)| f.glyph_id(c) != GlyphId(0))
            .unwrap_or((wanted, false));
        let mut bitmap = outline(font, c, w, cell, px);
        if faux_bold {
            embolden(&mut bitmap);
        }
        if style.italic {
            lean(&mut bitmap, cell.baseline);
        }
        bitmap
    }
}

/// `c` from `font` at `px` to the em, on the cell's baseline. A glyph wider
/// than its cells (a fallback face's, now and then) is narrowed to fit;
/// one narrower is centred.
fn outline(font: &FontRef<'static>, c: char, w: u32, cell: CellSize, px: f32) -> Bitmap {
    let mut bitmap = Bitmap::new(w, cell.h);
    let id = font.glyph_id(c);
    let units = font.units_per_em().unwrap_or(1000.0);
    let mut em = px;
    let advance = font.h_advance_unscaled(id) * em / units;
    if advance > w as f32 + 0.5 {
        em *= w as f32 / advance;
    }
    let advance = font.h_advance_unscaled(id) * em / units;
    let x = ((w as f32 - advance) / 2.0).max(0.0);
    let scale = PxScale::from(em * font.height_unscaled() / units);
    let glyph = id.with_scale_and_position(scale, ab_glyph::point(x, cell.baseline as f32));
    if let Some(outlined) = font.outline_glyph(glyph) {
        let bounds = outlined.px_bounds();
        outlined.draw(|gx, gy, coverage| {
            let (bx, by) = (bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32);
            if bx >= 0 && by >= 0 && (bx as u32) < bitmap.w && (by as u32) < bitmap.h {
                let at = (by as u32 * bitmap.w + bx as u32) as usize;
                bitmap.px[at] = bitmap.px[at].max((coverage.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        });
    }
    bitmap
}

/// Bold where the face has none: the picture again, a pixel to the right.
fn embolden(b: &mut Bitmap) {
    for y in 0..b.h {
        for x in (1..b.w).rev() {
            let left = b.at(x - 1, y);
            let at = (y * b.w + x) as usize;
            b.px[at] = b.px[at].max(left);
        }
    }
}

/// Italic, which the bundled faces do not carry: each row shifted right by
/// how far it is above the baseline.
fn lean(b: &mut Bitmap, baseline: u32) {
    for y in 0..b.h {
        let shift = ((baseline as f32 - y as f32) * SLANT).round() as i32;
        if shift == 0 {
            continue;
        }
        let row: Vec<u8> = (0..b.w).map(|x| b.at(x, y)).collect();
        for x in 0..b.w as i32 {
            let from = x - shift;
            b.px[(y * b.w) as usize + x as usize] = if from >= 0 && from < b.w as i32 { row[from as usize] } else { 0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character Phosphor's screens use outside blocks, braille and
    /// box drawing (gathered from its source), so that none of them is
    /// ever an empty box in the window.
    const USED: &str = "°±²³µ·¹»¼½¾×éñøùΔ–—“”•…‹›‼⅓⅔←↑→↓↔↗↘↩↺↻−∞∿≡⌝⌞⌫⏎■▲▴▶▸▼▾◀◂◆◇◉○◎●◑◔◕◖◦◷★♩♪♭♯⚠✂✓✕╔╗╚╝║";

    #[test]
    fn every_symbol_the_screens_use_has_a_glyph() {
        let fonts = Fonts::bundled();
        let drawn = |c: char| sprites::wave(c, 8, 16).is_some();
        let missing: String = USED.chars().filter(|&c| !fonts.has(c) && !drawn(c)).collect();
        assert!(missing.is_empty(), "no glyph for {missing}");
        assert!((' '..='~').all(|c| fonts.has(c)));
    }

    fn cell(fonts: &Fonts, px: f32) -> CellSize {
        CellSize::from_metrics(fonts.metrics(px))
    }

    #[test]
    fn a_letter_is_drawn_inside_its_cell() {
        let fonts = Fonts::bundled();
        let cell = cell(&fonts, 26.0);
        let b = fonts.draw("M", Style::default(), cell, 1, 26.0);
        assert_eq!((b.w, b.h), (cell.w, cell.h));
        let ink: u32 = b.px.iter().map(|&p| u32::from(p)).sum();
        assert!(ink > 0);
        // Nothing of an M hangs below the baseline.
        assert!((cell.baseline + 1..cell.h).all(|y| (0..cell.w).all(|x| b.at(x, y) == 0)));
        assert!(fonts.draw(" ", Style::default(), cell, 1, 26.0).px.iter().all(|&p| p == 0));
    }

    #[test]
    fn bold_has_more_ink_and_italic_leans() {
        let fonts = Fonts::bundled();
        let cell = cell(&fonts, 26.0);
        let ink = |b: &Bitmap| b.px.iter().map(|&p| u32::from(p)).sum::<u32>();
        let plain = fonts.draw("l", Style::default(), cell, 1, 26.0);
        let bold = fonts.draw("l", Style { bold: true, italic: false }, cell, 1, 26.0);
        assert!(ink(&bold) > ink(&plain));
        let italic = fonts.draw("l", Style { bold: false, italic: true }, cell, 1, 26.0);
        assert_ne!(italic, plain);
    }

    /// A symbol only the fallback face has still fits its cell.
    #[test]
    fn a_fallback_glyph_fits_the_cell() {
        let fonts = Fonts::bundled();
        let cell = cell(&fonts, 26.0);
        let b = fonts.draw("♪", Style::default(), cell, 1, 26.0);
        assert!(b.px.iter().any(|&p| p > 0));
        assert_eq!(b.w, cell.w);
    }

    #[test]
    fn blocks_are_drawn_not_typeset() {
        let fonts = Fonts::bundled();
        let cell = cell(&fonts, 26.0);
        assert!(fonts.draw("█", Style::default(), cell, 1, 26.0).px.iter().all(|&p| p == 255));
    }
}
