//! UI rendering: the saved versions list behind Space+U — the song's
//! versions, newest first, under a header that says how many and how much
//! room they take.

use super::*;

pub(super) fn render_versions(frame: &mut Frame, nav: &NavState) {
    let list = &nav.versions;
    let area = frame.area();
    let mw = 56u16.min(area.width.saturating_sub(2));
    // The header, the rows, a blank and the footer, inside the border;
    // capped to the terminal so a long list scrolls inside the box.
    let mh = (list.rows.len() as u16 + 5).min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" versions ", theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    let width = usize::from(inner.width);
    let list_rows = inner.height.saturating_sub(3).max(1) as usize;
    let first = list.cursor.saturating_sub(list_rows.saturating_sub(1));

    let mut lines: Vec<Line> = vec![Line::from(Span::styled(
        phosphor_app::state::elide_right(&list.header(), width),
        theme::muted(),
    ))];
    for (i, version) in list.rows.iter().enumerate().skip(first).take(list_rows) {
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
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("j/k", theme::dim()),
        Span::styled(" move  ", theme::muted()),
        Span::styled("enter", theme::dim()),
        Span::styled(" go back to it  ", theme::muted()),
        Span::styled("esc", theme::dim()),
        Span::styled(" close", theme::muted()),
    ]));
    frame.render_widget(Paragraph::new(lines), inner);
}
