//! The favourites view — Space F: every starred sound of every instrument,
//! grouped under its instrument's name. A row is the star, the name, the
//! bank it lives in and what kind of sound it is; one whose sound is gone
//! is drawn red and keeps its place. On a narrow screen the kind goes
//! first, then the bank shortens.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;

use phosphor_app::state::elide_right;
use phosphor_app::state::favourites_view::FavRow;

use super::hit::{HitMap, List, Target};
use super::overlays::keys_line;
use crate::state::*;
use crate::theme;

/// The view's keys while it lists — the way out early.
const LIST_KEYS: &[(&str, &str)] = &[
    ("j/k", " nav  "),
    ("enter", " load  "),
    ("esc", " close  "),
    ("a", " add track  "),
    ("d", " remove  "),
    ("/", " find"),
];

/// Its keys while `/` narrows it.
const FIND_KEYS: &[(&str, &str)] =
    &[("type", " to find  "), ("enter", " load  "), ("esc", " all again  "), ("^f", " every sound")];

/// The keys the view answers now.
pub(super) fn keys(nav: &NavState) -> &'static [(&'static str, &'static str)] {
    if nav.favourites_view.filter.is_some() { FIND_KEYS } else { LIST_KEYS }
}

pub(super) fn render(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let view = &nav.favourites_view;
    let area = frame.area();
    let mw = 72u16.min(area.width.saturating_sub(4));
    let finding = view.filter.is_some();
    let empty = view.rows.is_empty();
    // The rows, a find line, the empty line, a blank and the footer.
    let content = view.rows.len() + usize::from(finding) + usize::from(empty) + 2;
    let mh = (content.min(usize::from(u16::MAX)) as u16 + 2).min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let count = view.entry_count();
    let title = format!(" favourites \u{00b7} {count} ");
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD))),
        menu_area,
    );
    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    let reserved = 2 + u16::from(finding) + u16::from(empty);
    let list_rows = usize::from(inner.height.saturating_sub(reserved).max(1));

    let mut lines: Vec<Line> = Vec::new();
    if let Some(typed) = &view.filter {
        lines.push(Line::from(vec![
            Span::styled("  find: ", theme::muted()),
            Span::styled(format!("{typed}\u{2588}"), theme::amber_bright()),
            Span::styled(format!("  {count} found"), theme::dim()),
        ]));
    }
    let top = lines.len();

    // Columns: the name takes what it needs up to half, the bank a quarter,
    // the kind the rest — dropped first when the box is narrow.
    let width = usize::from(inner.width);
    let show_kind = width >= 50;
    let name_w = (width.saturating_sub(4) / 2).clamp(8, 32);
    let bank_w = if show_kind { (width / 4).clamp(6, 18) } else { width.saturating_sub(name_w + 6) };
    let accent = theme::glow().accent;

    // The window over the rows keeps the cursor's row on the screen, and
    // its group's name above it where there is room.
    let here = view.cursor_row();
    let first = here.saturating_sub(list_rows.saturating_sub(1));
    let mut entry = view.rows[..first].iter().filter(|r| matches!(r, FavRow::Entry(_))).count();
    for row in &view.rows[first..] {
        if lines.len() - top >= list_rows {
            break;
        }
        match row {
            FavRow::Header(group) => {
                lines.push(Line::from(Span::styled(
                    elide_right(group, width),
                    theme::muted().add_modifier(Modifier::BOLD),
                )));
            }
            FavRow::Entry(e) => {
                let selected = entry == view.cursor;
                hits.line(inner, lines.len(), Target::Row(List::Favourites, entry));
                // The star takes the favourite off, asking, as `d` does —
                // not while finding, where `d` is a letter.
                if !finding {
                    let star = Rect { x: inner.x + 2, y: inner.y + lines.len() as u16, width: 1, height: 1 };
                    hits.add(star, Target::RowKey(List::Favourites, entry, 'd'));
                }
                let style = if e.missing {
                    Style::default().fg(theme::rec_active_val())
                } else if selected {
                    theme::amber_bright().add_modifier(Modifier::BOLD)
                } else {
                    theme::normal()
                };
                let marker = if selected { "\u{25B6} " } else { "  " };
                let name = format!("{:<name_w$}", elide_right(&e.name, name_w));
                let mut spans = vec![
                    Span::styled(marker, style),
                    Span::styled("\u{2605} ", Style::default().fg(if e.missing { theme::rec_active_val() } else { accent })),
                    Span::styled(name, style),
                    Span::styled(format!("  {:<bank_w$}", elide_right(&e.bank, bank_w)), theme::dim()),
                ];
                if show_kind {
                    let kind = if e.missing { "gone" } else { e.kind };
                    spans.push(Span::styled(format!("  {kind}"), if e.missing { style } else { theme::dim() }));
                }
                lines.push(Line::from(spans));
                entry += 1;
            }
        }
    }
    if empty {
        let words = if finding { "  nothing by that name" } else { "  no favourites yet \u{00b7} f on a patch stars it" };
        lines.push(Line::from(Span::styled(words, theme::dim())));
    }

    lines.push(Line::from(""));
    lines.push(keys_line(hits, inner, lines.len(), keys(nav)));
    frame.render_widget(Paragraph::new(lines), inner);
}
