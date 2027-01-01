//! UI rendering: small helpers for screens drawn cell by cell.

use super::*;

/// A grid of styled cells as lines, each run of one style one span.
pub(super) fn grid_to_lines(grid: Vec<Vec<(char, Style)>>) -> Vec<Line<'static>> {
    grid.into_iter().map(|row| {
        let mut spans: Vec<Span> = Vec::new();
        let mut text = String::new();
        let mut cs = theme::bg();
        for (ch, s) in row {
            if s == cs { text.push(ch); }
            else {
                if !text.is_empty() { spans.push(Span::styled(std::mem::take(&mut text), cs)); }
                cs = s; text.push(ch);
            }
        }
        if !text.is_empty() { spans.push(Span::styled(text, cs)); }
        Line::from(spans)
    }).collect()
}

pub(super) fn is_black_key(n: u8) -> bool { matches!(n%12, 1|3|6|8|10) }

/// Clear `area` for something drawn over the screen — a menu, a card, a
/// question — and tell a window, which keeps its pictures out of it.
pub(super) fn clear(frame: &mut Frame, area: Rect) {
    frame.render_widget(Clear, area);
    crate::pixels::cover(area);
}
