//! The effects browser's card for the entry under the cursor — its name and
//! section, a sentence of what it is, and where it would go — and the
//! sentence row that says in full what Enter does. On a small terminal the
//! card folds into two lines.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::sampler::chop::source;
use phosphor_app::state::fx_browser::catalog::section_of;
use phosphor_app::state::fx_browser::{Entry, Process};
use phosphor_app::state::{elide_right, NavState};

use super::section_colour;
use crate::theme::{self, blend, lighten};
use crate::ui::kit::browser::{fill, text, wrap_into};

/// Where `entry` would land, in words — or why it cannot.
fn landing(nav: &NavState, entry: Entry) -> String {
    if let Some(why) = nav.fx_entry_refusal(entry) {
        return why;
    }
    if let Some(circle) = nav.loop_fx() {
        return format!("on the circle {}, at its place in the chain", circle.name);
    }
    if let Some((_, layer)) = nav.layer_rack() {
        return format!("on layer {}, at its place in the chain", layer + 1);
    }
    let Some(track) = nav.current_track() else { return String::new() };
    match entry {
        Entry::Fx(fx) => {
            let slot = phosphor_app::fx::insert_position(&track.fx_chain, fx);
            let after = slot.checked_sub(1).and_then(|s| track.fx_chain.get(s)).map(|s| s.fx_type.label());
            match after {
                Some(after) => format!("slot {} on {}, after {after}", slot + 1, track.name),
                None => format!("slot 1 on {}, first in the chain", track.name),
            }
        }
        Entry::Midi(_) => format!("on {}'s notes, before its instrument plays them", track.name),
        Entry::Process(Process::AutoChop) => match source::source(nav) {
            Ok(found) => source::sentence(nav, found),
            Err(why) => why,
        },
        Entry::Plugins => "any effect plugin, on this strip".to_string(),
    }
}

/// What Enter will do, said in full for the sentence row.
pub(super) fn enter_sentence(nav: &NavState) -> (&'static str, String) {
    let menu = &nav.fx_menu;
    if menu.row().is_none() {
        return ("esc", "closes \u{b7} nothing here".to_string());
    }
    let entry = menu.entry();
    if let Some(why) = nav.fx_entry_refusal(entry) {
        return ("", why);
    }
    let words = match entry {
        Entry::Plugins => "opens the effect plugins \u{b7} letters search them".to_string(),
        Entry::Process(_) => format!("{} \u{b7} esc on it changes nothing", landing(nav, entry)),
        entry => {
            let with = menu.preset().map_or_else(String::new, |(name, _)| format!(" with {name}"));
            format!("adds {}{with} \u{b7} {} \u{b7} one u undoes it", entry.label(), landing(nav, entry))
        }
    };
    ("enter", words)
}

/// The card, in `area`.
pub(super) fn render(buf: &mut Buffer, nav: &NavState, area: Rect) {
    if area.width < 16 || area.height < 4 {
        return;
    }
    let menu = &nav.fx_menu;
    let bg = theme::overlay_bg();
    if menu.row().is_none() {
        return;
    }
    let entry = menu.entry();
    let colour = section_colour(section_of(entry));
    let mut y = area.y;
    let name = match entry {
        Entry::Plugins => "Effect plugins".to_string(),
        entry => entry.label(),
    };
    let x = text(buf, area.x, y, &elide_right(&name, usize::from(area.width / 2)), Style::default().fg(lighten(colour, 60)).bg(bg).add_modifier(Modifier::BOLD));
    let place = section_of(entry).label();
    text(buf, x + 2, y, &elide_right(place, usize::from(area.right().saturating_sub(x + 14))), theme::muted().bg(bg));
    if menu.prefs.is_favourite(entry) {
        let star = "\u{2605} favourite";
        text(buf, area.right().saturating_sub(11), y, star, Style::default().fg(blend(bg, theme::glow().accent, 80)).bg(bg));
    }
    y += 1;
    y = wrap_into(buf, area, y, entry.sentence(), Style::default().fg(theme::highlight_val()).bg(bg)) + 1;
    if y < area.bottom() {
        text(buf, area.x, y, &elide_right(entry.line(), usize::from(area.width)), theme::normal().bg(bg));
        y += 2;
    }
    if y + 1 < area.bottom() {
        text(buf, area.x, y, "WHERE IT GOES", theme::muted().bg(bg).add_modifier(Modifier::BOLD));
        let refused = nav.fx_entry_refusal(entry).is_some();
        let style = if refused { theme::dim().bg(bg) } else { theme::normal().bg(bg) };
        wrap_into(buf, area, y + 1, &landing(nav, entry), style);
    }
    let keys = "enter adds \u{b7} * stars \u{b7} / searches \u{b7} 1\u{2013}4 recent";
    if area.height > 8 {
        text(buf, area.x, area.bottom() - 1, &elide_right(keys, usize::from(area.width)), theme::dim().bg(bg));
    }
}

/// The card in two lines, on a small terminal: the name and what it does,
/// then what Enter does.
pub(super) fn folded(buf: &mut Buffer, nav: &NavState, r: Rect) {
    if r.height < 2 || r.width < 10 {
        return;
    }
    let band = lighten(theme::bg_val(), 8);
    fill(buf, r, band);
    let (key, words) = enter_sentence(nav);
    if nav.fx_menu.row().is_some() {
        let entry = nav.fx_menu.entry();
        let colour = section_colour(section_of(entry));
        let name = entry.label();
        let x = text(buf, r.x + 1, r.y, &elide_right(&name, 20), Style::default().fg(lighten(colour, 60)).bg(band).add_modifier(Modifier::BOLD)) + 1;
        let room = usize::from(r.right().saturating_sub(x + 1));
        text(buf, x, r.y, &elide_right(&format!("\u{b7} {}", entry.line()), room), theme::normal().bg(band));
    }
    let kx = text(buf, r.x + 1, r.y + 1, key, Style::default().fg(theme::glow().accent).bg(band).add_modifier(Modifier::BOLD));
    let room = usize::from(r.right().saturating_sub(kx + 2));
    text(buf, kx + 1, r.y + 1, &elide_right(&words, room), Style::default().fg(theme::highlight_val()).bg(band));
}
