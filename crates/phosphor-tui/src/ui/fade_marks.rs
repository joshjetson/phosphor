//! UI rendering: an audio clip's fades over its waveform — the waveform
//! tapered by the fade's gain, as every DAW draws it, and the curve itself
//! in braille from the bottom corner up to the top, so its shape reads at
//! a glance. A crossfade draws both its curves across the seam: an X.
//!
//! Where a fade sits comes from `audio_fade::drawn`, which asks the
//! engine's own arithmetic: the curve drawn is the curve heard.

use super::kit::plot::{braille_bit, braille_char, is_braille};
use super::*;
use phosphor_app::state::audio_fade::DrawnFade;

/// A clip's fade-in and fade-out as drawn.
pub(crate) type Fades = (Option<DrawnFade>, Option<DrawnFade>);

/// The gain the fades put on the clip's sound at `tick`.
pub(super) fn gain(fades: &Fades, tick: i64) -> f32 {
    let rise = fades.0.map_or(1.0, |r| if tick >= r.to { 1.0 } else { r.shape.rise(r.through(tick)) });
    let fall = fades.1.map_or(1.0, |f| if tick <= f.from { 1.0 } else { f.shape.fall(f.through(tick)) });
    rise * fall
}

/// The curves of `fades` as braille dots, `rows` cells tall across `w`
/// columns of `view`: for each half cell inside a fade, one dot at the
/// height of its gain — the bottom row silent, the top whole.
pub(super) fn curve_dots(view: &LaneWindow, fades: &Fades, w: usize, rows: usize) -> Vec<Vec<u8>> {
    let mut dots = vec![vec![0u8; w]; rows];
    let top = (rows * 4).saturating_sub(1);
    curve_points(view, fades, w * 2, |_, half, gain| {
        let level = (gain * top as f32).round() as usize;
        let dot_row = top - level.min(top);
        dots[dot_row / 4][half / 2] |= braille_bit(dot_row % 4, half % 2 == 1);
    });
    dots
}

/// The curves of `fades` across `columns` columns of `view`: `each(curve,
/// column, gain)` for every column inside a fade — the fade-in's curve 0,
/// the fade-out's 1 — with its gain at the column's middle. The one
/// reading of the curves the dots and a window's pixels both draw.
pub(super) fn curve_points(view: &LaneWindow, fades: &Fades, columns: usize, mut each: impl FnMut(usize, usize, f32)) {
    let mut plot = |curve: usize, fade: &DrawnFade, gain: &dyn Fn(f32) -> f32| {
        for column in 0..columns {
            let tick = (view.tick_at(column, columns) + view.tick_at(column + 1, columns)) / 2;
            if tick < fade.lo || tick > fade.hi {
                continue;
            }
            each(curve, column, gain(fade.through(tick)));
        }
    };
    if let Some(rise) = &fades.0 {
        plot(0, rise, &|x| rise.shape.rise(x));
    }
    if let Some(fall) = &fades.1 {
        plot(1, fall, &|x| fall.shape.fall(x));
    }
}

/// Lay `dots` over the lanes' `grid` in `ink`, keeping each cell's ground
/// and whatever braille is already there.
pub(super) fn overlay(grid: &mut [Vec<(char, Style)>], dots: &[Vec<u8>], ink: Color) {
    for (row, line) in grid.iter_mut().zip(dots) {
        for (cell, &bits) in row.iter_mut().zip(line) {
            // The clip's number and its start edge stay readable over it.
            if bits == 0 || !(cell.0 == ' ' || is_braille(cell.0)) {
                continue;
            }
            let under = if is_braille(cell.0) { cell.0 as u32 - 0x2800 } else { 0 };
            let bg = cell.1.bg.unwrap_or(theme::bg_val());
            *cell = (braille_char(bits | under as u8), Style::default().fg(ink).bg(bg));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::fade::FadeShape;
    use phosphor_core::tempo_map::TempoMap;
    use phosphor_core::transport::Transport;

    /// A crossfade draws as an X: one curve whole at the left end and
    /// silent at the right, the other the other way round.
    #[test]
    fn a_crossfade_is_drawn_as_an_x() {
        let view = TimelineView { first_bar: 0, bars: 1 }.window(&TempoMap::constant(12_000));
        let fade = DrawnFade { from: 0, to: 4 * Transport::PPQ, shape: FadeShape::Linear, lo: 0, hi: 4 * Transport::PPQ };
        let dots = curve_dots(&view, &(Some(fade), Some(fade)), 8, 2);
        let lit = |row: usize, cell: usize| dots[row][cell] != 0;
        assert!(lit(0, 0) && lit(1, 0) && lit(0, 7) && lit(1, 7), "{dots:?}");
        // A plain fade-in alone: low on the left, high on the right.
        let dots = curve_dots(&view, &(Some(fade), None), 8, 2);
        assert!(dots[1][0] != 0 && dots[0][0] == 0 && dots[0][7] != 0 && dots[1][7] == 0, "{dots:?}");
    }
}
