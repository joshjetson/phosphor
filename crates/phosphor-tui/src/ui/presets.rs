//! The preset window — Space W, or `w` on an instrument's panel or an
//! effect's: the save row, then the player's presets A to Z, a star on each
//! favourite, and on a sampler the drum kits after them, on an effect its
//! factory sounds. `/` narrows the list as it is typed, and a line over the
//! list says what has been typed.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::clear;
use ratatui::Frame;

use phosphor_app::sound_ref::SoundRef;

use super::hit::{HitMap, List, Target};
use super::overlays::keys_line;
use crate::state::*;
use crate::theme;

/// The window's keys while it lists, said once for its footer and the
/// bottom bar — the way out early, so a narrow bar keeps it.
const LIST_KEYS: &[(&str, &str)] = &[
    ("j/k", " nav  "),
    ("enter", " save/load  "),
    ("esc", " close  "),
    ("/", " find  "),
    ("*", " star  "),
    ("n", " rename  "),
    ("d", " delete"),
];

/// Its keys while `/` narrows the list: every letter types.
const FIND_KEYS: &[(&str, &str)] = &[("type", " to find  "), ("enter", " load  "), ("esc", " all again")];

/// The keys the window answers now.
pub(super) fn keys(nav: &NavState) -> &'static [(&'static str, &'static str)] {
    if nav.preset_modal.filter.is_some() { FIND_KEYS } else { LIST_KEYS }
}

pub(super) fn render(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let pm = &nav.preset_modal;
    let area = frame.area();
    let mw = 46u16.min(area.width.saturating_sub(4));

    // The save row plus one line per preset, then the hint line if there is
    // one, a blank, and the footer. Capped to the terminal, so a full bank
    // scrolls inside the modal rather than drawing off the bottom.
    // On a sampler, one more footer line says what the kit rows do — they
    // are the one place in this list where Enter does not load a preset. An
    // empty bank is said beside its own save row there instead of under the
    // list, where it would read as being about the kits.
    let kit_footer = pm.kits.is_some();
    // With rows below the player's — kits, or an effect's factory sounds —
    // an empty bank is said beside the save row, not under the list.
    let below = kit_footer || !pm.factory.is_empty();
    let finding = pm.filter.is_some();
    let hint = pm.error.is_some() || (pm.shown_count() == 0 && !below);
    let content = pm.item_count() + usize::from(hint) + 2 + usize::from(kit_footer) + usize::from(finding);
    // Never larger than the terminal: a modal taller than the buffer it is
    // drawn into is an index past the end of the buffer.
    let mh = (content.min(u16::MAX as usize) as u16 + 2).min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    clear(frame, menu_area);
    let title = match (pm.effect, pm.instrument) {
        (Some((fx, _)), _) => format!(" presets \u{2014} {} ", fx.label()),
        (None, Some(inst)) => format!(" presets \u{2014} {} ", inst.label()),
        (None, None) => " presets ".to_string(),
    };
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    // Reserve the blank line, the footer, the find line and the hint line
    // when they are showing.
    let reserved = 2 + u16::from(hint) + u16::from(kit_footer) + u16::from(finding);
    let list_rows = inner.height.saturating_sub(reserved).max(1) as usize;

    let mut lines: Vec<Line> = Vec::new();
    if let Some(typed) = &pm.filter {
        lines.push(Line::from(vec![
            Span::styled("  find: ", theme::muted()),
            Span::styled(format!("{typed}\u{2588}"), theme::amber_bright()),
            Span::styled(format!("  {} found", pm.shown_count()), theme::dim()),
        ]));
    }
    let top = lines.len();

    // Scroll the list so the cursor stays on screen in a long bank.
    let first = pm.cursor.saturating_sub(list_rows.saturating_sub(1));

    let row_style = |selected: bool| -> (Style, &'static str) {
        if selected {
            (theme::amber_bright().add_modifier(Modifier::BOLD), "\u{25B6} ")
        } else {
            (theme::normal(), "  ")
        }
    };
    let starred = |sound: Option<SoundRef>| sound.is_some_and(|sound| nav.favourites().contains(&sound));
    let accent = theme::glow().accent;
    let star = |on: bool| {
        if on {
            Span::styled("\u{2605} ", Style::default().fg(accent))
        } else {
            Span::styled("\u{00b7} ", theme::dim())
        }
    };

    for row in first..pm.item_count() {
        if lines.len() - top >= list_rows { break; }
        hits.line(inner, lines.len(), Target::Row(List::Presets, row));
        let (style, indicator) = row_style(pm.cursor == row);
        let mut spans = vec![Span::styled(indicator, style)];
        match pm.row_at(row) {
            PresetRow::Save => {
                spans.push(Span::styled("[ save current panel ]", style));
                if below && pm.entries.is_empty() && pm.error.is_none() {
                    spans.push(Span::styled("  no presets yet", theme::dim()));
                }
            }
            PresetRow::Preset(i) => {
                let name = pm.entries[i].as_str();
                // The star is a button of its own: a click there stars the
                // row, as `*` on it does — not while finding, where `*`
                // is a character of the name.
                if !finding {
                    let star = Rect { x: inner.x + 2, y: inner.y + lines.len() as u16, width: 1, height: 1 };
                    hits.add(star, Target::RowKey(List::Presets, row, '*'));
                }
                spans.push(star(starred(pm.sound_of(name))));
                spans.push(Span::styled(name, style));
            }
            PresetRow::Factory(i) => {
                if !finding {
                    let at = Rect { x: inner.x + 2, y: inner.y + lines.len() as u16, width: 1, height: 1 };
                    hits.add(at, Target::RowKey(List::Presets, row, '*'));
                }
                let sound = pm.effect.and_then(|(fx, _)| SoundRef::effect_factory(fx, i));
                spans.push(star(starred(sound)));
                spans.push(Span::styled(pm.factory.get(i).map_or("", String::as_str), style));
                spans.push(Span::styled("  factory", theme::dim()));
            }
            PresetRow::SaveKit => {
                spans.push(Span::styled("[ save pads as a drum kit ]", style));
                if pm.kits.as_ref().is_some_and(Vec::is_empty) {
                    spans.push(Span::styled("  no kits yet", theme::dim()));
                }
            }
            PresetRow::Kit(i) => {
                let name = pm.kits.as_ref().and_then(|k| k.get(i)).map_or("", String::as_str);
                spans.push(Span::styled(name, style));
                spans.push(Span::styled("  drum kit", theme::dim()));
            }
        }
        lines.push(Line::from(spans));
    }

    if let Some(err) = &pm.error {
        lines.push(Line::from(Span::styled(
            err.as_str(),
            Style::default().fg(theme::rec_active_val()),
        )));
    } else if hint {
        let words = if finding { "  nothing by that name" } else { "  no saved presets yet" };
        lines.push(Line::from(Span::styled(words, theme::dim())));
    }

    lines.push(Line::from(""));
    lines.push(keys_line(hits, inner, lines.len(), keys(nav)));
    if kit_footer {
        lines.push(Line::from(vec![
            Span::styled("  drum kit: ", theme::muted()),
            Span::styled("enter", theme::dim()),
            Span::styled(" opens it on the pads", theme::muted()),
        ]));
    }

    frame.render_widget(Paragraph::new(lines), inner);
}
