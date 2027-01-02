//! UI rendering: a note tool's card — quantize, groove, invert, strum,
//! humanize, velocity, overlaps, select by — over the right of the piano
//! roll, so the notes it is moving stay in sight on the left.

use super::*;
use phosphor_app::state::note_card::{Card, OpenCard};

/// The card's width, whole on the smallest screen.
const WIDTH: u16 = 36;

pub(super) fn render_note_card(frame: &mut Frame, nav: &NavState, open: &OpenCard, hits: &mut HitMap) {
    let area = frame.area();
    let rows = nav.card_settings.rows(open.card, &open.ctx);
    // A frame, a line naming the target, the rows, the foot line.
    let height = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let width = WIDTH.min(area.width.saturating_sub(2));
    // Down at the right, over the roll's far end and above the hint bar,
    // so the notes it moves stay in sight.
    let x = area.right().saturating_sub(width + 1);
    let y = area.bottom().saturating_sub(height + 1).max(area.y);
    let rect = Rect::new(x, y, width, height);
    clear(frame, rect);
    let title = format!(" {} ", open.card.title());
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD))),
        rect,
    );
    let inner = Rect::new(x + 1, y + 1, width.saturating_sub(2), height.saturating_sub(2));
    let target = if open.card == Card::Groove {
        "the whole clip plays it".to_string()
    } else if open.whole {
        format!("whole clip \u{b7} {} notes", open.target.len())
    } else {
        format!("{} note{}", open.target.len(), if open.target.len() == 1 { "" } else { "s" })
    };
    let mut lines = vec![Line::from(Span::styled(format!(" {target}"), theme::muted()))];
    for (i, row) in rows.iter().enumerate() {
        let here = i == open.row;
        let (mark, style) = if here {
            ("\u{25b8}", theme::amber_bright().add_modifier(Modifier::BOLD))
        } else {
            (" ", theme::normal())
        };
        let value = if row.label == "apply" {
            Span::styled("[ enter ]", style)
        } else if row.live {
            Span::styled(format!("\u{25c0} {} \u{25b6}", row.value), style)
        } else {
            Span::styled(row.value.clone(), theme::dim())
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark} {:<10}", row.label), if row.live { theme::dim() } else { theme::muted() }),
            value,
        ]));
    }
    // The foot's keys, a button each; the longest is whole inside WIDTH.
    let foot: &[(&str, &str)] = if open.card == Card::Groove {
        &[("c", " write in  "), ("enter", " keep  "), ("esc", " back")]
    } else {
        &[("hl", " change  "), ("enter", " keep  "), ("esc", " back")]
    };
    let mut foot_spans = vec![Span::raw(" ")];
    for (k, w) in foot {
        foot_spans.push(Span::styled(*k, theme::amber()));
        foot_spans.push(Span::styled(*w, theme::muted()));
    }
    let foot_line = Line::from(foot_spans);
    let body = inner.height.saturating_sub(1) as usize;
    lines.truncate(body);
    // The card's own ground under every cell, words and gaps alike — a
    // theme's word styles carry the pane's ground, which would show
    // through the card in patches.
    let ground = Style::default().bg(theme::overlay_bg());
    let on_ground = |line: Line<'static>| -> Line<'static> {
        Line::from(line.spans.into_iter().map(|s| { let style = s.style.bg(theme::overlay_bg()); s.style(style) }).collect::<Vec<_>>())
    };
    let lines: Vec<Line> = lines.into_iter().map(on_ground).collect();
    let foot_line = on_ground(foot_line);
    // The rows under the target's line: a click walks there, the arrows
    // step them, a double click on apply keeps it, as Enter.
    let rows_area = Rect { y: inner.y + 1, height: (body as u16).saturating_sub(1), ..inner };
    super::hit::stepped_rows(hits, rows_area, lines.get(1..).unwrap_or(&[]), List::Card);
    frame.render_widget(Paragraph::new(lines).style(ground), inner);
    if inner.height > 0 {
        let line = Rect::new(inner.x, inner.bottom() - 1, inner.width, 1);
        frame.render_widget(Paragraph::new(foot_line).style(ground), line);
        super::hit::footer_keys(hits, Rect::new(line.x + 1, line.y, line.width.saturating_sub(1), 1), foot);
    }
}
