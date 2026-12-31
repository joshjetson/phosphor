//! The browser's middle column: the open family's rows — grouped by sound
//! on the synths, a matching patch under its instrument while searching —
//! and the recent strip at its foot. On a small terminal with the patch
//! column open, the patches take this column's place.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::plugins;
use phosphor_app::state::add_browser::cards::card_for;
use phosphor_app::state::add_browser::catalog::{self, synth_group, Family};
use phosphor_app::state::add_browser::{filter, Column, InstrumentPick, Item, Pick};
use phosphor_app::state::{elide_right, InstrumentType, NavState};

use super::{family_colour, fill, text};
use crate::ui::hit::{HitMap, List, Target};
use crate::theme::{self, blend, lighten};

/// One line of the column.
enum Shown {
    /// A group's name over its synths: `ANALOG POLY`.
    Heading(&'static str),
    /// The space between groups.
    Gap,
    /// The instrument a search's patches belong to, over them.
    Owner(InstrumentType),
    /// A row, by its place in the list.
    Row(usize),
}

/// Draw the column into `area`. `wide`: the three-column sheet, with room
/// for headings and the recent strip.
pub(super) fn render(buf: &mut Buffer, nav: &NavState, area: Rect, wide: bool, hits: &mut HitMap) {
    let modal = &nav.instrument_modal;
    if area.width < 8 || area.height == 0 {
        return;
    }
    if !wide && modal.column == Column::Patches {
        return patches(buf, nav, area, hits);
    }
    let bg = theme::overlay_bg();
    let fc = family_colour(modal.family);
    let mut body = area;
    if wide {
        text(buf, area.x, area.y, &modal.family.label().to_uppercase(), Style::default().fg(fc).bg(bg).add_modifier(Modifier::BOLD));
        body = Rect { y: area.y + 2, height: area.height.saturating_sub(2), ..area };
        let strip = modal.target == InstrumentPick::NewTrack && modal.filter.is_none() && body.height >= 10;
        if strip {
            recent_strip(buf, nav, Rect { y: body.bottom() - 3, height: 3, ..body });
            body.height -= 4;
        }
    }
    let items = modal.items(nav.add_plugins());
    if items.is_empty() {
        let said = match (modal.filter.is_some(), modal.family) {
            (true, _) => "nothing here matches \u{b7} esc clears",
            (false, Family::Recent) => "nothing added yet \u{b7} what you add lands here",
            (false, Family::Favourites) => "no favourites yet \u{b7} * stars a row",
            _ => "nothing here",
        };
        text(buf, body.x + 2, body.y, &elide_right(said, usize::from(body.width.saturating_sub(2))), theme::dim().bg(bg));
        return;
    }
    let cursor = modal.cursor.min(items.len() - 1);
    let lines = layout(modal.family, &items, wide && modal.filter.is_none());
    let at = lines.iter().position(|l| matches!(l, Shown::Row(i) if *i == cursor)).unwrap_or(0);
    let height = usize::from(body.height);
    let first = (at + 1).saturating_sub(height);
    let wanted = modal.filter.as_deref().unwrap_or_default().to_lowercase();
    let focused = modal.column == Column::List;
    for (row, line) in lines.iter().skip(first).take(height).enumerate() {
        let y = body.y + row as u16;
        match *line {
            Shown::Heading(name) => {
                text(buf, body.x + 2, y, &name.to_uppercase(), theme::muted().bg(bg));
            }
            Shown::Gap => {}
            Shown::Owner(instrument) => {
                text(buf, body.x + 2, y, &instrument.label(), Style::default().fg(blend(bg, fc, 90)).bg(bg));
            }
            Shown::Row(i) => {
                let r = Rect::new(body.x, y, body.width, 1);
                item_row(buf, nav, r, items[i], i == cursor, focused, &wanted);
                hits.add(r, Target::Row(List::Items, i));
                // The star's cell stars the row, as `f` does.
                if items[i].pick().is_some() {
                    hits.add(Rect::new(r.x + 1, y, 1, 1).intersection(r), Target::RowKey(List::Items, i, '*'));
                }
            }
        }
    }
    // More below the window, said with how many.
    let below = lines.len().saturating_sub(first + height);
    if below > 0 {
        let more = format!("\u{25BE}{below}");
        text(buf, body.right().saturating_sub(more.chars().count() as u16), body.bottom() - 1, &more, theme::amber_bright().bg(bg));
    }
}

/// The column's lines: synths under their group headings while browsing,
/// a search's patches under their instrument, everything else a row each.
fn layout(family: Family, items: &[Item], headings: bool) -> Vec<Shown> {
    let mut lines = Vec::with_capacity(items.len() + 8);
    let mut group = None;
    let mut owner = None;
    for (i, item) in items.iter().enumerate() {
        let pick = item.pick();
        if headings && family == Family::Synths {
            let g = pick.and_then(Pick::instrument_type).and_then(synth_group);
            if g != group {
                if group.is_some() {
                    lines.push(Shown::Gap);
                }
                if let Some(name) = g {
                    lines.push(Shown::Heading(name));
                }
                group = g;
            }
        }
        // A patch whose instrument's own row is not just above it is
        // headed by the instrument's name.
        if let Some(Pick::Sound { instrument, patch: Some(_) }) = pick {
            if instrument != InstrumentType::DrumRack && owner != Some(instrument) {
                lines.push(Shown::Owner(instrument));
            }
            owner = Some(instrument);
        } else {
            owner = pick.and_then(Pick::instrument_type);
        }
        lines.push(Shown::Row(i));
    }
    lines
}

/// One row: the cursor's bar, a star, the name (its matched letters lit),
/// the patch count, and a few words of character.
fn item_row(buf: &mut Buffer, nav: &NavState, r: Rect, item: Item, here: bool, focused: bool, wanted: &str) {
    let bg = theme::overlay_bg();
    let row_bg = if here && focused { lighten(theme::bg_val(), 16) } else if here { lighten(theme::bg_val(), 9) } else { bg };
    fill(buf, r, row_bg);
    let accent = theme::glow().accent;
    if here {
        text(buf, r.x, r.y, "\u{258C}", Style::default().fg(accent).bg(row_bg));
    }
    let w = usize::from(r.width);
    let (name, count, words, alive) = match item {
        Item::Rescan => {
            let words = match &nav.plugin_scan.running {
                Some(line) => line.clone(),
                None => phosphor_app::state::PluginBrowser::new(true).rescan_summary(&nav.plugin_scan.report),
            };
            ("rescan".to_string(), String::new(), words, true)
        }
        Item::Skipped(index) => {
            let Some((path, reason)) = nav.plugin_scan.report.skipped.get(index) else { return };
            let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            (file, String::new(), reason.clone(), false)
        }
        Item::UserKit(index) => {
            let Some(kit) = nav.kit_library.get(index) else { return };
            (kit.name.clone(), String::new(), "your own kit".to_string(), true)
        }
        Item::Favourite(at) => match nav.instrument_modal.favourite_row(at) {
            Some((name, Some(instrument), Some(_))) => {
                (name, String::new(), format!("your preset \u{b7} {}", instrument.label()), true)
            }
            Some((name, ..)) => (name, String::new(), "gone \u{b7} * unstars it".to_string(), false),
            None => return,
        },
        Item::Pick(pick) => {
            let (name, count, words, alive) = pick_words(pick);
            // The instrument the pad already records from, said on its row:
            // the picker opens on it, and picking it again is one Enter.
            // The count gives way to it; the card still says it.
            let remembered = matches!(pick, Pick::Sound { instrument, patch: None } if nav.instrument_modal.is_remembered(instrument));
            if remembered {
                (name, String::new(), "this pad's source".to_string(), alive)
            } else {
                (name, count, words, alive)
            }
        }
    };
    let fav = match item {
        Item::Favourite(_) => true,
        Item::UserKit(index) => nav.kit_library.get(index).is_some_and(|k| {
            nav.favourites().contains(&phosphor_app::sound_ref::SoundRef::Kit { name: k.name.clone() })
        }),
        _ => item.pick().is_some_and(|p| nav.instrument_modal.prefs.is_favourite(p)),
    };
    if fav {
        text(buf, r.x + 1, r.y, "\u{2605}", Style::default().fg(blend(bg, accent, 80)).bg(row_bg));
    }
    let indent = u16::from(item.pick().is_some_and(|p| p.is_patch() && p.instrument_type() != Some(InstrumentType::DrumRack)));
    let fc = family_colour(nav.instrument_modal.family);
    let name_fg = if !alive {
        theme::rec_active_val()
    } else if here {
        theme::highlight_val()
    } else {
        blend(bg, fc, 90)
    };
    let name_w = (w.saturating_sub(4) / 2).clamp(6, 22) - usize::from(indent) * 2;
    let name_x = r.x + 3 + indent * 2;
    if indent > 0 {
        text(buf, name_x - 2, r.y, "\u{203A}", theme::dim().bg(row_bg));
    }
    let shown = elide_right(&name, name_w);
    let style = Style::default().fg(name_fg).bg(row_bg);
    text(buf, name_x, r.y, &shown, if here { style.add_modifier(Modifier::BOLD) } else { style });
    // The letters the search matched, lit, so the eye sees why it is here.
    if let Some((at, len)) = filter::find(&shown, wanted) {
        let lit: String = shown.chars().skip(at).take(len).collect();
        text(buf, name_x + at as u16, r.y, &lit, Style::default().fg(accent).bg(row_bg).add_modifier(Modifier::BOLD));
    }
    let count_end = r.x + 3 + 2 + name_w as u16 + 4;
    if !count.is_empty() && count_end <= r.right() {
        text(buf, count_end - count.len() as u16, r.y, &count, Style::default().fg(theme::normal_val()).bg(row_bg));
    }
    // Without a count, the words take its column too.
    let words_x = if count.is_empty() { r.x + 3 + name_w as u16 + 2 } else { count_end + 2 };
    if words_x + 4 < r.right() {
        let room = usize::from(r.right() - words_x);
        let fg = if !alive { theme::rec_active_val() } else if here { theme::normal_val() } else { theme::quiet_val() };
        text(buf, words_x, r.y, &elide_right(&words, room), Style::default().fg(fg).bg(row_bg));
    }
}

/// A pick's name, patch count, few words, and whether it can be added.
fn pick_words(pick: Pick) -> (String, String, String, bool) {
    let alive = pick.is_available();
    match pick {
        Pick::Sound { instrument: InstrumentType::Plugin(id), .. } => {
            let plugin = plugins::plugin_ref(id);
            let about = match plugin {
                Some(p) if alive => format!("{} \u{b7} {}", p.vendor, p.format.label()),
                _ => "not installed \u{b7} rescan".to_string(),
            };
            (plugins::name(id), String::new(), about, alive)
        }
        Pick::Sound { instrument, patch: Some(p) } if instrument != InstrumentType::DrumRack => {
            (catalog::tidy(catalog::patch_name(instrument, p).unwrap_or("?")), String::new(), String::new(), true)
        }
        Pick::Sound { instrument, patch: None } => {
            let n = catalog::patch_count(instrument);
            (pick.label(), if n > 0 { n.to_string() } else { String::new() }, card_for(pick).line.to_string(), true)
        }
        _ => (pick.label(), String::new(), card_for(pick).line.to_string(), true),
    }
}

/// The patches of the instrument under the cursor, in the list's place on a
/// small terminal.
fn patches(buf: &mut Buffer, nav: &NavState, area: Rect, hits: &mut HitMap) {
    let modal = &nav.instrument_modal;
    let Some(instrument) = modal.selected_item(nav.add_plugins()).and_then(Item::pick).and_then(Pick::instrument_type) else {
        return;
    };
    let list = modal.patch_list(nav.add_plugins());
    if list.is_empty() {
        return;
    }
    let cursor = modal.patch_cursor.min(list.len() - 1);
    let height = usize::from(area.height);
    let first = (cursor + 1).saturating_sub(height);
    for p in list.skip(first).take(height) {
        let pick = Pick::Sound { instrument, patch: Some(p) };
        let y = area.y + (p - first) as u16;
        item_row(buf, nav, Rect::new(area.x, y, area.width, 1), Item::Pick(pick), p == cursor, true, "");
        hits.add(Rect::new(area.x, y, area.width, 1), Target::Row(List::Patches, p));
    }
}

/// The last four adds, one key each, at the foot of the column.
fn recent_strip(buf: &mut Buffer, nav: &NavState, r: Rect) {
    let bg = theme::overlay_bg();
    let line = Style::default().fg(lighten(bg, 10)).bg(bg);
    for x in r.left()..r.right() {
        buf[(x, r.y)].set_char('\u{2508}').set_style(line);
    }
    text(buf, r.x, r.y + 1, "\u{25F7} RECENT", theme::muted().bg(bg).add_modifier(Modifier::BOLD));
    let recent = &nav.instrument_modal.prefs.recent;
    if recent.is_empty() {
        text(buf, r.x + 10, r.y + 1, "nothing yet", theme::dim().bg(bg));
        return;
    }
    let hint = "1\u{2013}4 adds one";
    text(buf, r.right().saturating_sub(hint.chars().count() as u16), r.y + 1, hint, theme::dim().bg(bg));
    let mut x = r.x;
    for (i, &pick) in recent.iter().enumerate() {
        let label = elide_right(&pick.label(), 16);
        let need = label.chars().count() as u16 + 5;
        if x + need > r.right() {
            break;
        }
        x = text(buf, x, r.y + 2, &(i + 1).to_string(), Style::default().fg(theme::glow().accent).bg(bg).add_modifier(Modifier::BOLD)) + 1;
        let fc = family_colour(pick.family());
        let chip = if pick.is_available() { Style::default().fg(lighten(fc, 40)).bg(blend(bg, fc, 30)) } else { Style::default().fg(theme::rec_active_val()).bg(bg) };
        x = text(buf, x, r.y + 2, &format!(" {label} "), chip) + 2;
    }
}
