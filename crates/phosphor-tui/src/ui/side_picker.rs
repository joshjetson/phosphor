//! UI rendering: the source picker — the compressor's sidechain key, the
//! vocoder's voice (or its carrier), or a wingman's track — a box in the
//! middle of the screen over the panel that opened it.
//!
//! One line a source: for the sidechain `off`, each track by name, and
//! under a drum kit or a sampler its pads, indented; for a wingman, the
//! tracks it can light. The key in force is marked; a frozen
//! track's pads are dim, with the reason on the bottom line when the
//! cursor is on one. Taller than the room, it scrolls with its cursor.
//! A click off it puts it away, as Esc does.

use super::*;
use phosphor_app::state::side_picker::SidePicker;

/// The rows the hint bar keeps: the picker never covers it.
const HINT_ROWS: u16 = 1;

/// The widest the box is drawn.
const MAX_W: u16 = 40;

pub(super) fn render(frame: &mut Frame, nav: &NavState, picker: &SidePicker, hits: &mut HitMap) {
    let area = frame.area();
    hits.cover(area, Target::Dismiss);
    let room = area.height.saturating_sub(HINT_ROWS);
    let lines = picker.choices.len();
    // The list, the frame and the line of keys under it.
    let h = (lines as u16 + 3).min(room).max(4.min(room));
    let w = MAX_W.min(area.width);
    let rect = Rect::new(area.x + (area.width - w) / 2, area.y + (room.saturating_sub(h)) / 2, w, h);
    hits.add(rect, Target::Cover);
    frame.render_widget(Clear, rect);
    // Named for what the key is to the slot that takes it.
    let at = picker.key_at();
    let vocoder = nav.tracks.get(at.track).and_then(|t| t.fx_chain.get(at.slot)).filter(|fx| fx.fx_type == crate::state::FxType::Vocoder);
    let title = match (picker.wingman, vocoder) {
        (Some(_), _) => " wingman source ",
        (None, Some(fx)) if phosphor_dsp::fx::vocoder::role_of(&fx.params) == phosphor_dsp::fx::vocoder::Role::Key => " voice ",
        (None, Some(_)) => " carrier ",
        (None, None) => " sidechain source ",
    };
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Line::from(Span::styled(title, theme::amber_bright())));
    frame.render_widget(block, rect);

    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width.saturating_sub(2), rect.height.saturating_sub(2));
    let shown = usize::from(inner.height.saturating_sub(1)).max(1);
    let first = picker.cursor.saturating_sub(shown - 1).min(lines.saturating_sub(shown));
    let width = usize::from(inner.width);
    // The source in force, in the choices' own form: a wingman's track, or
    // the slot's key and pad.
    let current = nav.tracks.get(picker.track).map(|t| match picker.wingman {
        Some(slot) => t.midi_fx.get(slot).and_then(|s| s.source.as_ref()).map(|s| (s.id, None)),
        None => phosphor_app::sidechain::slot_key(nav, picker.key_at()).and_then(|key| Some((key.source?, key.pad))),
    });
    let mut drawn: Vec<Line> = Vec::with_capacity(shown + 1);
    for (i, choice) in picker.choices.iter().enumerate().skip(first).take(shown) {
        hits.line(inner, drawn.len(), Target::SideRow(i));
        let here = i == picker.cursor;
        let chosen = current == Some(choice.source);
        let mark = if chosen { "\u{25cf}" } else { " " };
        let indent = if choice.pad { "   " } else { " " };
        let text = elide_right(&format!("{mark}{indent}{}", choice.label), width);
        let style = if choice.refused.is_some() {
            theme::dim()
        } else if here {
            theme::amber_bright().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else if choice.pad {
            theme::normal()
        } else {
            theme::bright()
        };
        let style = if here && choice.refused.is_some() { style.add_modifier(Modifier::REVERSED) } else { style };
        drawn.push(Line::from(Span::styled(format!("{text:<width$}"), style)));
    }
    // The keys, or why the line under the cursor cannot be chosen.
    let foot = match picker.current().and_then(|c| c.refused) {
        Some(why) => why.to_string(),
        None => "j/k move \u{b7} enter picks \u{b7} esc".to_string(),
    };
    drawn.push(Line::from(Span::styled(format!("{:<width$}", elide_right(&foot, width)), theme::dim())));
    frame.render_widget(Paragraph::new(drawn), inner);
}

/// `text` cut to `width` characters, an ellipsis where it was cut.
fn elide_right(text: &str, width: usize) -> String {
    phosphor_app::state::elide_right(text, width)
}
