//! The scope, in the clip view's place: the mix as it leaves for the
//! speakers. A vectorscope at the left — left and right turned 45°, so
//! mono stands straight up and width spreads sideways — and at the right
//! the spectrum as a stack of ridges, the newest at the front in the glow
//! and the older ones behind it fading, about a second of them.
//!
//! The readouts are on its title line: correlation (red below zero, where
//! a mono speaker loses the mix), width and balance. Drawn straight into
//! the buffer a dot at a time, allocating nothing: the trace is a thousand
//! dots, each ridge one per dot column.

use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;

use phosphor_app::motion::scope::Scope;
use phosphor_dsp::spectrum::{position_of, BANDS};

use std::fmt::Write;

use super::super::kit::put_str;
use super::super::kit::short::Short;
use crate::theme;

/// The width from which the vectorscope stands beside the spectrum.
const VECTOR_FROM: u16 = 80;

/// The body height under which only the title line is drawn.
const LEAST_ROWS: u16 = 6;

/// The frequencies named under the spectrum.
const LABELS: [(f32, &str); 3] = [(100.0, "100"), (1_000.0, "1k"), (10_000.0, "10k")];

/// The scope: its title line in `title`, the picture in `body`.
pub(in crate::ui) fn render(frame: &mut Frame, title: Rect, body: Rect, scope: &Scope) {
    let buf = frame.buffer_mut();
    draw_title(buf, title, scope);
    if body.height < LEAST_ROWS || body.width < 20 {
        return;
    }
    let mut spectrum = body;
    if body.width >= VECTOR_FROM {
        let side = (body.height * 2).min(body.width / 3);
        draw_vector(buf, Rect { width: side, ..body }, scope);
        let gap = side + 2;
        spectrum = Rect { x: body.x + gap, width: body.width - gap, ..body };
    }
    draw_spectrum(buf, spectrum, scope);
}

/// The title line: what this is, the readouts, and how to put it away.
fn draw_title(buf: &mut Buffer, area: Rect, scope: &Scope) {
    let end = area.right();
    let mut x = put_str(buf, area.x, area.y, " SCOPE ", theme::amber_bright().add_modifier(Modifier::BOLD));
    x = put_str(buf, x, area.y, " master ", theme::muted()) + 1;
    let label = theme::muted();
    let value = theme::normal();
    // The readings, written into lines on the stack: the title is drawn
    // every frame, and allocates nothing.
    let mut readings = [Short::<12>::new(); 3];
    let mut styles = [theme::dim(); 3];
    match scope.stereo {
        Some(s) => {
            let _ = write!(readings[0], "{:+.2}", s.correlation);
            let _ = write!(readings[1], "{:.0}%", s.width * 100.0);
            let _ = if s.balance_db.abs() < 0.5 {
                readings[2].write_str("C")
            } else {
                write!(readings[2], "{}{:.1}", if s.balance_db > 0.0 { "L" } else { "R" }, s.balance_db.abs())
            };
            styles = [value; 3];
            if s.correlation < 0.0 {
                styles[0] = Style::default().fg(theme::glow().clip).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
            }
        }
        None => {
            for reading in &mut readings {
                let _ = reading.write_str("\u{2014}");
            }
        }
    }
    for ((name, reading), style) in ["CORR ", "WIDTH ", "BAL "].iter().zip(&readings).zip(styles) {
        let w = (name.len() + reading.as_str().chars().count() + 2) as u16;
        if x + w > end {
            return;
        }
        x = put_str(buf, x, area.y, name, label);
        x = put_str(buf, x, area.y, reading.as_str(), style) + 2;
    }
    let hint = "esc closes";
    if x + (hint.len() as u16) < end {
        put_str(buf, end - hint.len() as u16 - 1, area.y, hint, theme::dim());
    }
}

/// Any cell of the scope's own: everything in its area is its to draw on.
fn anywhere(_: &Cell) -> bool {
    true
}

/// The vectorscope in a square `area`: the guides dim, the trace in the
/// glow. Each side's level is drawn by its square root, so a quiet mix
/// still fills enough of the square to read its shape.
fn draw_vector(buf: &mut Buffer, area: Rect, scope: &Scope) {
    let (dw, dh) = (i32::from(area.width) * 2, i32::from(area.height) * 4);
    let (cx, cy) = (dw / 2, dh / 2);
    let reach = (cx.min(cy) - 1) as f32;
    let guide = theme::grid_minor();
    for i in -reach as i32..=reach as i32 {
        super::dot(buf, area, (cx + i, cy), guide, anywhere);
        super::dot(buf, area, (cx, cy + i), guide, anywhere);
    }
    put_str(buf, area.x, area.y, "L", theme::muted());
    put_str(buf, area.right().saturating_sub(1), area.y, "R", theme::muted());
    let ink = theme::glow().accent;
    for (l, r) in scope.trace() {
        let (side, mid) = ((l - r) * std::f32::consts::FRAC_1_SQRT_2, (l + r) * std::f32::consts::FRAC_1_SQRT_2);
        let radius = (side * side + mid * mid).sqrt();
        if radius < 1e-4 {
            continue;
        }
        let scale = radius.min(1.0).sqrt() / radius * reach;
        super::dot(buf, area, (cx + (side * scale) as i32, cy - (mid * scale) as i32), ink, anywhere);
    }
}

/// The waterfall in `area`: one ridge per two rows, at most twelve, the
/// oldest at the back — highest and furthest right — and the newest at
/// the front in the glow, drawn last so it wins the cells it crosses.
/// The bottom row names the frequencies.
fn draw_spectrum(buf: &mut Buffer, area: Rect, scope: &Scope) {
    let plot = Rect { height: area.height - 1, ..area };
    let (dw, dh) = (i32::from(plot.width) * 2, i32::from(plot.height) * 4);
    let count = usize::from(plot.height / 2).clamp(1, phosphor_app::motion::scope::RIDGES);
    let step = 2;
    let shift = 2;
    let width = dw - (count as i32 - 1) * shift;
    let height = (dh - (count as i32 - 1) * step) as f32;
    let bg = theme::bg_val();
    let accent = theme::glow().accent;
    let older = theme::normal_val();
    // Oldest first, so the newest is drawn over them.
    let ridges: [Option<&[f32; BANDS]>; phosphor_app::motion::scope::RIDGES] = {
        let mut all = [None; phosphor_app::motion::scope::RIDGES];
        for (k, ridge) in scope.ridges().take(count).enumerate() {
            all[k] = Some(ridge);
        }
        all
    };
    for k in (0..count).rev() {
        let Some(ridge) = ridges[k] else { continue };
        let fg: Color = if k == 0 { accent } else { theme::blend(bg, older, (70 - (k * 55 / count) as u16).max(15)) };
        let base = dh - 1 - k as i32 * step;
        let left = k as i32 * shift;
        let mut last: Option<i32> = None;
        for x in 0..width {
            let at = x as f32 / width.max(1) as f32 * (BANDS - 1) as f32;
            let (i, t) = (at as usize, at.fract());
            let v = ridge[i] * (1.0 - t) + ridge[(i + 1).min(BANDS - 1)] * t;
            let y = base - (v * height) as i32;
            // Joined to the column before, so a steep side stays a line.
            let (lo, hi) = last.map_or((y, y), |p| (p.min(y), p.max(y)));
            for yy in lo..=hi {
                super::dot(buf, plot, (left + x, yy), fg, anywhere);
            }
            last = Some(y);
        }
    }
    // Under the newest ridge, which spans `width` dots from the left.
    let y = area.bottom() - 1;
    for (hz, name) in LABELS {
        let x = area.x + (position_of(hz) * width as f32 / 2.0) as u16;
        if x + name.len() as u16 <= area.right() {
            put_str(buf, x, y, name, theme::dim());
        }
    }
}
