//! UI rendering: the lane's control picker, a box in the middle of the
//! screen over the tracks.
//!
//! One line a control, under the heading of where it lives — `drawn`,
//! `mix`, the instrument, each effect — the one the lane shows now marked.
//! Taller than the room, it scrolls with its cursor. A click off it puts it
//! away, as Esc does.

use super::*;
use phosphor_app::envelope::picker::Picker;

/// The rows the hint bar keeps: the picker never covers it.
const HINT_ROWS: u16 = 1;

/// The widest the box is drawn.
const MAX_W: u16 = 44;

pub(super) fn render(frame: &mut Frame, nav: &NavState, picker: &Picker, hits: &mut HitMap) {
    let area = frame.area();
    hits.cover(area, Target::Dismiss);
    let room = area.height.saturating_sub(HINT_ROWS);
    let lines = picker.choices.len();
    let h = (lines as u16 + 3).min(room).max(4.min(room));
    let w = MAX_W.min(area.width);
    let rect = Rect::new(area.x + (area.width - w) / 2, area.y + (room.saturating_sub(h)) / 2, w, h);
    hits.add(rect, Target::Cover);
    frame.render_widget(Clear, rect);
    let name = nav.tracks.get(picker.track).map_or("", |t| t.name.as_str());
    let title = format!(" automate {} ", phosphor_app::state::elide_right(name, 20));
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Line::from(Span::styled(title, theme::amber_bright())));
    frame.render_widget(block, rect);

    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width.saturating_sub(2), rect.height.saturating_sub(2));
    let shown = usize::from(inner.height.saturating_sub(1)).max(1);
    let first = picker.cursor.saturating_sub(shown - 1).min(lines.saturating_sub(shown));
    let width = usize::from(inner.width);
    let current = nav.tracks.get(picker.track).map(phosphor_app::envelope::shown_param);
    // The heading's column: as wide as the longest heading on screen, so
    // the names line up.
    let group_w = picker.choices.iter().skip(first).take(shown).map(|c| c.group.chars().count()).max().unwrap_or(0).min(width / 2);
    let mut drawn: Vec<Line> = Vec::with_capacity(shown + 1);
    for (i, choice) in picker.choices.iter().enumerate().skip(first).take(shown) {
        hits.line(inner, drawn.len(), Target::PickRow(i));
        let here = i == picker.cursor;
        let mark = if current == Some(choice.param) { "\u{25cf}" } else { " " };
        let group = phosphor_app::state::elide_right(&choice.group, group_w);
        let text = phosphor_app::state::elide_right(&format!("{mark} {group:<group_w$} {}", choice.label), width);
        let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD | Modifier::REVERSED) } else { theme::bright() };
        drawn.push(Line::from(Span::styled(format!("{text:<width$}"), style)));
    }
    let foot = match &picker.search {
        Some(search) => format!("find: {}\u{2588} \u{b7} enter keeps", search.text),
        None => "j/k move \u{b7} / finds \u{b7} enter picks \u{b7} esc".to_string(),
    };
    let foot = phosphor_app::state::elide_right(&foot, width);
    drawn.push(Line::from(Span::styled(format!("{foot:<width$}"), theme::dim())));
    frame.render_widget(Paragraph::new(drawn), inner);
}
