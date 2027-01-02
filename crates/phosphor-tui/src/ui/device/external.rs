//! The `[inst]` tab of an external-synth track: where its notes go — port,
//! channel, bank, program, latency — and, while it is open, the port list.

use super::*;

use phosphor_app::midi_out::{External, Field};
use phosphor_app::state::elide_right;

/// The panel for `ext`, the track's settings.
pub(in crate::ui) fn render(frame: &mut Frame, area: Rect, nav: &NavState, ext: &External, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let focused = nav.focused_pane == Pane::ClipView
        && nav.clip_view.focus == ClipViewFocus::PianoRoll
        && nav.clip_view.clip_tab == ClipTab::InstConfig;
    let panel = &nav.midi_out;
    let missing = !ext.port.is_empty() && !panel.is_open(&ext.port);
    let red = Style::default().fg(theme::rec_active_val());
    let mut lines = Vec::new();
    let title = format!("  EXTERNAL \u{b7} {}", ext.port_label());
    lines.push(Line::from(Span::styled(
        elide_right(&title, w),
        if missing {
            red.add_modifier(Modifier::BOLD)
        } else if focused {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else {
            theme::dim()
        },
    )));
    lines.push(Line::from(""));
    if let Some(cursor) = panel.chooser {
        // Rows for the list: the pane less the title, the gaps and the hint.
        let room = h.saturating_sub(5).max(1);
        // A note first when there are no ports at all.
        let first = lines.len() + usize::from(nav.midi_out.ports.is_empty());
        let shown = crate::ui::kit::choices::shown(nav.midi_out.choices(&ext.port).len(), cursor, room);
        crate::ui::hit::rows(hits, area, first, shown, crate::ui::hit::List::Ports);
        port_list(&mut lines, nav, ext, cursor, (w, room));
    } else {
        // Each row picks as j/k walk, turns as h/l under a drag, and its
        // double click is Enter: the port list on the port's row.
        for i in 0..Field::ALL.len() {
            hits.line(area, lines.len() + i, Target::Control(Control::Ext(i)));
        }
        for (i, field) in Field::ALL.iter().enumerate() {
            let here = focused && i == panel.row;
            let label = if here { theme::amber_bright() } else { theme::normal() };
            let value = if here {
                Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val())
            } else if *field == Field::Port && missing {
                red
            } else {
                theme::muted()
            };
            let mut text = field.value(ext);
            if *field == Field::Port && missing {
                text.push_str(" \u{b7} not plugged in");
            }
            lines.push(Line::from(vec![
                Span::styled(if here { "\u{25B8} " } else { "  " }, label),
                Span::styled(format!("{:<9}", field.label()), label),
                Span::styled(format!(" {}", elide_right(&text, w.saturating_sub(12))), value),
            ]));
        }
        lines.push(Line::from(""));
        let hint = if ext.port.is_empty() {
            "enter on port: pick the synth's MIDI port"
        } else {
            "hear it: an audio track on input 1/2"
        };
        lines.push(Line::from(Span::styled(elide_right(&format!("  {hint}"), w), theme::dim())));
    }
    lines.truncate(h);
    frame.render_widget(Paragraph::new(lines), area);
}

/// The port list in place of the rows: no port, every port there is, and
/// the track's own if it is not plugged in — red — so it is not lost. As
/// many as `room` rows hold, scrolled to keep the cursor in view.
fn port_list(lines: &mut Vec<Line<'static>>, nav: &NavState, ext: &External, cursor: usize, (w, room): (usize, usize)) {
    let choices = nav.midi_out.choices(&ext.port);
    if nav.midi_out.ports.is_empty() {
        lines.push(Line::from(Span::styled(elide_right("  no MIDI outputs found \u{b7} plug a synth in", w), theme::dim())));
    }
    let rows: Vec<crate::ui::kit::choices::Choice> = choices
        .iter()
        .map(|choice| {
            let mut text = if choice.name.is_empty() { "(none)".to_string() } else { choice.name.clone() };
            if choice.deck {
                text.push_str(" (deck)");
            }
            if !choice.present {
                text.push_str(" \u{b7} not plugged in");
            }
            crate::ui::kit::choices::Choice { text, current: choice.name == ext.port, present: choice.present, dim: choice.deck }
        })
        .collect();
    lines.extend(crate::ui::kit::choices::lines(&rows, cursor, (w, room)));
}
