//! What a plugin's slot shows: its panel, or — when it cannot be played —
//! red lines saying why and what to do about it.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use phosphor_app::plugins::{self, Origin, PluginId};

use crate::state::*;
use crate::theme;

/// The colour of a thing that cannot be played — the same red a missing
/// sample's pad is drawn in.
pub(crate) fn missing_style() -> Style {
    Style::default().fg(theme::rec_active_val())
}

/// The sentence for a plugin slot that is silent, or `None` when it plays:
/// what is wrong, and what to do about it.
pub(crate) fn missing_reason(id: PluginId) -> Option<String> {
    let why = plugins::why_missing(id)?;
    let name = plugins::name(id);
    Some(match plugins::origin(id) {
        Some(Origin::Unknown(_)) => format!("{name} needs a newer Phosphor \u{00b7} update it, or d removes it"),
        _ if !plugins::is_installed(id) => format!("{name} is missing \u{00b7} install it, or d removes it"),
        _ => format!("{name} {why} \u{00b7} d removes it"),
    })
}

/// [`missing_reason`] as red lines no wider than `width`, broken between
/// words: the narrow strip beside the clip view is two dozen columns, and a
/// reason cut off mid-sentence does not say what to do.
pub(crate) fn missing_lines(reason: &str, width: usize) -> Vec<Line<'static>> {
    phosphor_app::state::wrap(reason, width.saturating_sub(2).max(8))
        .into_iter()
        .map(|l| Line::from(Span::styled(format!("  {l}"), missing_style())))
        .collect()
}

/// The bottom bar's word on opening an effect slot that holds a plugin.
pub(crate) fn plugin_fx_hint(id: PluginId) -> String {
    missing_reason(id).unwrap_or_else(|| "j/k picks a control, h/l adjusts, H/L strides, esc goes back".to_string())
}

/// An insert slot holding a plugin: its controls, one a row — name, travel
/// and value — scrolled to keep the cursor in view.
pub(super) fn render_fx(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, id: PluginId) {
    let width = area.width as usize;
    if let Some(reason) = missing_reason(id) {
        frame.render_widget(Paragraph::new(missing_lines(&reason, width)), area);
        return;
    }
    let late = plugins::build::lateness(plugins::build::latency(slot.plugin.as_ref()), nav.sample_rate);
    let mut lines = vec![Line::from(vec![
        Span::styled(format!(" {}", plugins::name(id)), theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(if slot.bypass { "  bypassed" } else { "" }, theme::dim()),
        Span::styled(late.map(|l| format!("  \u{b7} track {l}")).unwrap_or_default(), theme::dim()),
    ])];
    let Some(layout) = plugins::layout(id) else {
        frame.render_widget(Paragraph::new(lines), area);
        return;
    };
    if layout.params.is_empty() {
        lines.push(Line::from(Span::styled("  no controls to turn", theme::dim())));
    }
    let cursor = nav.clip_view.fx.band.min(layout.params.len().saturating_sub(1));
    let rows = (area.height as usize).saturating_sub(1).max(1);
    let first = cursor.saturating_sub(rows - 1);
    let name_w = 16.min(width / 3);
    let bar_w = width.saturating_sub(name_w + 14).clamp(4, 24);
    for (index, param) in layout.params.iter().enumerate().skip(first).take(rows) {
        let here = index == cursor;
        let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
        let plain = slot.params.get(index).copied().map_or(param.default, f64::from);
        lines.push(Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("{:<name_w$}", elide_right(&param.name, name_w)), style),
            Span::styled(format!(" {} ", super::params::bar(param.normalise(plain), bar_w)), theme::muted()),
            Span::styled(param.text(plain), style),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), area);
}
