//! UI rendering: the `-- LFO --` panel, and an LFO's row in `[trk fx]`.
//!
//! The panel is a small box over the screen rather than a page of its own:
//! the player wants to see the control it moves while shaping it. It sits
//! at the top when the control is in the lower half (a panel, the chain)
//! and at the bottom when it is on the tracks, so the knob stays in view.

use phosphor_app::lfo::panel::{self as lfo_panel, Open, Row};
use phosphor_app::lfo::{self, Lfo};

use super::*;

/// The panel's width, at most; a narrow terminal gets what it has.
const PANEL_WIDTH: u16 = 40;

pub(super) fn render_lfo_panel(frame: &mut Frame, nav: &NavState, open: Open) {
    let Some(track) = nav.tracks.get(open.track) else { return };
    let Some(lfo) = track.lfos.get(open.slot) else { return };
    let area = frame.area();
    let rows = Row::ALL.len() as u16;
    // Header, the rows, a blank, two lines of keys, and the border.
    let mh = (rows + 6).min(area.height.saturating_sub(2));
    let mw = PANEL_WIDTH.min(area.width.saturating_sub(4));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = if nav.focused_pane == Pane::Tracks {
        area.height.saturating_sub(mh + 1)
    } else {
        1
    };
    let box_area = Rect::new(mx, my, mw, mh);
    frame.render_widget(Clear, box_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" lfo ", theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, box_area);

    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    let width = inner.width as usize;
    let live = lfo::is_live(track, lfo);
    let name = lfo::name(track, lfo.target);
    let header_style = if live { theme::amber_bright().add_modifier(Modifier::BOLD) } else { missing_style() };
    let state = if !live {
        " \u{00b7} not playing"
    } else if lfo.muted {
        " \u{00b7} muted"
    } else {
        ""
    };
    let mut lines = vec![Line::from(vec![
        Span::styled(phosphor_app::state::elide_right(&format!("\u{223F} {name}"), width.saturating_sub(state.chars().count())), header_style),
        Span::styled(state, theme::dim()),
    ])];
    for row in Row::ALL {
        let here = open.row == row;
        let value_style = if here && open.held {
            Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD)
        } else if here {
            theme::amber_bright()
        } else {
            theme::normal()
        };
        lines.push(Line::from(vec![
            Span::styled(if here { "\u{25B8} " } else { "  " }, theme::amber_bright()),
            Span::styled(format!("{:<6}", row.label()), if here { theme::amber_bright() } else { theme::muted() }),
            Span::styled(lfo_panel::reading(lfo, row), value_style),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        if open.held { "held \u{00b7} h/l turns \u{00b7} esc lets go" } else { "j/k pick \u{00b7} h/l turn \u{00b7} enter hold" },
        theme::dim(),
    )));
    lines.push(Line::from(Span::styled("m mute \u{00b7} d remove \u{00b7} y/p \u{00b7} esc", theme::dim())));
    lines.truncate(inner.height as usize);
    frame.render_widget(Paragraph::new(lines), inner);
}

/// An LFO's row under the effects in `[trk fx]`: `∿ cutoff 1/1 ±25%`, red
/// when it is not playing, dim when muted.
pub(super) fn lfo_row(track: &TrackState, lfo: &Lfo, here: bool, width: usize) -> Line<'static> {
    let style = if !lfo::is_live(track, lfo) {
        let red = missing_style();
        if here { red.add_modifier(Modifier::BOLD) } else { red }
    } else if here {
        theme::amber_bright().add_modifier(Modifier::BOLD)
    } else if lfo.muted {
        theme::dim()
    } else {
        theme::normal()
    };
    let text = format!(
        "\u{223F} {} {} {}",
        lfo::name(track, lfo.target),
        lfo_panel::rate(lfo),
        if lfo.muted { "off".to_string() } else { lfo_panel::depth(lfo) }
    );
    Line::from(vec![
        Span::styled(if here { " \u{25B6} " } else { "   " }, style),
        Span::styled(phosphor_app::state::elide_right(&text, width.saturating_sub(3)), style),
    ])
}
