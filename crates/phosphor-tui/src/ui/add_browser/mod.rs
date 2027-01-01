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
use ratatui::style::{Color, Modifier};
use ratatui::Frame;

use phosphor_app::state::add_browser::{catalog, Column, Family, InstrumentPick, Item, Pick};
use phosphor_app::state::{elide_right, InstrumentType, NavState};

use super::hit::{HitMap, List, Target};
use super::kit::browser::{self, section_row, text, SectionRow};
use super::kit::sheet::sentence;
use crate::theme;

/// Draw the browser over whatever is on the screen.
pub(super) fn render(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    let Some(sheet) = browser::sheet(buf, area) else { return };
    header(buf, nav, sheet.header, sheet.wide);
    if sheet.wide {
        wide_body(buf, nav, sheet.body, hits);
        let (key, words) = enter_sentence(nav);
        sentence(buf, sheet.foot, key, &words);
    } else {
        small_body(buf, nav, sheet.body, hits);
        card::folded(buf, nav, sheet.foot);
    }
}

/// Three columns: families, the list, the card.
fn wide_body(buf: &mut Buffer, nav: &NavState, body: Rect, hits: &mut HitMap) {
    if body.height < 4 {
        return;
    }
    let (left, list_area, card_area) = browser::wide_columns(buf, body);
    families(buf, nav, left, hits);
    list::render(buf, nav, list_area, true, hits);
    card::render(buf, nav, card_area, hits);
}

/// Two columns: families with short names, and the list — or the patches,
/// with the patch column open.
fn small_body(buf: &mut Buffer, nav: &NavState, body: Rect, hits: &mut HitMap) {
    if body.height < 2 {
        return;
    }
    let (left, list_area) = browser::small_columns(buf, body);
    families(buf, nav, left, hits);
    list::render(buf, nav, list_area, false, hits);
}

/// The top row: the tag, the search, and where the track will land.
fn header(buf: &mut Buffer, nav: &NavState, row: Rect, wide: bool) {
    let modal = &nav.instrument_modal;
    let tag = match modal.target {
        InstrumentPick::NewTrack => " ADD ",
        InstrumentPick::PadSource { .. } => " PAD ",
        InstrumentPick::DreamLayer { .. } => " LAYER ",
    };
    let hint = if wide { "filter: instruments, kits, patch names" } else { "filter" };
    let x = browser::tag_and_search(buf, row, tag, modal.filter.as_deref(), hint);
    let right = match modal.target {
        InstrumentPick::NewTrack => lands(nav, wide),
        InstrumentPick::PadSource { .. } | InstrumentPick::DreamLayer { .. } => modal.title(),
    };
    browser::header_right(buf, row, x, &right);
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
        let r = Rect::new(area.x, y, area.width, 1);
        hits.add(r, Target::Row(List::Families, i));
        let mark = match family {
            Family::Recent => '\u{25F7}',
            Family::Favourites => '\u{2605}',
            _ => '\u{258C}',
        };
        let row = SectionRow {
            mark,
            colour: family_colour(family),
            name: if short && family == Family::Favourites { "Faves" } else { family.label() },
            count: (!short).then_some(count),
            open,
            focus: open && modal.column == Column::Families,
            empty: count == 0 && modal.filter.is_some(),
        };
        section_row(buf, r, &row);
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
                Some((name, Some(InstrumentType::Dream), None)) => (
                    "enter",
                    format!("adds a Dream Synth playing your patch {name}, landing {} \u{b7} one u undoes it", lands(nav, false)),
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
