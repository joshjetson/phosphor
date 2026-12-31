//! The add browser, drawn: a sheet over the dimmed screen with the families
//! down the left, the open family's rows in the middle and a card for the
//! row under the cursor on the right — or, on a small terminal, the whole
//! screen under the top bar with the card folded into two lines.
//!
//! What is listed and where the cursor is are `phosphor_app`'s
//! (`state::add_browser`); this draws it. The sheet's last row says in full
//! what Enter will do.

mod card;
mod list;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;

use phosphor_app::state::add_browser::{catalog, Column, Family, InstrumentPick, Item, Pick};
use phosphor_app::state::{elide_right, InstrumentType, NavState};

use super::hit::{HitMap, List, Target};
use super::kit::put_str;
use super::kit::sheet::{sentence, veil};
use crate::theme::{self, blend, lighten};

/// The narrowest and shortest a sheet with three columns is drawn in; under
/// either, the folded layout.
const WIDE_W: u16 = 100;
const WIDE_H: u16 = 26;

/// How wide the families column is, its gap included.
const FAMILIES_W: u16 = 22;

/// Draw the browser over whatever is on the screen.
pub(super) fn render(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    // Everything but the bottom bar, which keeps saying the mode and keys.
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
        return;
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
    header(buf, nav, Rect { height: 1, ..inner }, wide);
    if wide {
        rule(buf, sheet.x + 1, inner.y + 1, sheet.width - 2);
        let body = Rect::new(inner.x, inner.y + 3, inner.width, inner.height.saturating_sub(6));
        wide_body(buf, nav, body, hits);
        rule(buf, sheet.x + 1, inner.bottom() - 2, sheet.width - 2);
        let (key, words) = enter_sentence(nav);
        sentence(buf, Rect::new(sheet.x + 1, inner.bottom() - 1, sheet.width - 2, 1), key, &words);
    } else {
        let body = Rect::new(inner.x, inner.y + 1, inner.width, inner.height.saturating_sub(3));
        small_body(buf, nav, body, hits);
        card::folded(buf, nav, Rect::new(sheet.x, inner.bottom() - 2, sheet.width, 2));
    }
}

/// Three columns: families, the list, the card.
fn wide_body(buf: &mut Buffer, nav: &NavState, body: Rect, hits: &mut HitMap) {
    if body.height < 4 {
        return;
    }
    families(buf, nav, Rect { width: FAMILIES_W - 3, ..body }, hits);
    rule_down(buf, body.x + FAMILIES_W - 2, body.y.saturating_sub(1), body.height + 1);
    let rest = body.width.saturating_sub(FAMILIES_W);
    let list_w = (rest * 45 / 100).clamp(30, 60);
    let list_area = Rect::new(body.x + FAMILIES_W, body.y, list_w, body.height);
    list::render(buf, nav, list_area, true, hits);
    let card_x = list_area.right() + 3;
    rule_down(buf, card_x - 2, body.y.saturating_sub(1), body.height + 1);
    let card_area = Rect::new(card_x, body.y, body.right().saturating_sub(card_x), body.height);
    card::render(buf, nav, card_area, hits);
}

/// Two columns: families with short names, and the list — or the patches,
/// with the patch column open.
fn small_body(buf: &mut Buffer, nav: &NavState, body: Rect, hits: &mut HitMap) {
    if body.height < 2 {
        return;
    }
    let fw = 12;
    families(buf, nav, Rect { width: fw, ..body }, hits);
    rule_down(buf, body.x + fw + 1, body.y, body.height);
    let list_area = Rect::new(body.x + fw + 3, body.y, body.width.saturating_sub(fw + 3), body.height);
    list::render(buf, nav, list_area, false, hits);
}

/// The top row: the tag, the search, and where the track will land.
fn header(buf: &mut Buffer, nav: &NavState, row: Rect, wide: bool) {
    let bg = theme::overlay_bg();
    let modal = &nav.instrument_modal;
    let accent = theme::glow().accent;
    let tag = match modal.target {
        InstrumentPick::NewTrack => " ADD ",
        InstrumentPick::PadSource { .. } => " PAD ",
        InstrumentPick::DreamLayer { .. } => " LAYER ",
    };
    let mut x = text(buf, row.x, row.y, tag, Style::default().fg(theme::bg_val()).bg(accent).add_modifier(Modifier::BOLD));
    x = text(buf, x + 1, row.y, "/", Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)) + 1;
    match modal.filter.as_deref() {
        Some(typed) => {
            x = text(buf, x, row.y, typed, Style::default().fg(theme::highlight_val()).bg(bg).add_modifier(Modifier::BOLD));
            text(buf, x, row.y, "\u{258F}", Style::default().fg(accent).bg(bg));
        }
        None => {
            let hint = if wide { "filter: instruments, kits, patch names" } else { "filter" };
            text(buf, x, row.y, hint, theme::muted().bg(bg));
        }
    }
    let right = match modal.target {
        InstrumentPick::NewTrack => lands(nav, wide),
        InstrumentPick::PadSource { .. } | InstrumentPick::DreamLayer { .. } => modal.title(),
    };
    let room = usize::from(row.width.saturating_sub(x - row.x + 12));
    let right = elide_right(&right, room);
    let w = right.chars().count() as u16;
    text(buf, row.right().saturating_sub(w), row.y, &right, theme::normal().bg(bg));
}

/// Where Space A's track lands, in words: `lands after 4 bass · armed`.
fn lands(nav: &NavState, wide: bool) -> String {
    let landing = nav.new_track_landing();
    let after = landing
        .at
        .checked_sub(1)
        .and_then(|i| nav.tracks.get(i).map(|t| (i, t)))
        .map(|(i, t)| if wide { format!("{} {}", i + 1, t.name) } else { t.name.clone() });
    let place = match (after, landing.group.and_then(|g| nav.tracks.iter().find(|t| t.mixer_id == Some(g)))) {
        (_, Some(group)) if landing.unfold.is_some() || wide => format!("into {}", group.name),
        (Some(after), _) => format!("after {after}"),
        (None, _) => "first".to_string(),
    };
    if wide { format!("lands {place} \u{b7} armed") } else { place }
}

/// The families, down the left: a mark, the name, how many it holds.
fn families(buf: &mut Buffer, nav: &NavState, area: Rect, hits: &mut HitMap) {
    let modal = &nav.instrument_modal;
    let bg = theme::overlay_bg();
    let short = area.width < 16;
    let mut y = area.y;
    if !short && area.height > 9 {
        text(buf, area.x, y, "FAMILY", theme::muted().bg(bg).add_modifier(Modifier::BOLD));
        y += 1;
    }
    let plugins = nav.add_plugins();
    for (i, &family) in modal.families().iter().enumerate() {
        if y >= area.bottom() {
            break;
        }
        // A gap between the player's own lists and the catalogue.
        if family == Family::Synths && modal.families().len() > 2 && !short && area.height > 12 {
            y += 1;
        }
        let count = modal
            .family_items(family, plugins)
            .iter()
            .filter(|i| matches!(i, Item::Pick(_) | Item::UserKit(_) | Item::Favourite(_)))
            .count();
        let open = family == modal.family;
        let focus = open && modal.column == Column::Families;
        let row_bg = if focus { lighten(theme::bg_val(), 16) } else if open { lighten(theme::bg_val(), 9) } else { bg };
        fill(buf, Rect::new(area.x, y, area.width, 1), row_bg);
        hits.add(Rect::new(area.x, y, area.width, 1), Target::Row(List::Families, i));
        let empty = count == 0 && modal.filter.is_some();
        let fc = family_colour(family);
        let mark = match family {
            Family::Recent => '\u{25F7}',
            Family::Favourites => '\u{2605}',
            _ => '\u{258C}',
        };
        let mark_fg = if empty { theme::dim_val() } else if open { fc } else { blend(bg, fc, 70) };
        buf[(area.x, y)].set_char(mark).set_style(Style::default().fg(mark_fg).bg(row_bg));
        let name = if short && family == Family::Favourites { "Faves" } else { family.label() };
        let fg = if empty { theme::dim_val() } else if open { theme::highlight_val() } else { theme::normal_val() };
        let style = Style::default().fg(fg).bg(row_bg);
        text(buf, area.x + 2, y, name, if open { style.add_modifier(Modifier::BOLD) } else { style });
        if !short {
            let n = count.to_string();
            text(buf, area.right().saturating_sub(n.len() as u16 + 1), y, &n, theme::muted().bg(row_bg));
        }
        y += 1;
    }
    // What the plugin scan found, under the families on a tall sheet.
    if !short && modal.target == InstrumentPick::NewTrack && y + 3 < area.bottom() {
        y += 1;
        text(buf, area.x, y, "plugins", theme::dim().bg(bg));
        let line = nav.plugin_scan.line();
        let words: Vec<&str> = line.split(" \u{b7} ").collect();
        for (i, part) in words.iter().take(2).enumerate() {
            let said = elide_right(part, usize::from(area.width));
            text(buf, area.x, y + 1 + i as u16, &said, theme::dim().bg(bg));
        }
    }
}

/// What Enter will do, said in full for the sentence row.
fn enter_sentence(nav: &NavState) -> (&'static str, String) {
    let modal = &nav.instrument_modal;
    let plugins = nav.add_plugins();
    match modal.selected_item(plugins) {
        Some(Item::Rescan | Item::Skipped(_)) => return ("enter", "scans the plugin folders again".to_string()),
        None => return ("esc", "closes \u{b7} nothing here".to_string()),
        Some(Item::UserKit(index)) => {
            let name = nav.kit_library.get(index).map_or("", |k| k.name.as_str());
            return ("enter", format!("adds a Drum Rack playing your kit {name}, landing {} \u{b7} one u undoes it", lands(nav, false)));
        }
        Some(Item::Favourite(at)) => {
            return match modal.favourite_row(at) {
                Some((name, Some(instrument), Some(_))) => (
                    "enter",
                    format!("adds {} playing your preset {name}, landing {} \u{b7} one u undoes it", instrument.label(), lands(nav, false)),
                ),
                _ => ("*", "takes the star off \u{b7} this sound is no longer there".to_string()),
            };
        }
        Some(Item::Pick(_)) => {}
    }
    let Some(pick) = modal.chosen(plugins) else { return ("esc", "closes".to_string()) };
    if !pick.is_available() {
        return ("", format!("{} isn't installed \u{b7} rescan from Plugins", pick.label()));
    }
    if let InstrumentPick::DreamLayer { slot, .. } = modal.target {
        let sound = sound_words(pick);
        let what = slot.map_or_else(|| "a new layer".to_string(), |s| format!("layer {}", s + 1));
        return ("enter", format!("{sound} becomes {what} \u{b7} esc keeps the patch as it is"));
    }
    if let InstrumentPick::PadSource { .. } = modal.target {
        let sound = sound_words(pick);
        return ("enter", format!("plays {sound} through this pad's track \u{b7} r records it onto the pad \u{b7} esc keeps the pad as it is"));
    }
    let after = lands(nav, false);
    let words = match pick {
        Pick::Group => "groups the selected tracks \u{2014} or the one under the cursor \u{b7} one u takes it away".to_string(),
        Pick::Return => "adds a return under the others, its effect menu open \u{b7} one u undoes it".to_string(),
        Pick::AudioTrack => format!("adds an audio track, landing {after}, armed to record \u{b7} one u undoes it"),
        Pick::Sound { instrument: InstrumentType::Plugin(_), .. } => {
            format!("loads {} on a new track, landing {after} \u{b7} one u undoes it", pick.label())
        }
        _ => {
            let more = if modal.column == Column::List && modal.has_patches(plugins) {
                " \u{b7} l picks another patch first"
            } else {
                ""
            };
            format!("adds {}, landing {after}, armed so you can play it{more} \u{b7} one u undoes it", sound_words(pick))
        }
    };
    ("enter", words)
}

/// A sound as a sentence names it: `a Juno-60 on Strings 1`, `the 808 kit`.
fn sound_words(pick: Pick) -> String {
    match pick {
        Pick::Sound { instrument: InstrumentType::DrumRack, patch: Some(_) } => format!("the {} kit", pick.label()),
        Pick::Sound { instrument, patch } => {
            match patch.or_else(|| catalog::first_patch(instrument)).and_then(|p| catalog::patch_name(instrument, p)) {
                Some(name) => format!("{} on {}", instrument.label(), catalog::tidy(name)),
                None => instrument.label().into_owned(),
            }
        }
        other => other.label(),
    }
}

/// The colour a family is marked in: a track colour, so every theme has one.
fn family_colour(family: Family) -> Color {
    theme::track_color(match family {
        Family::Recent => 7,
        Family::Favourites => 6,
        Family::Synths => 3,
        Family::Drums => 0,
        Family::Samplers => 2,
        Family::Plugins => 4,
        Family::Tracks => 5,
    })
}

// ── Drawing helpers ──

/// Text at `(x, y)`, clipped to the buffer; answers the column after it.
fn text(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) -> u16 {
    put_str(buf, x, y, s, style);
    x.saturating_add(s.chars().count() as u16)
}

fn fill(buf: &mut Buffer, area: Rect, bg: Color) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_char(' ').set_style(Style::default().bg(bg));
        }
    }
}

/// A rule across, in the sheet's quiet line colour.
fn rule(buf: &mut Buffer, x: u16, y: u16, w: u16) {
    let style = Style::default().fg(lighten(theme::overlay_bg(), 10)).bg(theme::overlay_bg());
    for i in 0..w {
        put_str(buf, x + i, y, "\u{2500}", style);
    }
}

/// A rule down.
fn rule_down(buf: &mut Buffer, x: u16, y: u16, h: u16) {
    let style = Style::default().fg(lighten(theme::overlay_bg(), 10)).bg(theme::overlay_bg());
    for i in 0..h {
        put_str(buf, x, y + i, "\u{2502}", style);
    }
}

/// A box with rounded corners.
fn frame_box(buf: &mut Buffer, r: Rect, style: Style) {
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
