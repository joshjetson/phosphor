//! The pictures a panel draws beside its knobs: an envelope, a filter's
//! response, an LFO's wave, an oscillator's wave and an FM algorithm here;
//! a wavetable in
//! [`table`]; a compressor's transfer curve, the gain it has been taking
//! off, a tape's loop, a delay's repeats and a reverb's decay in [`fx`].
//!
//! Each is computed from the same arithmetic the sound is — the synth's
//! envelope and ladder in closed form, the compressor's static curve, the
//! LFO's own shape function — the way the EQ's curve is drawn from the EQ's
//! design. A picture that is a sketch of the sound rather than the sound is
//! one a player learns to stop believing, so the one picture that has to be
//! a sketch, the reverb's, says so on it. Each draws into any rectangle, so
//! a panel's small picture, a device face's big one and a chain tile's
//! thumbnail are the same code.

pub(crate) mod fx;
pub(crate) mod signal;
pub(crate) mod smooth;
pub(crate) mod smooth_fm;
pub(crate) mod smooth_fx;
pub(crate) mod sweeps;
pub(crate) mod table;

use phosphor_app::device::env_picture::EnvLayout;
use phosphor_dsp::synth::EnvShape;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::plot::{hz_at, hz_frac, plot, Dots};
use super::{put_char, put_str};
use crate::pixels::{self, Takes};
use crate::theme::{self, blend, lighten};

/// A vertical rule down `area` at column `x`, under whatever is drawn later.
fn rule(buf: &mut Buffer, area: Rect, x: u16, ch: char, fg: Color) {
    for y in area.top()..area.bottom() {
        put_char(buf, x, y, ch, Style::default().fg(fg).bg(theme::bg_val()));
    }
}

/// A bright dot on a curve: where a held voice, the live input or the LFO
/// is right now.
fn marker(buf: &mut Buffer, area: Rect, x_frac: f64, y_frac: f64) {
    let (x, y) = cell_at(area, x_frac, y_frac);
    if buf.area.contains((x, y).into()) {
        let c = &mut buf[(x, y)];
        c.set_char('\u{25CF}').set_fg(theme::playhead_fg());
        c.modifier.insert(Modifier::BOLD);
    }
}

/// The cell `x_frac` across and `y_frac` up `area`, both 0..1: where a
/// marker drawn there stands, and where a handle there is held.
pub(crate) fn cell_at(area: Rect, x_frac: f64, y_frac: f64) -> (u16, u16) {
    let x = area.x + (x_frac.clamp(0.0, 1.0) * f64::from(area.width.saturating_sub(1))).round() as u16;
    let y = area.y + ((1.0 - y_frac.clamp(0.0, 1.0)) * f64::from(area.height.saturating_sub(1))).round() as u16;
    (x, y)
}

/// The cell of a braille curve drawn over `area` where it passes `x_frac`
/// across at `y_frac` up, both 0..1, by the curve's own dot arithmetic
/// (`plot::sample`): where a handle on the curve is held, so the cell a
/// terminal shows the line in is the cell a click on it takes.
pub(crate) fn curve_cell(area: Rect, x_frac: f64, y_frac: f64) -> (u16, u16) {
    let (dw, dh) = (f64::from(area.width.max(1)) * 2.0, f64::from(area.height.max(1)) * 4.0);
    let dot_x = (x_frac.clamp(0.0, 1.0) * (dw - 1.0)).round() as u16;
    let dot_y = ((1.0 - y_frac.clamp(0.0, 1.0)) * (dh - 1.0)) as u16;
    (area.x + dot_x / 2, area.y + dot_y / 4)
}

/// Labelled gridlines at fractions of the height (0 at the bottom).
fn grid(buf: &mut Buffer, area: Rect, label_w: u16, rows: &[(f64, &str)]) {
    for (f, label) in rows {
        let y = area.y + ((1.0 - f) * f64::from(area.height.saturating_sub(1))).round() as u16;
        for x in area.x + label_w..area.right() {
            put_char(buf, x, y, '\u{2508}', Style::default().fg(theme::grid_minor()).bg(theme::bg_val()));
        }
        put_str(buf, area.x, y, label, theme::dim());
    }
}

/// Room for a picture: a plot needs a few cells each way to mean anything.
fn too_small(area: Rect, w: u16, h: u16) -> bool {
    area.width < w || area.height < h
}

/// Whether there is room for a labelled picture (axis words, gridlines) or
/// only for the line itself — a thumbnail in a chain tile.
fn labelled(area: Rect) -> bool {
    area.width >= 16 && area.height >= 5
}

// ── Envelope ──

pub(crate) use phosphor_app::device::env_picture::Stage;

/// An envelope to time scale, with a stretch of held key in the middle so
/// the sustain has somewhere to be (see [`EnvLayout`]). `hot` is the stage
/// under the cursor, drawn in the accent; `live` is how far through the
/// drawing a sounding voice is, 0..1, marked on the curve. Answers the
/// cells of its four handles — the attack's top, each end of the sustain,
/// the release's end — on a picture big enough to be labelled.
pub(crate) fn envelope(buf: &mut Buffer, area: Rect, shape: &EnvShape, ink: Color, hot: Option<Stage>, live: Option<f64>) -> Option<[(u16, u16); 4]> {
    if too_small(area, 4, 2) {
        return None;
    }
    let words = labelled(area);
    let plot_area = if words { Rect { height: area.height - 1, ..area } } else { area };
    let layout = EnvLayout::of(shape);
    // A hold at the top of the attack is drawn inside the attack's stretch.
    let bounds = layout.bounds;
    let level = |x: f64| Some(layout.height(x));
    let glow = words.then(|| blend(theme::bg_val(), ink, 35));
    let ys = plot(buf, plot_area, &level, Style::default().fg(ink), glow);
    let accent = theme::glow().accent;
    if let Some(stage) = hot {
        let i = stage as usize;
        let (a, b) = (bounds[i], bounds[i + 1]);
        let span = (ys.len().max(2) - 1) as f64;
        let only: Vec<Option<f32>> =
            ys.iter().enumerate().map(|(x, y)| y.filter(|_| (a..=b).contains(&(x as f64 / span)))).collect();
        let mut dots = Dots::new(usize::from(plot_area.width), usize::from(plot_area.height));
        dots.curve(&only, Style::default().fg(accent).add_modifier(Modifier::BOLD), 2);
        dots.blit(buf, plot_area.x, plot_area.y);
    }
    if words {
        for (i, name) in ["A", "D", "S", "R"].iter().enumerate() {
            let x = area.x + ((bounds[i] + bounds[i + 1]) / 2.0 * f64::from(area.width)) as u16;
            let lit = hot.is_some_and(|s| s as usize == i);
            put_str(buf, x.min(area.right() - 1), area.bottom() - 1, name, if lit { Style::default().fg(accent).bg(theme::bg_val()) } else { theme::dim() });
        }
    }
    if let Some(t) = live {
        marker(buf, plot_area, t, level(t).unwrap_or(0.0));
    }
    pixels::add(buf, plot_area, Takes::Plot, |pen| smooth::envelope(pen, plot_area, &layout, ink, hot, live));
    // Where the window draws its handles: each stage's end, on the line.
    words.then(|| [1, 2, 3, 4].map(|i| curve_cell(plot_area, bounds[i], layout.height(bounds[i]))))
}

// ── Filter ──

/// The window a filter is drawn in, in decibels.
const FILTER_TOP_DB: f64 = 18.0;
const FILTER_BOTTOM_DB: f64 = -36.0;

/// A filter's response across 20 Hz to 20 kHz, `response` its level in dB
/// at a frequency, the corner marked; `hot` when a filter control is the one
/// being turned; the signal through it `behind` the curve while it plays.
/// Answers the cell of the corner's handle, where its rule meets the curve,
/// on a picture big enough to be labelled.
pub(crate) fn filter(
    buf: &mut Buffer,
    area: Rect,
    (corner_hz, response): (f64, &dyn Fn(f64) -> f64),
    ink: Color,
    hot: bool,
    behind: Option<signal::Behind<'_>>,
) -> Option<(u16, u16)> {
    // One row is enough for the line alone: a chain list's picture.
    if too_small(area, 4, 1) {
        return None;
    }
    let words = labelled(area);
    const LABEL: u16 = 4;
    let rows = if words { Rect { height: area.height - 1, ..area } } else { area };
    let plot_area = if words { Rect { x: area.x + LABEL, width: area.width - LABEL, ..rows } } else { rows };
    let frac = |db: f64| (db - FILTER_BOTTOM_DB) / (FILTER_TOP_DB - FILTER_BOTTOM_DB);
    if words {
        grid(buf, rows, LABEL, &[(frac(12.0), "+12"), (frac(0.0), "  0"), (frac(-24.0), "-24")]);
    }
    let accent = theme::glow().accent;
    if let Some(t) = hz_frac(corner_hz).filter(|_| words) {
        let x = plot_area.x + (t * f64::from(plot_area.width - 1)) as u16;
        rule(buf, plot_area, x, '\u{2502}', if hot { blend(theme::bg_val(), accent, 70) } else { lighten(theme::bg_val(), 14) });
    }
    let line = if hot { accent } else { ink };
    let curve = |x: f64| Some(frac(response(hz_at(x))));
    plot(buf, plot_area, &curve, Style::default().fg(line), words.then(|| blend(theme::bg_val(), line, 40)));
    if words {
        decade_ticks(buf, plot_area, area.bottom() - 1);
    }
    if let Some(behind) = behind {
        signal::tint(buf, plot_area, behind);
    }
    pixels::add(buf, plot_area, Takes::Plot, |pen| {
        let levels: &[f64] = if words { &[frac(12.0), frac(0.0), frac(-24.0)] } else { &[] };
        let decades = decades();
        let decades: &[f64] = if words { &decades } else { &[] };
        let corner = hz_frac(corner_hz).filter(|_| words);
        smooth::filter(pen, &smooth::FilterPicture { plot: plot_area, levels, decades, corner, line, hot, curve: &curve, behind });
    });
    // On the corner's rule, as it was drawn, at the curve's height there.
    let t = hz_frac(corner_hz).filter(|_| words)?;
    let (_, y) = curve_cell(plot_area, t, curve(t).unwrap_or(0.0));
    Some((plot_area.x + (t * f64::from(plot_area.width - 1)) as u16, y))
}

/// Where 100 Hz, 1 kHz and 10 kHz fall across a frequency axis.
pub(crate) fn decades() -> [f64; 3] {
    [100.0, 1_000.0, 10_000.0].map(|hz| hz_frac(hz).unwrap_or(0.0))
}

/// 100, 1k and 10k under a frequency axis.
pub(crate) fn decade_ticks(buf: &mut Buffer, plot_area: Rect, y: u16) {
    for (t, label) in decades().into_iter().zip(["100", "1k", "10k"]) {
        put_str(buf, plot_area.x + (t * f64::from(plot_area.width.saturating_sub(1))) as u16, y, label, theme::dim());
    }
}

// ── LFO ──

/// A wave across the area, `level` its height −1..1 at x 0..1, the middle
/// ruled, and where it is now (0..1 across the drawing) marked.
pub(crate) fn wave(buf: &mut Buffer, area: Rect, level: &dyn Fn(f64) -> f64, ink: Color, now: Option<f64>) {
    let Some(ruled) = wave_cells(buf, area, level, ink) else { return };
    let height = wave_height(level);
    if let Some(t) = now {
        marker(buf, area, t, height(t).unwrap_or(0.5));
    }
    pixels::add(buf, area, Takes::Plot, |pen| smooth::wave(pen, area, ruled, &height, ink, now));
}

/// A wave's height in its box, 0..1 up, from its level −1..1: 0.46 keeps
/// the peaks off the frame.
fn wave_height(level: &dyn Fn(f64) -> f64) -> impl Fn(f64) -> Option<f64> + '_ {
    move |x| Some(0.5 + 0.46 * level(x))
}

/// A wave's cells: the middle ruled where there is room for it, and the
/// wave in braille. `None` where there is no room for a wave at all, else
/// whether it was ruled.
fn wave_cells(buf: &mut Buffer, area: Rect, level: &dyn Fn(f64) -> f64, ink: Color) -> Option<bool> {
    if too_small(area, 4, 2) {
        return None;
    }
    let ruled = labelled(area);
    if ruled {
        let mid = area.y + area.height / 2;
        for x in area.left()..area.right() {
            put_char(buf, x, mid, '\u{2508}', Style::default().fg(theme::grid_minor()).bg(theme::bg_val()));
        }
    }
    plot(buf, area, &wave_height(level), Style::default().fg(ink), None);
    Some(ruled)
}

// ── Oscillator ──

/// An oscillator's wave, two of its cycles across the middle line, as the
/// oscillator itself played it (see `phosphor_dsp::osc_picture`); dimmed
/// when it is not reaching the mixer. In a window its body is shaded from
/// the middle line, and a synced wave's restarts are marked.
pub(crate) fn oscillator(buf: &mut Buffer, area: Rect, osc: &phosphor_dsp::osc_picture::OscPicture, ink: Color, hot: bool) {
    let ink = match (osc.heard, hot) {
        (false, _) => theme::dim_val(),
        (true, true) => theme::glow().accent,
        (true, false) => ink,
    };
    let level = |x: f64| osc.level(x);
    let Some(ruled) = wave_cells(buf, area, &level, ink) else { return };
    let height = wave_height(&level);
    pixels::add(buf, area, Takes::Plot, |pen| {
        let restarts: Vec<f64> = osc.restarts().collect();
        smooth::oscillator(pen, area, ruled, &height, ink, &restarts);
    });
}

// ── FM ──

/// Where each of six operators sits in an algorithm drawing: carriers on
/// the bottom row, each modulator a row above the highest operator it
/// modulates. Columns follow operator order within a row.
#[must_use]
fn algorithm_layout(carriers: [bool; 6], modulates: [[bool; 6]; 6]) -> [(usize, usize); 6] {
    let mut row = [0usize; 6];
    // A modulator sits above what it modulates; six passes settle a chain
    // six deep, which is the deepest an algorithm goes.
    for _ in 0..6 {
        for a in 0..6 {
            if carriers[a] {
                continue;
            }
            let above = (0..6).filter(|&b| modulates[a][b] && b != a).map(|b| row[b] + 1).max().unwrap_or(1);
            row[a] = above;
        }
    }
    let mut placed = [(0usize, 0usize); 6];
    let mut used = [0usize; 7];
    for op in 0..6 {
        let r = row[op].min(6);
        placed[op] = (used[r], r);
        used[r] += 1;
    }
    placed
}

/// The fewest cells across and down an algorithm is drawn in: six numbers
/// and the lines between them need four rows, and a chain tile has two.
pub(crate) const ALGORITHM_MIN: (u16, u16) = (12, 4);

/// An FM algorithm: six numbered operators, the carriers along the bottom
/// with a line down to the output, each modulator joined to what it
/// modulates, the feedback loop marked, and `selected` lit.
pub(crate) fn algorithm(
    buf: &mut Buffer,
    area: Rect,
    carriers: [bool; 6],
    modulates: [[bool; 6]; 6],
    feedback: usize,
    selected: Option<usize>,
    ink: Color,
) {
    if too_small(area, ALGORITHM_MIN.0, ALGORITHM_MIN.1) {
        return;
    }
    let placed = algorithm_layout(carriers, modulates);
    let rows = placed.iter().map(|p| p.1).max().unwrap_or(0) + 1;
    let cols = placed.iter().map(|p| p.0).max().unwrap_or(0) + 1;
    // Cells per step across and down, the bottom row kept for the output.
    let step_x = (area.width / cols.max(1) as u16).max(4);
    let step_y = ((area.height - 1) / rows.max(1) as u16).max(1);
    let at = |op: usize| {
        let (c, r) = placed[op];
        let x = area.x + step_x / 2 + c as u16 * step_x;
        let y = area.y + area.height - 2 - (r as u16 * step_y).min(area.height - 2);
        (x, y)
    };
    let line_ink = Style::default().fg(blend(theme::bg_val(), ink, 60));
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    for (a, targets) in modulates.iter().enumerate() {
        for (b, &on) in targets.iter().enumerate() {
            if on && a != b {
                let (ax, ay) = at(a);
                let (bx, by) = at(b);
                let to = |x: u16, y: u16| (i32::from(x - area.x) * 2, i32::from(y - area.y) * 4 + 1);
                dots.line(to(ax, ay), to(bx, by), line_ink, 1);
            }
        }
    }
    dots.blit(buf, area.x, area.y);
    let out_y = area.bottom() - 1;
    for op in (0..6).filter(|&op| carriers[op]) {
        let (x, _) = at(op);
        put_char(buf, x, out_y, '\u{2502}', line_ink);
    }
    let accent = theme::glow().accent;
    for op in 0..6 {
        let (x, y) = at(op);
        let lit = selected == Some(op);
        let style = if lit {
            Style::default().fg(theme::bg_val()).bg(accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::bg_val()).bg(ink)
        };
        put_char(buf, x, y, char::from(b'1' + op as u8), style);
        if op == feedback {
            put_char(buf, x + 1, y, '\u{21BA}', Style::default().fg(accent).bg(theme::bg_val()));
        }
    }
    pixels::add(buf, area, Takes::Plot, |pen| {
        let at = std::array::from_fn(at);
        smooth_fm::algorithm(pen, &smooth_fm::Algorithm { area, at, carriers, modulates, feedback, selected, ink });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn drawn(buf: &Buffer) -> usize {
        buf.content.iter().filter(|c| ('\u{2801}'..='\u{28FF}').contains(&c.symbol().chars().next().unwrap_or(' '))).count()
    }

    /// Every picture draws something at a panel's size, at a page's and at
    /// a tile's, and draws nothing — without a panic — where there is no
    /// room.
    #[test]
    fn every_picture_draws_and_survives_no_room() {
        let shape = EnvShape::new(0.05, 0.3, 0.6, 0.5);
        let ink = Color::Rgb(90, 160, 170);
        let response = |hz: f64| phosphor_dsp::synth::ladder_response_db(hz, 1_200.0, 0.6, 48_000.0);
        for area in [Rect::new(0, 0, 30, 6), Rect::new(0, 0, 80, 14), Rect::new(0, 0, 10, 2), Rect::new(0, 0, 3, 1), Rect::new(0, 0, 0, 0)] {
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 14));
            envelope(&mut buf, area, &shape, ink, Some(Stage::Decay), Some(0.5));
            filter(&mut buf, area, (1_200.0, &response), ink, true, None);
            wave(&mut buf, area, &|x| (x * 6.0).sin(), ink, Some(0.3));
            algorithm(&mut buf, area, [true, false, true, false, false, false], [[false; 6]; 6], 5, Some(0), ink);
            if area.width >= 10 {
                assert!(drawn(&buf) > 0, "{area:?} drew nothing");
            }
        }
    }

    /// The filter's peak sits at its corner: with the resonance up, the
    /// highest dot is in the corner's column, not somewhere else.
    #[test]
    fn the_resonant_peak_is_at_the_corner() {
        let area = Rect::new(0, 0, 64, 12);
        let mut buf = Buffer::empty(area);
        let corner = 1_000.0;
        let response = |hz: f64| phosphor_dsp::synth::ladder_response_db(hz, corner, 0.8, 48_000.0);
        filter(&mut buf, area, (corner, &response), Color::Rgb(9, 9, 9), false, None);
        let braille = |x: u16, y: u16| buf[(x, y)].symbol().chars().next().is_some_and(|c| ('\u{2801}'..='\u{28FF}').contains(&c));
        let top = (0..area.height).find(|&y| (4..area.width).any(|x| braille(x, y))).unwrap();
        let xs: Vec<u16> = (4..area.width).filter(|&x| braille(x, top)).collect();
        let at = 4 + (hz_frac(corner).unwrap() * 59.0) as u16;
        assert!(xs.iter().any(|&x| x.abs_diff(at) <= 2), "peak at {xs:?}, corner at {at}");
    }

    /// An algorithm puts its carriers on the bottom row and each modulator
    /// above what it modulates: the DX7's first, 6→5→4→3 and 2→1.
    #[test]
    fn modulators_stand_above_their_carriers() {
        let mut modulates = [[false; 6]; 6];
        modulates[1][0] = true;
        modulates[3][2] = true;
        modulates[4][3] = true;
        modulates[5][4] = true;
        let carriers = [true, false, true, false, false, false];
        let placed = algorithm_layout(carriers, modulates);
        assert_eq!(placed[0].1, 0);
        assert_eq!(placed[2].1, 0);
        assert_eq!(placed[1].1, 1);
        assert_eq!(placed[5].1, 3);
        assert!(placed[0].0 != placed[2].0, "two carriers in one place");
    }
}
