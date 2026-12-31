//! The library — Space then capital L: a line to type into over every
//! sound in Phosphor, best first. A row is the star, the name with the
//! letters the line met lit, the instrument (or effect), the bank and what
//! kind of sound it is; the bank and the kind give way first on a narrow
//! screen, then the instrument shortens.
//!
//! Only the rows on the screen are drawn: the list was ranked when the
//! line changed, and a frame reads its window of it.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;

use phosphor_app::sound_search::{Entry, Scope};
use phosphor_app::state::add_browser::filter::find;
use phosphor_app::state::library_view::LibraryView;
use phosphor_app::state::{elide_left, elide_right};

use super::hit::{HitMap, List, Target};
use super::overlays::keys_line;
use crate::state::*;
use crate::theme;

/// The library's keys, the way out early.
pub(super) const KEYS: &[(&str, &str)] = &[
    ("enter", " load  "),
    ("esc", " close  "),
    ("^t", " new track  "),
    ("*", " star  "),
    ("tab", " narrow  "),
    ("\u{2191}\u{2193}", " move"),
];

pub(super) fn render(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let view = &nav.library;
    let favourites = &nav.instrument_modal.prefs.favourites;
    let area = frame.area();
    let mw = 104u16.min(area.width.saturating_sub(4));
    let mh = 30u16.min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let scope = match view.scope {
        Scope::All => String::new(),
        other => format!("\u{00b7} {} ", other.label()),
    };
    let title = format!(" library {scope}");
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD))),
        menu_area,
    );
    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    let width = usize::from(inner.width);
    // The line, the rows, a blank where there is room, and the keys.
    let roomy = inner.height >= 14;
    let reserved = 2 + u16::from(roomy);
    let list_rows = usize::from(inner.height.saturating_sub(reserved).max(1));
    view.page.set(list_rows);

    let mut lines: Vec<Line> = Vec::with_capacity(list_rows + 3);
    let typed = !view.parsed().is_empty();
    let count = if typed {
        format!("  {} of {}", view.len(), view.total())
    } else if view.scope == Scope::All && view.len() < view.total() {
        "  recent, then favourites".to_string()
    } else {
        format!("  {} sounds \u{00b7} type to find", view.len())
    };
    let field_room = width.saturating_sub(count.chars().count() + 9).max(4);
    lines.push(Line::from(vec![
        Span::styled("  find: ", theme::muted()),
        Span::styled(format!("{}\u{2588}", elide_left(&view.query, field_room)), theme::amber_bright()),
        Span::styled(count, theme::dim()),
    ]));

    // The window over the rows: where it was, moved only as far as keeps
    // the cursor on the screen.
    let top = view.top.get().clamp(view.cursor.saturating_sub(list_rows - 1), view.cursor);
    let top = top.min(view.len().saturating_sub(list_rows));
    view.top.set(top);

    let columns = Columns::for_width(width);
    let accent = theme::glow().accent;
    for row in top..(top + list_rows).min(view.len()) {
        let Some((_, entry)) = view.row(row) else { break };
        let selected = row == view.cursor;
        hits.line(inner, lines.len(), Target::Row(List::Library, row));
        let star = Rect { x: inner.x + 2, y: inner.y + lines.len() as u16, width: 1, height: 1 };
        hits.add(star, Target::RowKey(List::Library, row, '*'));
        let starred = LibraryView::starred(entry, favourites);
        lines.push(row_line(entry, view, selected, starred, &columns, accent));
    }
    if view.is_empty() {
        let words = if typed { "  nothing by that name \u{00b7} Backspace, or Esc for all" } else { "  nothing here yet" };
        lines.push(Line::from(Span::styled(elide_right(words, width), theme::dim())));
    }
    while lines.len() < 1 + list_rows {
        lines.push(Line::from(""));
    }
    if roomy {
        lines.push(Line::from(""));
    }
    lines.push(keys_line(hits, inner, lines.len(), KEYS));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// How wide each column is at a width: the name takes what is left.
struct Columns {
    name: usize,
    owner: usize,
    bank: usize,
    kind: usize,
}

impl Columns {
    fn for_width(width: usize) -> Self {
        // The marker and the star take four.
        let kind = if width >= 80 { 11 } else { 0 };
        let bank = if width >= 64 { 14 } else { 0 };
        // Narrow, the bank shares the instrument's column: two DX7 patches
        // of one name in two cartridges must still read apart.
        let owner = if width >= 64 { 18 } else { 14 };
        let gaps = 2 * (usize::from(kind > 0) + usize::from(bank > 0) + 1);
        let name = width.saturating_sub(4 + owner + bank + kind + gaps).max(6);
        Self { name, owner, bank, kind }
    }
}

/// One sound's row.
fn row_line(
    entry: &Entry,
    view: &LibraryView,
    selected: bool,
    starred: bool,
    columns: &Columns,
    accent: ratatui::style::Color,
) -> Line<'static> {
    let style = if selected { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
    let lit = style.fg(accent).add_modifier(Modifier::UNDERLINED);
    let marker = if selected { "\u{25B6} " } else { "  " };
    let mut spans = vec![
        Span::styled(marker, style),
        if starred {
            Span::styled("\u{2605} ", Style::default().fg(accent))
        } else {
            Span::styled("\u{00b7} ", theme::dim())
        },
    ];
    let name = elide_right(&entry.name, columns.name);
    let pad = columns.name.saturating_sub(name.chars().count());
    spans.extend(lit_name(&name, view, style, lit));
    spans.push(Span::styled(" ".repeat(pad), style));
    let owner = if columns.bank == 0 && !entry.bank.is_empty() {
        elide_right(&format!("{} {}", entry.owner, entry.bank), columns.owner)
    } else {
        elide_right(&entry.owner, columns.owner)
    };
    spans.push(Span::styled(format!("  {owner:<w$}", w = columns.owner), theme::muted()));
    if columns.bank > 0 {
        let bank = elide_right(&entry.bank, columns.bank);
        spans.push(Span::styled(format!("  {bank:<w$}", w = columns.bank), theme::dim()));
    }
    if columns.kind > 0 {
        spans.push(Span::styled(format!("  {}", entry.kind.word()), theme::dim()));
    }
    Line::from(spans)
}

/// The name as spans, the letters each typed word met lit — where the add
/// browser's own find ([`find`]) first finds the word, any case.
fn lit_name(name: &str, view: &LibraryView, plain: Style, lit: Style) -> Vec<Span<'static>> {
    let chars: Vec<char> = name.chars().collect();
    let mut on = vec![false; chars.len()];
    for word in view.parsed().words() {
        let Ok(word) = std::str::from_utf8(word) else { continue };
        if let Some((at, len)) = find(name, word) {
            on.iter_mut().skip(at).take(len).for_each(|c| *c = true);
        }
    }
    let mut spans = Vec::new();
    let mut start = 0;
    for i in 1..=chars.len() {
        if i == chars.len() || on[i] != on[start] {
            spans.push(Span::styled(chars[start..i].iter().collect::<String>(), if on[start] { lit } else { plain }));
            start = i;
        }
    }
    spans
}
