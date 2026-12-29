//! The `[inst]` tab of an external-synth track: where its notes go — port,
//! channel, bank, program, latency — and, while it is open, the port list.

use super::*;

use phosphor_app::midi_out::{External, Field};
use phosphor_app::state::elide_right;

/// The panel for `ext`, the track's settings.
pub(in crate::ui) fn render(frame: &mut Frame, area: Rect, nav: &NavState, ext: &External) {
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
        port_list(&mut lines, nav, ext, cursor, (w, h.saturating_sub(5).max(1)));
    } else {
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
    let first = cursor.saturating_sub(room - 1);
    for (i, choice) in choices.iter().enumerate().skip(first).take(room) {
        let here = i == cursor;
        let current = choice.name == ext.port;
        let mut text = if choice.name.is_empty() { "(none)".to_string() } else { choice.name.clone() };
        if choice.deck {
            text.push_str(" (deck)");
        }
        if !choice.present {
            text.push_str(" \u{b7} not plugged in");
        }
        let style = if here {
            Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val())
        } else if !choice.present {
            Style::default().fg(theme::rec_active_val())
        } else if choice.deck {
            theme::dim()
        } else {
            theme::normal()
        };
        let mark = if current { "\u{2022} " } else { "  " };
        lines.push(Line::from(vec![
            Span::styled(if here { "\u{25B8}" } else { " " }, theme::amber_bright()),
            Span::styled(mark, theme::amber_bright()),
            Span::styled(elide_right(&text, w.saturating_sub(4)), style),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(elide_right("  j/k move \u{b7} enter pick \u{b7} esc back", w), theme::dim())));
}
