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
use phosphor_app::state::add_browser::{Column, InstrumentPick, Item, Pick};
use phosphor_app::state::{elide_right, InstrumentType, NavState};

use super::family_colour;
use crate::theme::{self, blend};
use crate::ui::hit::{HitMap, List, Target};
use crate::ui::kit::browser::{self, text, ItemRow, Tone};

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
            recent_strip(buf, nav, Rect { y: body.bottom() - 3, height: 3, ..body }, hits);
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
                // The star's cell stars the row, as `f` does — not while
                // finding, where the key it presses is a letter of the find.
                if items[i].pick().is_some() && modal.filter.is_none() {
                    hits.add(Rect::new(r.x + 1, y, 1, 1).intersection(r), Target::RowKey(List::Items, i, '*'));
                }
            }
        }
    }
    // More below the window, said with how many.
    browser::more_below(buf, body, lines.len().saturating_sub(first + height));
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
            Some((name, Some(InstrumentType::Dream), None)) => (name, String::new(), "your Dream patch".to_string(), true),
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
    let indent = u16::from(item.pick().is_some_and(|p| p.is_patch() && p.instrument_type() != Some(InstrumentType::DrumRack)));
    let row = ItemRow {
        name: &name,
        count: &count,
        words: &words,
        here,
        focused,
        star: fav,
        indent,
        colour: family_colour(nav.instrument_modal.family),
        tone: if alive { Tone::Live } else { Tone::Gone },
        wanted,
    };
    browser::item_row(buf, r, &row);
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
fn recent_strip(buf: &mut Buffer, nav: &NavState, r: Rect, hits: &mut HitMap) {
    let recent: Vec<(String, ratatui::style::Color, bool)> = nav
        .instrument_modal
        .prefs
        .recent
        .iter()
        .map(|&pick| (pick.label(), family_colour(pick.family()), pick.is_available()))
        .collect();
    browser::recent_strip(buf, r, &recent, hits);
}
