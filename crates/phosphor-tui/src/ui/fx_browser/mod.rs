//! The effects browser, drawn on the add browser's sheet: sections down
//! the left, the open section's entries in the middle, and a card for the
//! one under the cursor — or, on a small terminal, two columns and the card
//! folded into two lines. A row the strip cannot take is drawn dimmed, its
//! reason in place of its words.
//!
//! What is listed, where the cursor is and why a row is refused are
//! `phosphor_app`'s (`state::fx_browser`); this draws it.

mod card;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ratatui::Frame;

use phosphor_app::sound_ref::{Resolved, SoundRef};
use phosphor_app::state::fx_browser::{Entry, FxColumn, Section};
use phosphor_app::state::NavState;

use super::hit::{HitMap, List, Target};
use super::kit::browser::{self, section_row, text, ItemRow, SectionRow, Tone};
use super::kit::sheet::sentence;
use crate::theme;

/// Draw the browser over whatever is on the screen.
pub(super) fn render(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    let Some(sheet) = browser::sheet(buf, area) else { return };
    header(buf, nav, sheet.header, sheet.wide);
    if sheet.wide {
        if sheet.body.height >= 4 {
            let (left, list_area, card_area) = browser::wide_columns(buf, sheet.body);
            sections(buf, nav, left, hits);
            list(buf, nav, list_area, true, hits);
            card::render(buf, nav, card_area);
        }
        let (key, words) = card::enter_sentence(nav);
        sentence(buf, sheet.foot, key, &words);
    } else {
        if sheet.body.height >= 2 {
            let (left, list_area) = browser::small_columns(buf, sheet.body);
            sections(buf, nav, left, hits);
            list(buf, nav, list_area, false, hits);
        }
        card::folded(buf, nav, sheet.foot);
    }
}

/// The top row: the tag, the search, and what the effect goes on.
fn header(buf: &mut Buffer, nav: &NavState, row: Rect, wide: bool) {
    let hint = if wide { "filter: effects, midi effects, processes" } else { "filter" };
    let x = browser::tag_and_search(buf, row, " FX ", nav.fx_menu.filter.as_deref(), hint);
    let on = match (nav.loop_fx(), nav.layer_rack()) {
        (Some(circle), _) => format!("on the circle {}", circle.name),
        (None, Some((_, layer))) => format!("on layer {}", layer + 1),
        (None, None) => nav.current_track().map_or_else(String::new, |t| format!("on {}", t.name)),
    };
    browser::header_right(buf, row, x, &on);
}

/// The colour a section is marked in: a track colour, so every theme has
/// one.
pub(super) fn section_colour(section: Section) -> Color {
    theme::track_color(match section {
        Section::Recent => 7,
        Section::Favourites => 6,
        Section::EqFilter => 3,
        Section::Dynamics => 0,
        Section::Drive => 1,
        Section::Space => 4,
        Section::Pitch => 2,
        Section::Midi => 5,
        Section::Processing => 1,
        Section::Plugins => 4,
    })
}

/// How many rows a section offers: its entries, or for the plugins every
/// effect plugin installed.
fn count(nav: &NavState, section: Section) -> usize {
    match section {
        Section::Plugins => phosphor_app::plugins::installed(false).len(),
        section => nav.fx_menu.section_items(section).len(),
    }
}

/// The sections, down the left.
fn sections(buf: &mut Buffer, nav: &NavState, area: Rect, hits: &mut HitMap) {
    let menu = &nav.fx_menu;
    let short = area.width < 16;
    let mut y = area.y;
    if !short && area.height > 12 {
        text(buf, area.x, y, "SECTION", theme::muted().bg(theme::overlay_bg()).add_modifier(Modifier::BOLD));
        y += 1;
    }
    // Shown so the cursor's section is always on screen: a short column
    // scrolls rather than hiding where the keys are.
    let room = usize::from(area.bottom().saturating_sub(y));
    let gap = !short && area.height > 14;
    let first = (menu.section.index() + 1).saturating_sub(room.saturating_sub(usize::from(gap)));
    for (i, &section) in Section::ALL.iter().enumerate().skip(first) {
        // A gap between the player's own lists and the catalogue.
        if gap && section == Section::EqFilter {
            y += 1;
        }
        if y >= area.bottom() {
            break;
        }
        let r = Rect::new(area.x, y, area.width, 1);
        hits.add(r, Target::Row(List::FxSections, i));
        let open = section == menu.section;
        let n = count(nav, section);
        let row = SectionRow {
            mark: match section {
                Section::Recent => '\u{25F7}',
                Section::Favourites => '\u{2605}',
                _ => '\u{258C}',
            },
            colour: section_colour(section),
            name: if short { section.short() } else { section.label() },
            count: (!short).then_some(n),
            open,
            focus: open && menu.column == FxColumn::Sections,
            empty: n == 0 && menu.filter.is_some(),
        };
        section_row(buf, r, &row);
        y += 1;
    }
}

/// The open section's rows — its title over them on a wide sheet, and the
/// recent strip at its foot.
fn list(buf: &mut Buffer, nav: &NavState, area: Rect, wide: bool, hits: &mut HitMap) {
    let menu = &nav.fx_menu;
    if area.width < 8 || area.height == 0 {
        return;
    }
    let bg = theme::overlay_bg();
    let colour = section_colour(menu.section);
    let mut body = area;
    if wide {
        let title = ratatui::style::Style::default().fg(colour).bg(bg).add_modifier(Modifier::BOLD);
        text(buf, area.x, area.y, &menu.section.label().to_uppercase(), title);
        body = Rect { y: area.y + 2, height: area.height.saturating_sub(2), ..area };
        if menu.filter.is_none() && body.height >= 10 {
            let recent: Vec<(String, Color, bool)> = menu
                .prefs
                .recent
                .iter()
                .map(|&e| (e.label(), section_colour(phosphor_app::state::fx_browser::catalog::section_of(e)), true))
                .collect();
            browser::recent_strip(buf, Rect { y: body.bottom() - 3, height: 3, ..body }, &recent, hits);
            body.height -= 4;
        }
    }
    let items = menu.items();
    if items.is_empty() {
        let said = match (menu.filter.is_some(), menu.section) {
            (true, _) => "nothing here matches \u{b7} esc clears",
            (false, Section::Recent) => "nothing added yet \u{b7} what you add lands here",
            (false, Section::Favourites) => "no favourites yet \u{b7} * stars a row",
            _ => "nothing here",
        };
        let room = usize::from(body.width.saturating_sub(2));
        text(buf, body.x + 2, body.y, &phosphor_app::state::elide_right(said, room), theme::dim().bg(bg));
        return;
    }
    let cursor = menu.row();
    let height = usize::from(body.height);
    let first = (cursor.unwrap_or(0) + 1).saturating_sub(height);
    let wanted = menu.filter.as_deref().unwrap_or_default().to_lowercase();
    // A star is a button of its own — not while finding, where the key it
    // presses is a letter of the find.
    let stars = menu.filter.is_none();
    // Each entry, and an open effect's presets under it.
    let open = menu.unfolded.as_ref();
    let rows = menu.rows();
    for (i, &(entry, preset)) in rows.iter().enumerate().skip(first).take(height) {
        let r = Rect::new(body.x, body.y + (i - first) as u16, body.width, 1);
        if let (Some(p), Some(open)) = (preset, open) {
            preset_row(buf, r, nav, &open.rows[p], cursor == Some(i), &wanted);
            hits.add(r, Target::Row(List::FxMenu, i));
            if stars {
                hits.add(Rect::new(r.x + 1, r.y, 1, 1).intersection(r), Target::RowKey(List::FxMenu, i, '*'));
            }
            continue;
        }
        let refused = nav.fx_entry_refusal(entry);
        let words = match (&refused, entry) {
            (Some(why), _) => why.clone(),
            (None, Entry::Plugins) => format!("{} installed \u{b7} enter opens the list", count(nav, Section::Plugins)),
            (None, entry) => entry.line().to_string(),
        };
        let label = match entry {
            Entry::Plugins => "plugins \u{203a}".to_string(),
            entry => entry.label(),
        };
        let row = ItemRow {
            name: &label,
            count: "",
            words: &words,
            here: cursor == Some(i),
            focused: menu.column == FxColumn::List,
            star: menu.prefs.is_favourite(entry),
            indent: 0,
            colour: section_colour(phosphor_app::state::fx_browser::catalog::section_of(entry)),
            tone: if refused.is_some() { Tone::Refused } else { Tone::Live },
            wanted: &wanted,
        };
        browser::item_row(buf, r, &row);
        hits.add(r, Target::Row(List::FxMenu, i));
        if entry != Entry::Plugins && stars {
            hits.add(Rect::new(r.x + 1, r.y, 1, 1).intersection(r), Target::RowKey(List::FxMenu, i, '*'));
        }
    }
    browser::more_below(buf, body, rows.len().saturating_sub(first + height));
}

/// One preset open under its effect: indented, its star, and whose it is.
fn preset_row(buf: &mut Buffer, r: Rect, nav: &NavState, (name, sound): &(String, Resolved), here: bool, wanted: &str) {
    let own = matches!(sound, Resolved::EffectPreset(..));
    let star = SoundRef::of(sound).is_some_and(|s| nav.favourites().contains(&s));
    let row = ItemRow {
        name,
        count: "",
        words: if own { "yours" } else { "factory preset" },
        here,
        focused: nav.fx_menu.column == FxColumn::List,
        star,
        indent: 2,
        colour: sound.effect().map_or(theme::normal_val(), |fx| {
            section_colour(phosphor_app::state::fx_browser::catalog::section_of(Entry::Fx(fx)))
        }),
        tone: Tone::Live,
        wanted,
    };
    browser::item_row(buf, r, &row);
}
