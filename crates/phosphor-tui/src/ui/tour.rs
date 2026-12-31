//! UI rendering: the first-run tour's card.
//!
//! A small bordered card at the bottom centre, in the help card's colours,
//! one step at a time. At most 60 columns wide, so it is whole in the
//! smallest supported terminal; anything narrower wraps its lines, and
//! anything shorter cuts the card rather than drawing past the screen.

use super::*;

/// The widest the card grows: the step's text and the border and padding.
const CARD_MAX_WIDTH: u16 = phosphor_app::tour::LINE_MAX as u16 + 4;

pub(super) fn render_tour(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let Some((index, step)) = nav.tour.current() else { return };
    let area = frame.area();
    let width = area.width.min(CARD_MAX_WIDTH);
    let text_width = usize::from(width.saturating_sub(4)).max(1);

    let mut body: Vec<Line> = vec![
        Line::from(Span::styled(step.title, theme::amber_bright().add_modifier(Modifier::BOLD))),
        Line::from(""),
    ];
    for line in step.lines {
        for wrapped in phosphor_app::state::wrap(line, text_width) {
            body.push(Line::from(Span::styled(wrapped, theme::normal())));
        }
    }

    // The border, the body, a gap and the footer of keys.
    let wanted = u16::try_from(body.len()).unwrap_or(u16::MAX).saturating_add(4);
    let height = wanted.min(area.height.saturating_sub(1)).max(3.min(area.height));
    let x = area.width.saturating_sub(width) / 2;
    let y = area.height.saturating_sub(height + 1);
    let rect = Rect::new(x, y, width, height).intersection(area);

    // Clicks off the card do nothing: the tour has the screen.
    hits.cover(area, Target::Cover);
    hits.add(rect, Target::Sheet);
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(
                format!(" tour {}/{} ", index + 1, phosphor_app::tour::STEPS.len()),
                theme::amber_bright().add_modifier(Modifier::BOLD),
            )),
        rect,
    );

    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let rows = inner.height.saturating_sub(1);
    frame.render_widget(Paragraph::new(body), Rect::new(inner.x, inner.y, inner.width, rows));

    // The footer: the same keys the bottom bar names, and each clicks.
    let pairs: Vec<(&str, String)> = nav.tour.keys().iter().map(|(key, words)| (*key, format!(" {words}  "))).collect();
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(key, words)| (*key, words.as_str())).collect();
    let footer_line = Rect::new(inner.x, inner.y + rows, inner.width, 1);
    super::hit::footer_keys(hits, footer_line, &pairs);
    let footer: Vec<Span> = pairs
        .iter()
        .flat_map(|(key, words)| [Span::styled(*key, theme::amber()), Span::styled(*words, theme::muted())])
        .collect();
    frame.render_widget(Paragraph::new(Line::from(footer)), footer_line);
}
