//! The Space menu as a sheet over the screen: every action at once, in
//! five groups — PLAY · SONG · EDIT · GO TO · SETUP — each with its letter
//! and a few words; the screen behind dimmed but in sight; and a last line
//! that says in full what the item under the cursor does.
//!
//! A letter runs its action at once, as it always has; `/` searches every
//! action and every key in help, and while it does every letter types. A
//! screen too narrow for five columns gets the same items as one list with
//! the group names between them. Tab shows the help topics in the same
//! sheet; Enter on one reads it as a card.

use super::kit::sheet::{sentence, veil};
use super::*;
use crate::theme::lighten;
use phosphor_app::state::{row_key, SpaceHit, SPACE_GROUPS};

/// The sheet's tallest: a title, the group names, the longest group, a
/// gap and the sentence, and the rule along its top.
const SHEET_ROWS: u16 = 13;

/// The narrowest a group's column is worth drawing: the letter, the label
/// and a word or two.
const GROUP_MIN: u16 = 20;

/// The label column inside a group.
const LABEL_W: usize = 11;

pub(super) fn render_space_menu(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    // A click outside the menu or the card backs out of it, as Esc does.
    hits.cover(area, Target::Dismiss);
    // A topic being read replaces the menu rather than sitting beside it:
    // there is one thing on the screen and one set of keys for it.
    if let Some(topic) = nav.space_menu.open_help() {
        let card = super::overlays::render_help_card(frame, nav, topic);
        hits.add(card, Target::Sheet);
        return;
    }
    let wanted = match nav.space_menu.section {
        SpaceMenuSection::Help => HELP_TOPICS.len() as u16 + 4,
        SpaceMenuSection::Actions => SHEET_ROWS,
    };
    // Above the hint bar, and under the transport where there is room.
    let height = wanted.min(area.height.saturating_sub(3));
    if height < 4 {
        return;
    }
    let y0 = area.bottom() - 1 - height;
    let sheet = Rect::new(area.x, y0, area.width, height);
    {
        let buf = frame.buffer_mut();
        veil(buf, Rect { height: area.height - 1, ..area });
    }
    frame.render_widget(Clear, sheet);
    frame.render_widget(Block::default().style(Style::default().bg(theme::overlay_bg())), sheet);
    hits.add(sheet, Target::Sheet);

    // The rule along the top, in the accent.
    let accent = theme::glow().accent;
    let rule = Style::default().fg(theme::dim_color(accent, 70)).bg(theme::overlay_bg());
    frame.render_widget(Paragraph::new(Span::styled("\u{2594}".repeat(usize::from(area.width)), rule)), Rect { height: 1, ..sheet });

    title_row(frame, Rect::new(sheet.x + 1, y0 + 1, sheet.width.saturating_sub(2), 1), nav);
    let body = Rect::new(sheet.x + 1, y0 + 2, sheet.width.saturating_sub(2), height.saturating_sub(4));
    let (key, says) = match (nav.space_menu.section, nav.space_menu.search.is_some()) {
        (_, true) => search_body(frame, body, nav, hits),
        (SpaceMenuSection::Actions, false) => {
            if body.width / SPACE_GROUPS.len() as u16 >= GROUP_MIN && body.height >= 8 {
                sheet_body(frame, body, nav, hits)
            } else {
                list_body(frame, body, nav, hits)
            }
        }
        (SpaceMenuSection::Help, false) => help_body(frame, body, nav, hits),
    };
    let buf = frame.buffer_mut();
    sentence(buf, Rect::new(sheet.x + 1, sheet.bottom() - 1, sheet.width.saturating_sub(2), 1), &key, &says);
}

/// `SPACE`, what has been typed or how to search, and Space again.
fn title_row(frame: &mut Frame, area: Rect, nav: &NavState) {
    let accent = theme::glow().accent;
    let bg = theme::overlay_bg();
    let tag = Style::default().fg(theme::bg_val()).bg(accent).add_modifier(Modifier::BOLD);
    let mut spans = vec![Span::styled(" SPACE ", tag), Span::styled("  ", Style::default().bg(bg))];
    match (&nav.space_menu.search, nav.space_menu.section) {
        (Some(text), _) => {
            spans.push(Span::styled("/ ", Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)));
            spans.push(Span::styled(text.clone(), Style::default().fg(theme::highlight_val()).bg(bg)));
            spans.push(Span::styled("\u{258F}", Style::default().fg(accent).bg(bg)));
        }
        (None, SpaceMenuSection::Help) => spans.push(Span::styled("help topics \u{00b7} tab: actions", theme::muted())),
        (None, SpaceMenuSection::Actions) => {
            spans.push(Span::styled("/", Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)));
            spans.push(Span::styled(" search every action and key \u{00b7} tab: help", theme::muted()));
        }
    }
    let right = "space again: play/stop";
    let line = fit_line(Line::from(spans), usize::from(area.width.saturating_sub(right.len() as u16 + 2)));
    frame.render_widget(Paragraph::new(line), area);
    if area.width > 60 {
        frame.render_widget(
            Paragraph::new(Span::styled(right, theme::muted())).alignment(Alignment::Right),
            area,
        );
    }
}

/// One action, as a row of the sheet or the list: its letter in the
/// accent, its label, as much of its description as `width` leaves.
fn action_line(row: usize, here: bool, width: usize) -> Line<'static> {
    let (key, label, desc) = SPACE_ACTIONS[row];
    let bg = if here { lighten(theme::bg_val(), 16) } else { theme::overlay_bg() };
    // Ctrl+K as `^k`, so every letter sits in one narrow column — after a
    // mark on the cursor's row, which says where it is on a terminal with
    // no colour to light it.
    let key = format!("{} {}", if here { '\u{25B6}' } else { ' ' }, row_key(key).0);
    let key_w = 5;
    let label_s = Style::default()
        .fg(if here { theme::highlight_val() } else { theme::normal_val() })
        .bg(bg)
        .add_modifier(if here { Modifier::BOLD } else { Modifier::empty() });
    let room = width.saturating_sub(key_w + LABEL_W + 1);
    let line = Line::from(vec![
        Span::styled(format!("{key:<key_w$}"), Style::default().fg(theme::glow().accent).bg(bg).add_modifier(Modifier::BOLD)),
        Span::styled(format!("{label:<LABEL_W$} "), label_s),
        Span::styled(phosphor_app::state::elide_right(desc, room), Style::default().fg(if here { theme::normal_val() } else { theme::quiet_val() }).bg(bg)),
    ]);
    // The cursor's row is lit to its column's edge.
    let pad = width.saturating_sub(line.width());
    let mut line = line;
    line.spans.push(Span::styled(" ".repeat(pad), Style::default().bg(bg)));
    line
}

/// What the sentence row says about an action: its key, and the whole of
/// what it does.
fn action_sentence(row: usize) -> (String, String) {
    let (key, label, desc) = SPACE_ACTIONS[row];
    (row_key(key).1, format!("{label} \u{2014} {desc}"))
}

/// The five groups side by side.
fn sheet_body(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) -> (String, String) {
    let col_w = area.width / SPACE_GROUPS.len() as u16;
    let mut row = 0;
    for (g, &(name, count)) in SPACE_GROUPS.iter().enumerate() {
        let x = area.x + g as u16 * col_w;
        let mut lines = vec![Line::from(Span::styled(name, theme::muted().add_modifier(Modifier::BOLD)))];
        for i in row..row + count {
            lines.push(action_line(i, nav.space_menu.cursor == i, usize::from(col_w.saturating_sub(2))));
        }
        let column = Rect::new(x, area.y + 1, col_w.saturating_sub(2), area.height.saturating_sub(1));
        frame.render_widget(Paragraph::new(lines), column);
        // The group's name takes the column's first line.
        rows_at(hits, column, row..row + count, 1, 0);
        row += count;
    }
    action_sentence(nav.space_menu.cursor.min(SPACE_ACTIONS.len() - 1))
}

/// The same items as one list, the group names between them, scrolled to
/// keep the cursor in sight: a screen too narrow for five columns.
fn list_body(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) -> (String, String) {
    let mut lines = Vec::new();
    let mut cursor_line = 0;
    let mut row = 0;
    // Each group's rows, and the line its first one is drawn on.
    let mut groups: [(std::ops::Range<usize>, usize); SPACE_GROUPS.len()] = std::array::from_fn(|_| (0..0, 0));
    for (g, &(name, count)) in SPACE_GROUPS.iter().enumerate() {
        lines.push(Line::from(Span::styled(name, theme::muted().add_modifier(Modifier::BOLD))));
        groups[g] = (row..row + count, lines.len());
        for i in row..row + count {
            if nav.space_menu.cursor == i {
                cursor_line = lines.len();
            }
            lines.push(action_line(i, nav.space_menu.cursor == i, usize::from(area.width)));
        }
        row += count;
    }
    let rows = usize::from(area.height).max(1);
    let first = (cursor_line + 1).saturating_sub(rows);
    frame.render_widget(Paragraph::new(lines).scroll((first as u16, 0)), area);
    for (items, line) in groups {
        rows_at(hits, area, items, line, first);
    }
    action_sentence(nav.space_menu.cursor.min(SPACE_ACTIONS.len() - 1))
}

/// Register the list's rows `items` as clickable: item `items.start` is on
/// line `line` of `area`'s text, the rest follow it, and the text is
/// scrolled down by `scroll` lines. A click on a row is the cursor put
/// there and Enter.
fn rows_at(hits: &mut HitMap, area: Rect, items: std::ops::Range<usize>, line: usize, scroll: usize) {
    let shown = scroll..scroll + usize::from(area.height);
    for (i, item) in items.enumerate() {
        if shown.contains(&(line + i)) {
            hits.add(Rect::new(area.x, area.y + (line + i - scroll) as u16, area.width, 1), Target::MenuRow(item));
        }
    }
}

/// What `/` has found: actions first, then keys from the help cards.
fn search_body(frame: &mut Frame, area: Rect, nav: &NavState, hit_map: &mut HitMap) -> (String, String) {
    let hits = nav.space_menu.hits();
    let width = usize::from(area.width);
    if hits.is_empty() {
        let empty = nav.space_menu.search.as_deref().is_none_or(|t| t.trim().is_empty());
        let say = if empty { "type a word: every action and every key in help" } else { "nothing has that \u{00b7} backspace widens it" };
        frame.render_widget(Paragraph::new(Span::styled(say, theme::dim())), area);
        return ("esc".to_string(), "back to the menu".to_string());
    }
    let rows = usize::from(area.height).max(1);
    let cursor = nav.space_menu.cursor.min(hits.len() - 1);
    let first = (cursor + 1).saturating_sub(rows);
    let lines: Vec<Line> = hits
        .iter()
        .enumerate()
        .skip(first)
        .take(rows)
        .map(|(i, hit)| match *hit {
            SpaceHit::Action(row) => action_line(row, i == cursor, width),
            SpaceHit::Key { topic, line } => key_line(topic, line, i == cursor, width),
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
    rows_at(hit_map, area, 0..hits.len(), 0, first);
    match hits[cursor] {
        SpaceHit::Action(row) => action_sentence(row),
        SpaceHit::Key { topic, line } => match HELP_TOPICS[topic].body[line] {
            HelpLine::Key(keys, does) => (keys.to_string(), format!("{does} \u{00b7} enter opens {}", HELP_TOPICS[topic].title)),
            _ => (String::new(), String::new()),
        },
    }
}

/// A key from a help card: the key, what it does, and the card it is on.
fn key_line(topic: usize, line: usize, here: bool, width: usize) -> Line<'static> {
    let HelpLine::Key(keys, does) = HELP_TOPICS[topic].body[line] else { return Line::from("") };
    let bg = if here { lighten(theme::bg_val(), 16) } else { theme::overlay_bg() };
    let card = format!("  {}", HELP_TOPICS[topic].title);
    let room = width.saturating_sub(16 + card.chars().count());
    let mark = if here { '\u{25B6}' } else { ' ' };
    let mut spans = vec![
        Span::styled(format!("{mark} {:<13} ", phosphor_app::state::elide_right(keys, 13)), Style::default().fg(theme::glow().accent).bg(bg)),
        Span::styled(phosphor_app::state::elide_right(does, room), Style::default().fg(if here { theme::highlight_val() } else { theme::normal_val() }).bg(bg)),
    ];
    let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    spans.push(Span::styled(" ".repeat(width.saturating_sub(used + card.chars().count())), Style::default().bg(bg)));
    spans.push(Span::styled(card, Style::default().fg(theme::quiet_val()).bg(bg)));
    Line::from(spans)
}

/// The help topics, Tab from the actions.
fn help_body(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) -> (String, String) {
    let rows = usize::from(area.height).max(1);
    let cursor = nav.space_menu.cursor.min(HELP_TOPICS.len() - 1);
    let first = (cursor + 1).saturating_sub(rows);
    let lines: Vec<Line> = HELP_TOPICS
        .iter()
        .enumerate()
        .skip(first)
        .take(rows)
        .map(|(i, topic)| {
            let here = i == cursor;
            let bg = if here { lighten(theme::bg_val(), 16) } else { theme::overlay_bg() };
            let s = Style::default().fg(if here { theme::highlight_val() } else { theme::normal_val() }).bg(bg);
            fit_line(
                Line::from(vec![
                    Span::styled(if here { "\u{25B6} " } else { "  " }, s),
                    Span::styled(format!("{:<20}", topic.title), s),
                    Span::styled(topic.summary, theme::quiet()),
                ]),
                usize::from(area.width),
            )
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
    rows_at(hits, area, 0..HELP_TOPICS.len(), 0, first);
    // The tour's row starts the tour rather than opening a card.
    let does = if HELP_TOPICS[cursor].title == phosphor_app::state::TOUR_TOPIC { "starts the" } else { "reads" };
    ("enter".to_string(), format!("{does} {}: {}", HELP_TOPICS[cursor].title, HELP_TOPICS[cursor].summary))
}
