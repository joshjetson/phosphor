//! UI rendering: the right-click menu, at the pointer — or beside the
//! clip or track the keys opened it on.
//!
//! A box just below and right of the cell it opened from, turned up or
//! left where the screen ends there, so it is whole on the smallest
//! screen; a menu taller than the room scrolls with its cursor, a mark on
//! its frame saying there is more. Each line is an item and its key, dim
//! where the key would refuse. A click off it puts it away, as Esc does.

use super::*;
use phosphor_app::state::context_menu::{ContextMenu, Line as MenuLine, MenuAction};

/// The rows the hint bar keeps: the menu never covers it, so its keys can
/// always be clicked.
const HINT_ROWS: u16 = 1;

/// Where the menu is drawn on a screen `area`, and the first of its lines
/// shown: the box beside the cell it opened from, turned to fit.
pub(super) fn menu_box(menu: &ContextMenu, area: Rect) -> (Rect, usize) {
    let lines = menu.lines();
    let widest = lines
        .iter()
        .enumerate()
        .map(|(i, l)| match l {
            MenuLine::Item { key, .. } => item_text(menu, i).chars().count() + 3 + key.chars().count() + 1,
            MenuLine::Rule => 0,
        })
        .max()
        .unwrap_or(0)
        .max(menu.title.chars().count() + 2);
    let room = area.height.saturating_sub(HINT_ROWS);
    let w = (widest as u16 + 4).min(area.width);
    let h = (lines.len() as u16 + 2).min(room);
    let (x0, y0) = menu.at;
    // Right of and below the cell; else left of and above it; else
    // against the screen's edge.
    let x = if x0 + 1 + w <= area.right() { x0 + 1 } else { x0.saturating_sub(w).max(area.x) };
    let y = if y0 + 1 + h <= area.y + room { y0 + 1 } else { y0.saturating_sub(h).max(area.y) };
    let x = x.min(area.right().saturating_sub(w));
    let y = y.min((area.y + room).saturating_sub(h));
    let shown = usize::from(h.saturating_sub(2)).max(1);
    let first = menu.cursor.saturating_sub(shown - 1).min(lines.len().saturating_sub(shown));
    (Rect::new(x, y, w, h), first)
}

pub(super) fn render_context_menu(frame: &mut Frame, menu: &ContextMenu, hits: &mut HitMap) {
    let area = frame.area();
    hits.cover(area, Target::Dismiss);
    let (rect, first) = menu_box(menu, area);
    // The box itself catches a click on its frame or a rule.
    hits.add(rect, Target::Cover);
    frame.render_widget(Clear, rect);
    let lines = menu.lines();
    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width.saturating_sub(2), rect.height.saturating_sub(2));
    let shown = usize::from(inner.height);
    let more_above = first > 0;
    let more_below = first + shown < lines.len();
    let mut title = vec![Span::styled(format!(" {} ", menu.title), theme::amber_bright())];
    if more_above || more_below {
        title.push(Span::styled(
            match (more_above, more_below) {
                (true, true) => "\u{25b4}\u{25be}",
                (true, false) => "\u{25b4}",
                _ => "\u{25be}",
            },
            theme::dim(),
        ));
    }
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Line::from(title));
    frame.render_widget(block, rect);

    let width = usize::from(inner.width);
    let mut drawn: Vec<Line> = Vec::with_capacity(shown);
    for (i, line) in lines.iter().enumerate().skip(first).take(shown) {
        match line {
            MenuLine::Rule => drawn.push(Line::from(Span::styled("\u{2500}".repeat(width), theme::border_style()))),
            MenuLine::Item { key, .. } => {
                hits.line(inner, drawn.len(), Target::ContextRow(i));
                let standing = menu.standing.get(i).copied().unwrap_or_default();
                let here = i == menu.cursor;
                let style = if standing.dim {
                    theme::dim()
                } else if here {
                    theme::amber_bright().add_modifier(Modifier::BOLD | Modifier::REVERSED)
                } else {
                    theme::normal()
                };
                let text = item_text(menu, i);
                let pad = width.saturating_sub(text.chars().count() + key.chars().count() + 1);
                let key_style = if here && !standing.dim { style } else { theme::dim() };
                drawn.push(Line::from(vec![
                    Span::styled(format!("{text}{}", " ".repeat(pad)), style),
                    Span::styled(format!("{key} "), key_style),
                ]));
            }
        }
    }
    frame.render_widget(Paragraph::new(drawn), inner);
}

/// Line `i`'s words before its key: its name, how it stands — "snap on",
/// "grid 1/8T ▸" (a list opens from it), "1/16 ●" — with a space in front.
fn item_text(menu: &ContextMenu, i: usize) -> String {
    let MenuLine::Item { label, action, .. } = menu.lines()[i] else { return String::new() };
    let state = menu.standing.get(i).and_then(|s| s.state).map_or(String::new(), |s| format!(" {s}"));
    let opens = if action == MenuAction::Grid { " \u{25b8}" } else { "" };
    format!(" {label}{state}{opens}")
}
