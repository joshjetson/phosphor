//! The browser sheet both browsers are drawn on — the add browser (Space A)
//! and the effects browser (`a` in a rack): the frame over the dimmed
//! screen, the column of families or sections down its left, and the rows
//! of the list beside it.
//!
//! One frame, one row painter, so the two browsers cannot drift apart: a
//! cursor bar, a star, a lit search match or a dimmed row means the same
//! in both. What each browser lists, and its card, are its own.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use phosphor_app::state::elide_right;

use super::put_str;
use super::sheet::veil;
use crate::theme::{self, blend, lighten};

/// The narrowest and shortest a sheet with three columns is drawn in; under
/// either, the folded layout.
pub(crate) const WIDE_W: u16 = 100;
pub(crate) const WIDE_H: u16 = 26;

/// Where a sheet's parts go, once its frame is drawn.
pub(crate) struct Sheet {
    /// Three columns and a sentence row, or the folded small layout.
    pub wide: bool,
    /// The top row: a tag, the search, a word on the right.
    pub header: Rect,
    /// The columns.
    pub body: Rect,
    /// The sentence row on a wide sheet; the two folded lines of the card
    /// on a small one.
    pub foot: Rect,
}

/// Dim the screen and draw the sheet's frame over it, leaving the bottom
/// bar, which keeps saying the mode and keys. `None` on a screen too small
/// for a sheet at all.
pub(crate) fn sheet(buf: &mut Buffer, area: Rect) -> Option<Sheet> {
    let behind = Rect { height: area.height.saturating_sub(1), ..area };
    veil(buf, behind);
    let wide = area.width >= WIDE_W && area.height >= WIDE_H;
    let sheet = if wide {
        let mx = if area.width >= 140 { 4 } else { 1 };
        let my = if area.height >= 36 { 3 } else { 1 };
        Rect::new(area.x + mx, area.y + my, area.width - 2 * mx, area.height.saturating_sub(my + 1))
    } else {
        // The whole screen under the top bar: a small terminal has no room
        // for a floating box.
        Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2))
    };
    if sheet.width < 20 || sheet.height < 6 {
        return None;
    }
    let bg = theme::overlay_bg();
    fill(buf, sheet, bg);
    let edge = Style::default().fg(blend(theme::bg_val(), theme::glow().accent, 60)).bg(bg);
    if wide {
        frame_box(buf, sheet, edge);
    } else {
        for x in sheet.left()..sheet.right() {
            buf[(x, sheet.y)].set_char('\u{2594}').set_style(edge);
        }
    }
    let inner = if wide {
        Rect::new(sheet.x + 2, sheet.y + 1, sheet.width - 4, sheet.height - 2)
    } else {
        Rect::new(sheet.x + 1, sheet.y + 1, sheet.width - 2, sheet.height - 1)
    };
    let header = Rect { height: 1, ..inner };
    Some(if wide {
        rule(buf, sheet.x + 1, inner.y + 1, sheet.width - 2);
        rule(buf, sheet.x + 1, inner.bottom() - 2, sheet.width - 2);
        Sheet {
            wide,
            header,
            body: Rect::new(inner.x, inner.y + 3, inner.width, inner.height.saturating_sub(6)),
            foot: Rect::new(sheet.x + 1, inner.bottom() - 1, sheet.width - 2, 1),
        }
    } else {
        Sheet {
            wide,
            header,
            body: Rect::new(inner.x, inner.y + 1, inner.width, inner.height.saturating_sub(3)),
            foot: Rect::new(sheet.x, inner.bottom() - 2, sheet.width, 2),
        }
    })
}

/// How wide the sections column is on a wide sheet, its gap included.
pub(crate) const SECTIONS_W: u16 = 22;

/// How wide it is on a small sheet.
const SMALL_SECTIONS_W: u16 = 12;

/// The wide sheet's three columns, ruled apart: the sections, the list and
/// the card.
pub(crate) fn wide_columns(buf: &mut Buffer, body: Rect) -> (Rect, Rect, Rect) {
    let sections = Rect { width: SECTIONS_W - 3, ..body };
    rule_down(buf, body.x + SECTIONS_W - 2, body.y.saturating_sub(1), body.height + 1);
    let rest = body.width.saturating_sub(SECTIONS_W);
    let list_w = (rest * 45 / 100).clamp(30, 60);
    let list = Rect::new(body.x + SECTIONS_W, body.y, list_w, body.height);
    let card_x = list.right() + 3;
    rule_down(buf, card_x - 2, body.y.saturating_sub(1), body.height + 1);
    let card = Rect::new(card_x, body.y, body.right().saturating_sub(card_x), body.height);
    (sections, list, card)
}

/// The small sheet's two columns: short section names, and the list.
pub(crate) fn small_columns(buf: &mut Buffer, body: Rect) -> (Rect, Rect) {
    let fw = SMALL_SECTIONS_W;
    rule_down(buf, body.x + fw + 1, body.y, body.height);
    let list = Rect::new(body.x + fw + 3, body.y, body.width.saturating_sub(fw + 3), body.height);
    (Rect { width: fw, ..body }, list)
}

/// The last four added, one key each, at the foot of a list: each a name,
/// its colour, and whether it can still be added. A click on one presses
/// its digit.
pub(crate) fn recent_strip(buf: &mut Buffer, r: Rect, recent: &[(String, Color, bool)], hits: &mut crate::ui::hit::HitMap) {
    let bg = theme::overlay_bg();
    let line = Style::default().fg(lighten(bg, 10)).bg(bg);
    for x in r.left()..r.right() {
        buf[(x, r.y)].set_char('\u{2508}').set_style(line);
    }
    text(buf, r.x, r.y + 1, "\u{25F7} RECENT", theme::muted().bg(bg).add_modifier(Modifier::BOLD));
    if recent.is_empty() {
        text(buf, r.x + 10, r.y + 1, "nothing yet", theme::dim().bg(bg));
        return;
    }
    let hint = "1\u{2013}4 adds one";
    text(buf, r.right().saturating_sub(hint.chars().count() as u16), r.y + 1, hint, theme::dim().bg(bg));
    let mut x = r.x;
    for (i, (name, colour, alive)) in recent.iter().enumerate() {
        let label = elide_right(name, 16);
        let need = label.chars().count() as u16 + 5;
        if x + need > r.right() {
            break;
        }
        let key = Style::default().fg(theme::glow().accent).bg(bg).add_modifier(Modifier::BOLD);
        let start = x;
        let digit = char::from(b'1' + i as u8);
        x = text(buf, x, r.y + 2, &digit.to_string(), key) + 1;
        let chip = if *alive {
            Style::default().fg(lighten(*colour, 40)).bg(blend(bg, *colour, 30))
        } else {
            Style::default().fg(theme::rec_active_val()).bg(bg)
        };
        x = text(buf, x, r.y + 2, &format!(" {label} "), chip);
        let target = crate::ui::hit::Target::Key(crossterm::event::KeyCode::Char(digit), crossterm::event::KeyModifiers::NONE);
        hits.add(Rect::new(start, r.y + 2, x - start, 1), target);
        x += 2;
    }
}

/// The header's left end: the tag, and the search — what is typed with a
/// caret, or `hint` while nothing is. Answers the column after what was
/// typed: the hint gives way to whatever the header says on its right.
pub(crate) fn tag_and_search(buf: &mut Buffer, row: Rect, tag: &str, typed: Option<&str>, hint: &str) -> u16 {
    let bg = theme::overlay_bg();
    let accent = theme::glow().accent;
    let mut x = text(buf, row.x, row.y, tag, Style::default().fg(theme::bg_val()).bg(accent).add_modifier(Modifier::BOLD));
    x = text(buf, x + 1, row.y, "/", Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)) + 1;
    match typed {
        Some(typed) => {
            x = text(buf, x, row.y, typed, Style::default().fg(theme::highlight_val()).bg(bg).add_modifier(Modifier::BOLD));
            text(buf, x, row.y, "\u{258F}", Style::default().fg(accent).bg(bg));
        }
        None => {
            text(buf, x, row.y, hint, theme::muted().bg(bg));
        }
    }
    x
}

/// The header's right end: `words`, cut to what is left after column
/// `after` and a little room.
pub(crate) fn header_right(buf: &mut Buffer, row: Rect, after: u16, words: &str) {
    let room = usize::from(row.width.saturating_sub(after - row.x + 12));
    let words = elide_right(words, room);
    let w = words.chars().count() as u16;
    text(buf, row.right().saturating_sub(w), row.y, &words, theme::normal().bg(theme::overlay_bg()));
}

/// One row of the families or sections column.
pub(crate) struct SectionRow<'a> {
    pub mark: char,
    pub colour: Color,
    pub name: &'a str,
    /// How many it holds, on the right; `None` on a short column.
    pub count: Option<usize>,
    /// The open one.
    pub open: bool,
    /// The open one, with the keys in this column.
    pub focus: bool,
    /// Nothing in it answers the search.
    pub empty: bool,
}

pub(crate) fn section_row(buf: &mut Buffer, r: Rect, row: &SectionRow) {
    let bg = theme::overlay_bg();
    let row_bg = if row.focus { lighten(theme::bg_val(), 16) } else if row.open { lighten(theme::bg_val(), 9) } else { bg };
    fill(buf, r, row_bg);
    let mark_fg = if row.empty { theme::dim_val() } else if row.open { row.colour } else { blend(bg, row.colour, 70) };
    put_str(buf, r.x, r.y, &row.mark.to_string(), Style::default().fg(mark_fg).bg(row_bg));
    let fg = if row.empty { theme::dim_val() } else if row.open { theme::highlight_val() } else { theme::normal_val() };
    let style = Style::default().fg(fg).bg(row_bg);
    let name = elide_right(row.name, usize::from(r.width.saturating_sub(2)));
    text(buf, r.x + 2, r.y, &name, if row.open { style.add_modifier(Modifier::BOLD) } else { style });
    // The count where it fits beside the name; a long name keeps its
    // words and goes without.
    if let Some(count) = row.count {
        let n = count.to_string();
        // The mark and its gap, the name, a space, the count, a margin.
        let fits = 2 + name.chars().count() + 1 + n.len() < usize::from(r.width);
        if fits {
            text(buf, r.right().saturating_sub(n.len() as u16 + 1), r.y, &n, theme::muted().bg(row_bg));
        }
    }
}

/// How a list row reads.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// Ready to add.
    Live,
    /// Gone or broken — not installed, its file lost: red.
    Gone,
    /// There, but refused where the browser is open: dimmed.
    Refused,
}

/// One row of a browser's list.
pub(crate) struct ItemRow<'a> {
    pub name: &'a str,
    /// A number between the name and the words — a patch count — or empty.
    pub count: &'a str,
    pub words: &'a str,
    /// The cursor's row.
    pub here: bool,
    /// The keys are in the list.
    pub focused: bool,
    pub star: bool,
    /// Steps in under the row above: a patch under its instrument.
    pub indent: u16,
    pub colour: Color,
    pub tone: Tone,
    /// The search, lower case, whose letters are lit in the name.
    pub wanted: &'a str,
}

/// The cursor's bar, a star, the name (its matched letters lit), the
/// count, and a few words.
pub(crate) fn item_row(buf: &mut Buffer, r: Rect, row: &ItemRow) {
    let bg = theme::overlay_bg();
    let row_bg = if row.here && row.focused {
        lighten(theme::bg_val(), 16)
    } else if row.here {
        lighten(theme::bg_val(), 9)
    } else {
        bg
    };
    fill(buf, r, row_bg);
    let accent = theme::glow().accent;
    if row.here {
        text(buf, r.x, r.y, "\u{258C}", Style::default().fg(accent).bg(row_bg));
    }
    if row.star {
        text(buf, r.x + 1, r.y, "\u{2605}", Style::default().fg(blend(bg, accent, 80)).bg(row_bg));
    }
    let w = usize::from(r.width);
    let name_fg = match row.tone {
        Tone::Gone => theme::rec_active_val(),
        Tone::Refused => theme::dim_val(),
        Tone::Live if row.here => theme::highlight_val(),
        Tone::Live => blend(bg, row.colour, 90),
    };
    let indent = row.indent;
    let name_w = (w.saturating_sub(4) / 2).clamp(6, 22) - usize::from(indent) * 2;
    let name_x = r.x + 3 + indent * 2;
    if indent > 0 {
        text(buf, name_x - 2, r.y, "\u{203A}", theme::dim().bg(row_bg));
    }
    let shown = elide_right(row.name, name_w);
    let style = Style::default().fg(name_fg).bg(row_bg);
    text(buf, name_x, r.y, &shown, if row.here { style.add_modifier(Modifier::BOLD) } else { style });
    // The letters the search matched, lit, so the eye sees why it is here.
    if let Some((at, len)) = phosphor_app::state::add_browser::filter::find(&shown, row.wanted) {
        let lit: String = shown.chars().skip(at).take(len).collect();
        text(buf, name_x + at as u16, r.y, &lit, Style::default().fg(accent).bg(row_bg).add_modifier(Modifier::BOLD));
    }
    let count_end = r.x + 3 + 2 + name_w as u16 + 4;
    if !row.count.is_empty() && count_end <= r.right() {
        text(buf, count_end - row.count.len() as u16, r.y, row.count, Style::default().fg(theme::normal_val()).bg(row_bg));
    }
    // Without a count, the words take its column too.
    let words_x = if row.count.is_empty() { r.x + 3 + name_w as u16 + 2 } else { count_end + 2 };
    if words_x + 4 < r.right() {
        let room = usize::from(r.right() - words_x);
        let fg = match row.tone {
            Tone::Gone => theme::rec_active_val(),
            Tone::Refused => theme::dim_val(),
            Tone::Live if row.here => theme::normal_val(),
            Tone::Live => theme::quiet_val(),
        };
        text(buf, words_x, r.y, &elide_right(row.words, room), Style::default().fg(fg).bg(row_bg));
    }
}

/// "▾3" at the column's foot when rows run past it.
pub(crate) fn more_below(buf: &mut Buffer, body: Rect, below: usize) {
    if below == 0 || body.height == 0 {
        return;
    }
    let more = format!("\u{25BE}{below}");
    let x = body.right().saturating_sub(more.chars().count() as u16);
    text(buf, x, body.bottom() - 1, &more, theme::amber_bright().bg(theme::overlay_bg()));
}

/// Words wrapped into `area` from row `y`, the last line cut with `…`.
/// Answers the row after the last one written.
pub(crate) fn wrap_into(buf: &mut Buffer, area: Rect, mut y: u16, words: &str, style: Style) -> u16 {
    let width = usize::from(area.width);
    let mut line = String::new();
    for word in words.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            if y >= area.bottom() {
                return y;
            }
            text(buf, area.x, y, &line, style);
            y += 1;
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() && y < area.bottom() {
        text(buf, area.x, y, &elide_right(&line, width), style);
        y += 1;
    }
    y
}

/// Text at `(x, y)`, clipped to the buffer; answers the column after it.
pub(crate) fn text(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) -> u16 {
    put_str(buf, x, y, s, style);
    x.saturating_add(s.chars().count() as u16)
}

pub(crate) fn fill(buf: &mut Buffer, area: Rect, bg: Color) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_char(' ').set_style(Style::default().bg(bg));
        }
    }
}

/// A rule across, in the sheet's quiet line colour.
pub(crate) fn rule(buf: &mut Buffer, x: u16, y: u16, w: u16) {
    let style = Style::default().fg(lighten(theme::overlay_bg(), 10)).bg(theme::overlay_bg());
    for i in 0..w {
        put_str(buf, x + i, y, "\u{2500}", style);
    }
}

/// A rule down.
pub(crate) fn rule_down(buf: &mut Buffer, x: u16, y: u16, h: u16) {
    let style = Style::default().fg(lighten(theme::overlay_bg(), 10)).bg(theme::overlay_bg());
    for i in 0..h {
        put_str(buf, x, y + i, "\u{2502}", style);
    }
}

/// A box with rounded corners.
pub(crate) fn frame_box(buf: &mut Buffer, r: Rect, style: Style) {
    if r.width < 2 || r.height < 2 {
        return;
    }
    let (right, bottom) = (r.right() - 1, r.bottom() - 1);
    for x in r.x + 1..right {
        put_str(buf, x, r.y, "\u{2500}", style);
        put_str(buf, x, bottom, "\u{2500}", style);
    }
    for y in r.y + 1..bottom {
        put_str(buf, r.x, y, "\u{2502}", style);
        put_str(buf, right, y, "\u{2502}", style);
    }
    put_str(buf, r.x, r.y, "\u{256D}", style);
    put_str(buf, right, r.y, "\u{256E}", style);
    put_str(buf, r.x, bottom, "\u{2570}", style);
    put_str(buf, right, bottom, "\u{256F}", style);
}
