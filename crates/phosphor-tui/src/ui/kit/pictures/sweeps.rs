//! The time processor's picture: its two lines on a time axis — where each
//! is set, how far its sweep reaches either way, and the limit lights the
//! hardware had for a sweep held against an end of the range.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::super::{put_char, put_str};
use super::{labelled, too_small};
use crate::theme;

/// The axis: the lines' range, 0.5 to 50 ms, drawn by ratio so every
/// decade has the same room.
const SHORTEST_MS: f64 = 0.5;
const SPAN: f64 = 100.0;
/// The times the axis names, where there is room to.
const TICKS: [(f64, &str); 7] = [(0.5, "0.5"), (1.0, "1"), (2.0, "2"), (5.0, "5"), (10.0, "10"), (20.0, "20"), (50.0, "50ms")];

/// One line's sweep: its range after the clamp, where its knob is, and
/// whether the sweep is held at the bottom or the top.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sweep {
    pub(crate) lo: f64,
    pub(crate) hi: f64,
    pub(crate) at: f64,
    pub(crate) limits: (bool, bool),
    /// Where the line is right now, when the effect says.
    pub(crate) now: Option<f64>,
}

/// Both lines on the axis, A over B, each sweep a bar with its letter at its
/// knob and a limit light (`◀`, `▶`) in the warning colour at an end it is
/// held against. On a single row — a chain tile — the two share it.
/// Answers each letter's cell, where a hand takes hold of that line.
pub(crate) fn sweeps(buf: &mut Buffer, area: Rect, lines: &[Sweep; 2], ink: Color) -> Option<[(u16, u16); 2]> {
    if too_small(area, 6, 1) {
        return None;
    }
    let width = f64::from(area.width - 1);
    let column = |ms: f64| area.x + ((ms / SHORTEST_MS).max(1.0).ln() / SPAN.ln() * width).round().min(width) as u16;
    // Kept together at the top, the axis's names right under them, so a
    // tall panel does not leave the times a screen away from the lines.
    let rows = match area.height {
        0..=2 => [area.y; 2],
        3..=4 => [area.y, area.y + 2],
        _ => [area.y + 1, area.y + 3],
    };
    let bar = Style::default().fg(ink).bg(theme::bg_val());
    let alarm = Style::default().fg(theme::rec_active_val()).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
    for (line, (sweep, y)) in lines.iter().zip(rows).enumerate() {
        for x in column(sweep.lo)..=column(sweep.hi) {
            put_char(buf, x, y, '\u{2500}', bar);
        }
        if sweep.limits.0 {
            put_char(buf, column(sweep.lo), y, '\u{25C0}', alarm);
        }
        if sweep.limits.1 {
            put_char(buf, column(sweep.hi), y, '\u{25B6}', alarm);
        }
        put_char(buf, column(sweep.at), y, ['A', 'B'][line], bar.add_modifier(Modifier::BOLD));
        // The live dot rides the bar, over the letter when it passes it.
        if let Some(now) = sweep.now {
            let dot = Style::default().fg(theme::playhead_fg()).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
            put_char(buf, column(now), y, '\u{25CF}', dot);
        }
    }
    let rows_of = Rect { height: rows[1] - area.y + 1, ..area };
    crate::pixels::add(buf, rows_of, crate::pixels::Takes::Marks(&['\u{2500}', '\u{25CF}']), |pen| {
        let x = |ms: f64| f32::from(column(ms));
        for (sweep, y) in lines.iter().zip(rows) {
            smooth_sweep(pen, (x(sweep.lo), x(sweep.hi) + 1.0, x(sweep.at)), f32::from(y) + 0.5, ink, sweep.now.map(x));
        }
    });
    if labelled(area) {
        // The names, each only where it fits inside the picture whole.
        let y = area.y + 4;
        for (ms, label) in TICKS {
            let x = column(ms).min(area.right().saturating_sub(label.len() as u16));
            put_str(buf, x, y, label, theme::dim());
        }
    }
    Some([0, 1].map(|line| (column(lines[line].at), rows[line])))
}

/// One line's sweep in full resolution, for a window, at the cells'
/// columns (`from`, `to`, and the knob's `at`, in cells; `mid` the row's
/// middle): a slim lit bar, the knob a key round its letter — which stays
/// the terminal's, drawn over it — and where the line is now a light.
fn smooth_sweep(pen: &mut crate::pixels::Pen, (from, to, at): (f32, f32, f32), mid: f32, ink: Color, now: Option<f32>) {
    use crate::pixels::{Ink, Shape};
    let bar = [from + 0.1, mid - 0.1, to - 0.1, mid + 0.1];
    pen.shape(Shape::Glow { at: bar, soft: 4.0, ink: Ink::faded(ink, 50) });
    pen.shape(Shape::Box { at: bar, inset: 0.0, round: 2.0, hollow: 0.0, ink: Ink::solid(ink) });
    let key = [at - 0.15, mid - 0.45, at + 1.15, mid + 0.45];
    pen.shape(Shape::Box { at: key, inset: 0.0, round: 3.0, hollow: 0.0, ink: Ink::solid(theme::bg_val()) });
    pen.shape(Shape::Box { at: key, inset: 0.0, round: 3.0, hollow: 1.5, ink: Ink::solid(ink) });
    if let Some(x) = now {
        super::smooth::light(pen, x + 0.5, mid, theme::playhead_fg());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two lines land where their times are, the limit lights where the
    /// sweep is held, and nothing is drawn outside the picture at any size.
    #[test]
    fn the_lines_sit_on_their_times_and_stay_inside() {
        let lines = [
            Sweep { lo: 0.5, hi: 10.0, at: 5.0, limits: (true, false), now: Some(7.0) },
            Sweep { lo: 11.0, hi: 50.0, at: 30.0, limits: (false, true), now: None },
        ];
        for (w, h) in [(6, 1), (20, 1), (40, 5), (64, 12), (7, 3)] {
            let frame = Rect::new(0, 0, w + 4, h + 4);
            let area = Rect::new(2, 2, w, h);
            let mut buf = Buffer::empty(frame);
            sweeps(&mut buf, area, &lines, Color::Rgb(200, 200, 200));
            for y in 0..frame.height {
                for x in 0..frame.width {
                    if !area.contains((x, y).into()) {
                        assert_eq!(buf[(x, y)].symbol(), " ", "drew outside at {w}x{h}: ({x}, {y})");
                    }
                }
            }
        }
        let area = Rect::new(0, 0, 40, 5);
        let mut buf = Buffer::empty(area);
        sweeps(&mut buf, area, &lines, Color::Rgb(200, 200, 200));
        let row: String = (0..40).map(|x| buf[(x, 1)].symbol().to_string()).collect();
        assert!(row.starts_with('\u{25C0}'), "A's limit light at the bottom: {row}");
        assert!(row.contains('A'));
    }
}
