//! The wavetable synth's modulation on the screen: the chip strip over its
//! panel, a modulated knob's reach and live value, the source list `a`
//! opens and the routings list `A` opens.
//!
//! What is routed where, and every word, is `phosphor_app::wavetable`'s
//! (`routing`, `gesture`, `routings_list`); the live values come from the
//! tap the engine publishes into. This only draws them.

use phosphor_app::wavetable::gesture::Mode;
use phosphor_app::wavetable::routing::{self, Onto, Source};
use phosphor_app::wavetable::routings_list::{field_text, Field, Filter};
use ratatui::buffer::Buffer;

use super::*;
use crate::ui::kit::knob::Swing;
use crate::ui::kit::put_str;

/// A source's colour, which its reach is drawn in: the envelopes one, the
/// LFOs another, the macros a third, the player's hands a fourth.
pub(crate) fn source_colour(source: Source) -> Color {
    let family = match source {
        Source::Env1 | Source::Env2 | Source::Env3 => 2,
        Source::Lfo1 | Source::Lfo2 | Source::Lfo3 | Source::Lfo4 => 4,
        Source::Macro1 | Source::Macro2 | Source::Macro3 | Source::Macro4 => 6,
        _ => 1,
    };
    theme::lighten(theme::track_color(family), 30)
}

/// What the matrix routes onto each control of the wavetable panel the
/// screen shows — empty on any other — gathered once a frame, so each knob
/// drawn is a lookup rather than a pass over the slots.
pub(crate) fn onto_each(nav: &NavState) -> Vec<Onto> {
    nav.wavetable_panel().map_or_else(Vec::new, routing::onto_each)
}

/// A knob at `value` with `onto` routed onto it, as modulation moves it:
/// its reach in the colour of the first source that moves it, and where
/// the newest note has it now. `None` where nothing live routes onto it.
pub(crate) fn swing(nav: &NavState, onto: Option<&Onto>, index: usize, value: f32) -> Option<Swing> {
    let onto = onto?;
    let (low, high) = onto.range(value)?;
    let tap = nav.current_track().and_then(|t| t.mixer_id).and_then(|id| nav.wavetable_engines.tap(id));
    let live = tap.and_then(|tap| tap.push(index)).map(|push| (value + push).clamp(0.0, 1.0));
    Some(Swing { low, high, live, colour: source_colour(onto.source?) })
}

/// `name` in `width` cells, its routings' mark (`◆`, `◆2`, `◇`) at its
/// end where it has any — after the LFO's `∿`, which `lfo` puts on.
pub(crate) fn marked_name(onto: Option<&Onto>, lfo: crate::ui::lfo::Mark, name: &str, width: usize) -> String {
    let mark = onto.map_or_else(String::new, Onto::mark);
    let room = width.saturating_sub(mark.chars().count());
    // Cut to the room the mark leaves: the padding only ever pads.
    let kept: String = lfo.name(name, room).trim_end().chars().take(room).collect();
    format!("{:<width$}", format!("{kept}{mark}"))
}

/// The status words for the knob under the cursor: its routings.
pub(crate) fn summary(nav: &NavState) -> Option<String> {
    let params = nav.wavetable_panel()?;
    let words = routing::summary(params, nav.clip_view.synth_param_cursor);
    (!words.is_empty()).then_some(words)
}

/// The chip strip: ` sources  E2 E3 L1 L2 L3 L4 M1 M2 M3 M4 `, the chip
/// the cursor is on lit, the one carried in its colour.
pub(crate) fn chip_strip(buf: &mut Buffer, area: Rect, nav: &NavState, focused: bool, hits: &mut HitMap) {
    if area.width < 12 || area.height == 0 {
        return;
    }
    let carried = match nav.wavetable_mod.mode {
        Mode::Carrying(source) => Some(source),
        _ => None,
    };
    // Every chip first: the label only where there is room for both.
    const LABEL: &str = "sources ";
    let chips = 3 * routing::CHIPS.len() as u16;
    let mut x = area.x + 1;
    if area.width > 1 + LABEL.len() as u16 + chips {
        x = put_str(buf, x, area.y, LABEL, theme::dim());
    }
    for (i, &source) in routing::CHIPS.iter().enumerate() {
        if x + 3 > area.right() {
            break;
        }
        let here = focused && nav.wavetable_mod.chip == Some(i);
        let style = if here {
            Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD)
        } else if carried == Some(source) {
            Style::default().fg(theme::bg_val()).bg(source_colour(source)).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(source_colour(source))
        };
        let label = routing::chip_label(source);
        hits.add(Rect::new(x, area.y, 2, 1), Target::Control(Control::Chip(i)));
        put_str(buf, x, area.y, &label, style);
        x += 3;
    }
}

/// The source list over the panel, while `a` has it open: every source,
/// those already on the knob marked with their depth, unison dim where it
/// cannot go.
pub(crate) fn render_sources(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let (Mode::Choosing { dest, cursor }, Some(params)) = (&nav.wavetable_mod.mode, nav.wavetable_panel()) else { return };
    let sources = routing::sources();
    let title = format!(" mod \u{00b7} {} ", phosphor_dsp::wavetable::PARAM_NAMES[*dest]);
    let Some(inner) = overlay(frame, &title, 30, sources.len() as u16 + 2, hits) else { return };
    let shown = crate::ui::kit::choices::shown(sources.len(), *cursor, usize::from(inner.height.saturating_sub(1)));
    crate::ui::hit::rows(hits, inner, 0, shown.clone(), List::ModSources);
    let mut lines: Vec<Line> = Vec::new();
    for (i, &source) in sources.iter().enumerate().skip(shown.start).take(shown.len()) {
        let here = i == *cursor;
        let routed = routing::existing(params, source, *dest).map(|p| format!("\u{25c6} {}", routing::percent(p.routing.amount)));
        let style = if here {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if routing::refusal(source, *dest).is_some() {
            theme::dim()
        } else {
            Style::default().fg(source_colour(source))
        };
        lines.push(Line::from(vec![
            Span::styled(if here { "\u{25B8} " } else { "  " }, theme::amber_bright()),
            Span::styled(format!("{:<13}", routing::source_name(source)), style),
            Span::styled(routed.unwrap_or_default(), theme::muted()),
        ]));
    }
    lines.push(Line::from(Span::styled("j/k \u{00b7} enter picks \u{00b7} esc", theme::dim())));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// The routings list over the panel, while `A` has it open.
pub(crate) fn render_routings(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let Some(list) = nav.routings_list() else { return };
    let rows = nav.routing_rows();
    let title = match list.filter {
        Filter::All => " routings ".to_string(),
        Filter::Knob(dest) => format!(" routings \u{00b7} {} ", phosphor_dsp::wavetable::PARAM_NAMES[dest]),
        Filter::Source(source) => format!(" routings \u{00b7} {} ", routing::source_name(source)),
    };
    let Some(inner) = overlay(frame, &title, 56, rows.len().max(1) as u16 + 4, hits) else { return };
    let width = usize::from(inner.width);
    let shown = crate::ui::kit::choices::shown(rows.len(), list.row, usize::from(inner.height.saturating_sub(3)));
    // Rows a click walks to while none is held; a held row's keys are its
    // fields', which a click on another row must not walk through.
    if list.field.is_none() {
        crate::ui::hit::rows(hits, inner, 0, shown.clone(), List::Routings);
    }
    let mut lines: Vec<Line> = Vec::new();
    if rows.is_empty() {
        lines.push(Line::from(Span::styled("nothing routed \u{00b7} a on a knob routes a source onto it", theme::dim())));
    }
    for (i, placed) in rows.iter().enumerate().skip(shown.start).take(shown.len()) {
        let r = &placed.routing;
        let here = i == list.row;
        let style = match (here, r.on) {
            (true, _) => theme::amber_bright().add_modifier(Modifier::BOLD),
            (false, false) => theme::dim(),
            (false, true) => Style::default().fg(source_colour(r.source)),
        };
        let text = format!("{}{}", routing::row_text(r), if r.on { "" } else { " \u{00b7} muted" });
        lines.push(Line::from(vec![
            Span::styled(if here { "\u{25B8} " } else { "  " }, theme::amber_bright()),
            Span::styled(phosphor_app::state::elide_right(&text, width.saturating_sub(2)), style),
        ]));
    }
    // The held row's fields, the one j/k is on lit.
    let held = list.field.zip(nav.routing_here());
    let mut fields: Vec<Span> = Vec::new();
    if let Some((on, placed)) = held {
        for field in Field::ALL {
            let style = if field == on {
                Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD)
            } else {
                theme::muted()
            };
            fields.push(Span::styled(format!("{} {}", field.label(), field_text(&placed.routing, field)), style));
            fields.push(Span::raw("  "));
        }
    }
    lines.push(Line::from(fields));
    lines.push(Line::from(Span::styled(
        if held.is_some() {
            "held \u{00b7} j/k field \u{00b7} h/l turn, H/L \u{00d7}10 \u{00b7} esc lets go"
        } else {
            "j/k \u{00b7} enter holds \u{00b7} m mute \u{00b7} d remove \u{00b7} y/p \u{00b7} esc"
        },
        theme::dim(),
    )));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// A box over the middle of the screen, `width` by `rows` inside its
/// border (as much as there is room for), titled; its inside. A click off
/// it puts it away, as Esc does, and none reaches the panel under it.
fn overlay(frame: &mut Frame, title: &str, width: u16, rows: u16, hits: &mut HitMap) -> Option<Rect> {
    let area = frame.area();
    let w = (width + 4).min(area.width.saturating_sub(2));
    let h = (rows + 2).min(area.height.saturating_sub(2));
    if w < 12 || h < 4 {
        return None;
    }
    hits.cover(area, Target::Dismiss);
    let at = Rect::new(area.x + (area.width - w) / 2, area.y + 1, w, h);
    clear(frame, at);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(title.to_string(), theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, at);
    Some(Rect::new(at.x + 2, at.y + 1, w.saturating_sub(4), h.saturating_sub(2)))
}
