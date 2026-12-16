//! What a plugin's slot shows: its panel, or — when it cannot be played —
//! one red line saying why and what to do about it.

use ratatui::layout::Rect;
use ratatui::style::Style;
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

/// The sentence for a plugin slot that is silent, or `None` when it plays.
pub(crate) fn missing_reason(id: PluginId) -> Option<String> {
    if !plugins::is_missing(id) {
        return None;
    }
    let name = plugins::name(id);
    Some(match plugins::origin(id) {
        Some(Origin::Unknown(_)) => format!("{name} needs a newer Phosphor \u{00b7} update it, or d removes it"),
        _ => format!("{name} is missing \u{00b7} install it, or d removes it"),
    })
}

/// [`missing_reason`] as red lines no wider than `width`, broken between
/// words: the narrow strip beside the clip view is two dozen columns, and a
/// reason cut off mid-sentence does not say what to do.
pub(crate) fn missing_lines(reason: &str, width: usize) -> Vec<Line<'static>> {
    let room = width.saturating_sub(2).max(8);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in reason.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > room {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push(line);
    lines.into_iter().map(|l| Line::from(Span::styled(format!("  {l}"), missing_style()))).collect()
}

/// The bottom bar's word on opening an effect slot that holds a plugin.
pub(crate) fn plugin_fx_hint(id: PluginId) -> String {
    missing_reason(id).unwrap_or_else(|| "j/k picks a control, h/l adjusts, esc goes back".to_string())
}

/// An insert slot holding a plugin.
pub(super) fn render_fx(frame: &mut Frame, area: Rect, _nav: &NavState, _slot: &FxInstance, id: PluginId) {
    let lines = match missing_reason(id) {
        Some(reason) => missing_lines(&reason, area.width as usize),
        None => vec![Line::from(Span::styled(format!("  {}", plugins::name(id)), theme::normal()))],
    };
    frame.render_widget(Paragraph::new(lines), area);
}
