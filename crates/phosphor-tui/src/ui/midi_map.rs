//! UI rendering: the MIDI map — what each of the player's controllers has
//! been taught.
//!
//! One row per thing that can be learned: the switches and the strip
//! controls always, learned or not, so the transport can be taught from
//! here; then every instrument control that has been taught. The row a learn
//! is waiting on says so in place of its control.

use phosphor_app::midi_learn::Target;

use super::*;

pub(super) fn render_midi_map(frame: &mut Frame, nav: &NavState) {
    let learn = &nav.midi_learn;
    let rows = learn.rows();
    let area = frame.area();
    let mw = 72u16.min(area.width.saturating_sub(4));
    // The rows, a blank and the footer, inside the border; capped to the
    // terminal so a long map scrolls inside the box rather than off it.
    let mh = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" midi map ", theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    let list_rows = inner.height.saturating_sub(2).max(1) as usize;
    let first = learn.list_cursor.saturating_sub(list_rows.saturating_sub(1));
    let name_w = 26usize;

    let mut lines: Vec<Line> = Vec::new();
    for (i, target) in rows.iter().enumerate().skip(first).take(list_rows) {
        let selected = i == learn.list_cursor;
        let (style, indicator) = if selected {
            (theme::amber_bright().add_modifier(Modifier::BOLD), "\u{25B6} ")
        } else {
            (theme::normal(), "  ")
        };
        let label: String = nav.learn_label(*target).chars().take(name_w).collect();
        let mut spans = vec![Span::styled(indicator, style), Span::styled(format!("{label:<name_w$}"), style)];
        spans.push(source_span(nav, *target));
        lines.push(Line::from(spans));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("  j/k", theme::dim()),
        Span::styled(" nav  ", theme::muted()),
        Span::styled("enter", theme::dim()),
        Span::styled(" learn  ", theme::muted()),
        Span::styled("d", theme::dim()),
        Span::styled(" forget  ", theme::muted()),
        Span::styled("esc", theme::dim()),
        Span::styled(" close  ", theme::muted()),
        Span::styled("M learns a control", theme::dim()),
    ]));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// What a row is learned from: the waiting learn, the control that does it,
/// or nothing yet.
fn source_span(nav: &NavState, target: Target) -> Span<'static> {
    if nav.midi_learn.armed == Some(target) {
        let style = if super::meters::blink_on() {
            Style::default().fg(theme::rec_active_val()).bg(theme::overlay_bg())
        } else {
            theme::muted()
        };
        return Span::styled("move a knob or press a pad\u{2026}", style);
    }
    match nav.midi_learn.map.source_for(target) {
        Some(source) => Span::styled(source.label(), theme::amber()),
        None => Span::styled("\u{2014}", theme::dim()),
    }
}
