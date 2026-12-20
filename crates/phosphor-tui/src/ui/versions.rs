//! UI rendering: the saved versions list behind Space+U — the song's
//! versions, newest first, under a header that says how many and how much
//! room they take — and the card frame it shares with the undo history.

use super::*;

/// A list card centred on the screen, `width` wide and tall enough for
/// `body` lines, capped to the terminal so a long list scrolls inside the
/// box: drawn over whatever is under it, `title` on its border. Answers
/// the inside.
pub(super) fn list_card(frame: &mut Frame, title: &str, width: u16, body: usize) -> Rect {
    let area = frame.area();
    let mw = width.min(area.width.saturating_sub(2));
    let mh = (body as u16 + 2).min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(format!(" {title} "), theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);
    Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2))
}

/// A card's footer: each key, and what it does.
pub(super) fn keys_line(keys: &[(&'static str, &'static str)]) -> Line<'static> {
    let mut spans = Vec::with_capacity(keys.len() * 2);
    for (key, does) in keys {
        spans.push(Span::styled(*key, theme::dim()));
        spans.push(Span::styled(format!(" {does}  "), theme::muted()));
    }
    Line::from(spans)
}

/// How many list rows fit in a card's inside: all of it but the header and
/// the two footer lines.
pub(super) fn list_rows(inner: Rect) -> usize {
    inner.height.saturating_sub(3).max(1) as usize
}

pub(super) fn render_versions(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let list = &nav.versions;
    // The header, the rows, the other list's door and the footer.
    let inner = list_card(frame, "versions", 56, list.rows.len() + 3);
    let width = usize::from(inner.width);
    let list_rows = list_rows(inner);
    let first = list.cursor.saturating_sub(list_rows.saturating_sub(1));

    let mut lines: Vec<Line> = vec![Line::from(Span::styled(
        phosphor_app::state::elide_right(&list.header(), width),
        theme::muted(),
    ))];
    for (i, version) in list.rows.iter().enumerate().skip(first).take(list_rows) {
        hits.line(inner, lines.len(), Target::Row(List::Versions, i));
        let (style, indicator) = if i == list.cursor {
            (theme::amber_bright().add_modifier(Modifier::BOLD), "\u{25B6} ")
        } else {
            (theme::normal(), "  ")
        };
        let row = phosphor_app::versions::row(version, list.now);
        lines.push(Line::from(vec![
            Span::styled(indicator, style),
            Span::styled(phosphor_app::state::elide_right(&row, width.saturating_sub(2)), style),
        ]));
    }
    lines.push(Line::from(Span::styled("spc+z: undo steps", theme::dim())));
    lines.push(keys_line(&[("j/k", "move"), ("enter", "go back to it"), ("esc", "close")]));
    frame.render_widget(Paragraph::new(lines), inner);
}
