//! The window's arithmetic: how big a cell is in pixels, how many fit, and
//! which cell a pixel is in. Everything here is in device pixels — the
//! screen's own, twice the points on a Retina display — so that a cell is a
//! whole number of them and the screen's cells tile with no seams.

/// The smallest screen Phosphor draws for, in cells: the window will not be
/// made smaller than this.
pub const MIN_COLS: u16 = 60;
pub const MIN_ROWS: u16 = 16;

/// The text size, in points, on a first run and after Cmd+0.
pub const DEFAULT_POINTS: f32 = 13.0;
/// How far the size keys go.
pub const MIN_POINTS: f32 = 8.0;
pub const MAX_POINTS: f32 = 40.0;

/// A cell's size and where the text's baseline sits in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSize {
    pub w: u32,
    pub h: u32,
    /// From the cell's top down to the baseline.
    pub baseline: u32,
}

/// What a font measures at one size, in device pixels — the inputs of
/// [`CellSize::from_metrics`], kept apart so the rounding can be tested
/// without a font.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// How far one character moves the pen.
    pub advance: f32,
    /// Above the baseline (positive) and below it (negative).
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
}

impl CellSize {
    /// Whole pixels, so every cell starts on a pixel. The width is the
    /// advance rounded; the height the whole line, rounded up so nothing
    /// is clipped, with what rounding added shared above and below.
    pub fn from_metrics(m: Metrics) -> Self {
        let w = m.advance.round().max(1.0) as u32;
        let line = m.ascent - m.descent + m.line_gap;
        let h = line.ceil().max(1.0) as u32;
        let spare = h as f32 - (m.ascent - m.descent);
        let baseline = (m.ascent + spare / 2.0).round().clamp(1.0, h as f32) as u32;
        Self { w, h, baseline }
    }
}

/// The text size in device pixels for `points` on a display of `scale`.
pub fn pixels(points: f32, scale: f64) -> f32 {
    (points as f64 * scale) as f32
}

/// How many cells fit in a window of `inner` device pixels: whole cells
/// only, never none. The window's minimum size keeps it at 60×16 or more;
/// a smaller answer is only ever seen for the moment a size key takes.
pub fn grid(inner: (u32, u32), cell: CellSize) -> (u16, u16) {
    let cols = (inner.0 / cell.w).clamp(1, u16::MAX as u32) as u16;
    let rows = (inner.1 / cell.h).clamp(1, u16::MAX as u32) as u16;
    (cols, rows)
}

/// The least a window may be, in device pixels: 60×16 cells.
pub fn min_inner(cell: CellSize) -> (u32, u32) {
    (MIN_COLS as u32 * cell.w, MIN_ROWS as u32 * cell.h)
}

/// The window a first run opens, in device pixels: 140×42 cells, or as
/// much of the screen as 80% holds, never under the minimum.
pub fn first_inner(cell: CellSize, screen: Option<(u32, u32)>) -> (u32, u32) {
    let (mut cols, mut rows) = (140u32, 42u32);
    if let Some((sw, sh)) = screen {
        cols = cols.min(sw * 4 / 5 / cell.w);
        rows = rows.min(sh * 4 / 5 / cell.h);
    }
    (cols.max(MIN_COLS as u32) * cell.w, rows.max(MIN_ROWS as u32) * cell.h)
}

/// The cell a pointer at `at` (device pixels from the window's top left)
/// is over, held inside the grid: a drag that leaves the window keeps to
/// its edge, as a terminal's does.
pub fn cell_at(at: (f64, f64), cell: CellSize, grid: (u16, u16)) -> (u16, u16) {
    let col = (at.0 / cell.w as f64).floor().clamp(0.0, grid.0.saturating_sub(1) as f64);
    let row = (at.1 / cell.h as f64).floor().clamp(0.0, grid.1.saturating_sub(1) as f64);
    (col as u16, row as u16)
}

/// One step of the size keys: a point at a time, inside the limits.
pub fn step_points(points: f32, bigger: bool) -> f32 {
    let next = if bigger { points.round() + 1.0 } else { points.round() - 1.0 };
    next.clamp(MIN_POINTS, MAX_POINTS)
}

/// A remembered size, held inside the limits whatever the file says.
pub fn saved_points(value: Option<f64>) -> f32 {
    value.filter(|v| v.is_finite()).map_or(DEFAULT_POINTS, |v| (v as f32).clamp(MIN_POINTS, MAX_POINTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// JetBrains Mono at 13 px: 600/1000 advance, 1020 up, 300 down.
    fn at(px: f32) -> Metrics {
        Metrics { advance: 0.6 * px, ascent: 1.02 * px, descent: -0.3 * px, line_gap: 0.0 }
    }

    #[test]
    fn a_cell_is_whole_pixels_and_holds_the_line() {
        let cell = CellSize::from_metrics(at(13.0));
        assert_eq!((cell.w, cell.h), (8, 18));
        assert!(cell.baseline as f32 >= 1.02 * 13.0 - 0.5, "the ascent fits above the baseline");
        assert!((cell.h - cell.baseline) as f32 >= 0.3 * 13.0 - 0.5, "the descent fits below it");
    }

    /// A Retina display has twice the pixels, so twice the cell — rounded
    /// once at the larger size, not doubled after rounding.
    #[test]
    fn hidpi_measures_at_the_screens_own_pixels() {
        let one = CellSize::from_metrics(at(pixels(13.0, 1.0)));
        let two = CellSize::from_metrics(at(pixels(13.0, 2.0)));
        assert_eq!((two.w, two.h), (16, 35));
        assert!(two.w <= one.w * 2 && two.h <= one.h * 2);
        assert_eq!(pixels(13.0, 1.5), 19.5);
    }

    #[test]
    fn the_grid_is_whole_cells() {
        let cell = CellSize { w: 8, h: 18, baseline: 14 };
        assert_eq!(grid((800, 600), cell), (100, 33));
        assert_eq!(grid((807, 611), cell), (100, 33), "a part cell is not a cell");
        assert_eq!(grid((0, 0), cell), (1, 1), "never no screen at all");
    }

    #[test]
    fn the_minimum_is_sixty_by_sixteen() {
        let cell = CellSize { w: 8, h: 18, baseline: 14 };
        assert_eq!(min_inner(cell), (480, 288));
        assert_eq!(grid(min_inner(cell), cell), (MIN_COLS, MIN_ROWS));
    }

    #[test]
    fn a_first_window_fits_the_screen() {
        let cell = CellSize { w: 8, h: 18, baseline: 14 };
        assert_eq!(first_inner(cell, None), (140 * 8, 42 * 18));
        let (w, h) = first_inner(cell, Some((1280, 800)));
        assert!(w <= 1024 && h <= 640);
        assert_eq!(grid((w, h), cell), (128, 35));
        // A tiny screen still gets the smallest Phosphor draws.
        assert_eq!(grid(first_inner(cell, Some((300, 200))), cell), (MIN_COLS, MIN_ROWS));
    }

    #[test]
    fn a_pixel_is_in_the_cell_it_lands_on() {
        let cell = CellSize { w: 8, h: 18, baseline: 14 };
        let g = (100, 33);
        assert_eq!(cell_at((0.0, 0.0), cell, g), (0, 0));
        assert_eq!(cell_at((7.9, 17.9), cell, g), (0, 0));
        assert_eq!(cell_at((8.0, 18.0), cell, g), (1, 1));
        assert_eq!(cell_at((-40.0, -3.0), cell, g), (0, 0), "a drag out of the window keeps to its edge");
        assert_eq!(cell_at((5000.0, 5000.0), cell, g), (99, 32));
    }

    #[test]
    fn the_size_keys_step_a_point_and_stop_at_the_ends() {
        assert_eq!(step_points(13.0, true), 14.0);
        assert_eq!(step_points(13.0, false), 12.0);
        assert_eq!(step_points(MAX_POINTS, true), MAX_POINTS);
        assert_eq!(step_points(MIN_POINTS, false), MIN_POINTS);
        assert_eq!(step_points(13.4, true), 14.0, "a fraction from the file steps to a whole size");
    }

    #[test]
    fn a_saved_size_is_kept_inside_the_limits() {
        assert_eq!(saved_points(None), DEFAULT_POINTS);
        assert_eq!(saved_points(Some(18.0)), 18.0);
        assert_eq!(saved_points(Some(400.0)), MAX_POINTS);
        assert_eq!(saved_points(Some(-3.0)), MIN_POINTS);
        assert_eq!(saved_points(Some(f64::NAN)), DEFAULT_POINTS);
    }
}
