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
/// what is wrong, and what to do about it. Whether it plays is the slot's
/// own answer; why not is the registry's record of the last failed build.
pub(crate) fn missing_reason(id: PluginId, live: Option<u64>) -> Option<String> {
    if live.is_some() {
        return None;
    }
    let why = plugins::why_missing(id).unwrap_or_else(|| "would not load".into());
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

thread_local! {
    /// What each live plugin last called each control's value, by its key
    /// and the control, with the value it was asked about. The panel is drawn
    /// every frame and a plugin is only asked again when a value moves: one
    /// lookup a row, rather than a call into the plugin's code a row a frame.
    static TEXTS: std::cell::RefCell<std::collections::HashMap<(u64, usize), (u64, String)>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The most texts kept before the cache starts again: far more than any
/// screen shows, so a long session's plugins cannot grow it without end.
const TEXTS_KEPT: usize = 4096;

/// What control `control` of the live plugin behind `key` reads as at
/// `plain`, in the plugin's own words where it has them — `-6.0 dB`, `Saw`
/// — and Phosphor's ([`Param::text`]) where it has none, or is not loaded.
/// Asked of the plugin here, on the screen's thread, which is its home.
pub(crate) fn plugin_value_text(key: Option<u64>, control: usize, param: &plugins::Param, plain: f64) -> String {
    let Some(key) = key else { return param.text(plain) };
    TEXTS.with(|texts| {
        let mut texts = texts.borrow_mut();
        if let Some((bits, text)) = texts.get(&(key, control)) {
            if *bits == plain.to_bits() {
                return text.clone();
            }
        }
        let text = plugins::host::live::value_text(key, control, plain)
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| param.text(plain));
        if texts.len() >= TEXTS_KEPT {
            texts.clear();
        }
        texts.insert((key, control), (plain.to_bits(), text.clone()));
        text
    })
}

/// The bottom bar's word on opening an effect slot that holds a plugin.
pub(crate) fn plugin_fx_hint(id: PluginId, live: Option<u64>) -> String {
    missing_reason(id, live).unwrap_or_else(|| "j/k pick \u{b7} h/l turn \u{b7} H/L stride \u{b7} / find \u{b7} esc back".to_string())
}

/// An insert slot holding a plugin: its controls, one a row — name, travel
/// and value — scrolled to keep the cursor in view.
pub(super) fn render_fx(frame: &mut Frame, area: Rect, nav: &NavState, (slot, at): (&FxInstance, usize), id: PluginId, hits: &mut super::HitMap) {
    let width = area.width as usize;
    let key = slot.plugin.as_ref().and_then(|p| p.live);
    if let Some(reason) = missing_reason(id, key) {
        frame.render_widget(Paragraph::new(missing_lines(&reason, width)), area);
        return;
    }
    let late = plugins::latency::words(plugins::latency::of_slot(slot.plugin.as_ref()), nav.sample_rate);
    let mut lines = vec![Line::from(vec![
        Span::styled(format!(" {}", plugins::name(id)), theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(if slot.bypass { "  bypassed" } else { "" }, theme::dim()),
        Span::styled(late.map(|l| format!("  \u{b7} {l}")).unwrap_or_default(), theme::dim()),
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
        let mark = nav.current_track().map_or_else(Default::default, |track| {
            super::lfo::Mark::of(nav, track, phosphor_app::lfo::Target::Effect { slot: at, param: index })
        });
        hits.line(area, lines.len(), super::Target::Control(super::Control::Fx(index)));
        lines.push(Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(mark.name(&elide_right(&param.name, name_w), name_w), style),
            Span::styled(format!(" {} ", super::params::bar(param.normalise(plain), bar_w, mark.swing)), theme::muted()),
            Span::styled(super::params::fit_reading(&plugin_value_text(key, index, param, plain), 14), style),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), area);
    super::kit::slider_px::sliders(frame.buffer_mut(), area);
}
