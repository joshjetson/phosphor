//! UI rendering: the list of what an audio track on `sys` records — all
//! computer audio, then each app running — a box in the middle of the
//! screen, the choice in force marked, an app chosen before that is not
//! running in red. What is typed narrows it, and shows on the line under
//! it. A click off it puts it away, as Esc does.

use super::*;
use phosphor_app::audio_track::computer::SourcePicker;
use super::kit::choices::Choice;

/// The rows the hint bar keeps: the box never covers it.
const HINT_ROWS: u16 = 1;

/// The widest the box is drawn.
const MAX_W: u16 = 44;

pub(super) fn render(frame: &mut Frame, picker: &SourcePicker, hits: &mut HitMap) {
    let area = frame.area();
    hits.cover(area, Target::Dismiss);
    let room = area.height.saturating_sub(HINT_ROWS);
    let rows = picker.rows();
    // The list, the gap and the keys under it, and the frame.
    let h = (rows.len() as u16 + 4).min(room).max(5.min(room));
    let w = MAX_W.min(area.width);
    let rect = Rect::new(area.x + (area.width - w) / 2, area.y + room.saturating_sub(h) / 2, w, h);
    hits.add(rect, Target::Cover);
    frame.render_widget(Clear, rect);
    let title = if picker.filter.is_empty() { " record from ".to_string() } else { format!(" record from \u{b7} {} ", picker.filter) };
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Line::from(Span::styled(title, theme::amber_bright())));
    frame.render_widget(block, rect);
    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width.saturating_sub(2), rect.height.saturating_sub(2));
    let shown = usize::from(inner.height.saturating_sub(2)).max(1);
    let choices: Vec<Choice> = rows
        .iter()
        .map(|row| Choice {
            text: row.words().to_string(),
            current: *row == picker.current,
            present: !picker.closed(row),
            dim: false,
        })
        .collect();
    let first = picker.cursor.saturating_sub(shown - 1);
    for (drawn, i) in (first..rows.len()).take(shown).enumerate() {
        hits.line(inner, drawn, Target::SourceRow(i));
    }
    let lines = super::kit::choices::lines(&choices, picker.cursor, (usize::from(inner.width), shown));
    frame.render_widget(Paragraph::new(lines), inner);
}
