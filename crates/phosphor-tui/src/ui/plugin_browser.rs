//! The installed plugins, drawn as a step down inside the add-instrument
//! menu or the insert menu: `add › plugins`.
//!
//! One line a plugin — name, vendor, format — with the recently used ones
//! on top under a thin rule, then the scan's own row and the skip list.
//! Scrolls to keep the cursor in view at any height down to the smallest
//! supported terminal.

use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;

use phosphor_app::plugins;
use phosphor_app::state::plugin_browser::Row;
use phosphor_app::state::PluginBrowser;

use super::hit::{HitMap, List, Target};
use crate::state::*;
use crate::theme;

/// Columns for the name and the vendor; the format tag takes the rest.
const NAME_W: usize = 28;
const VENDOR_W: usize = 16;

pub(super) fn render(frame: &mut Frame, nav: &NavState, browser: &PluginBrowser, hits: &mut HitMap) {
    let area = frame.area();
    let rows = browser.rows(&nav.plugin_scan, &nav.recent_plugins);
    let recent = browser.recent_count(&nav.recent_plugins);
    let mw = 60u16.min(area.width.saturating_sub(2));
    // The list, a line for the filter, a rule under the recent ones, and the
    // border — as much of it as the screen has room for.
    let wanted = rows.len() as u16 + 4 + u16::from(recent > 0);
    let mh = wanted.clamp(6, area.height.saturating_sub(2).max(6));
    let box_area = Rect::new(
        area.x + (area.width.saturating_sub(mw)) / 2,
        area.y + (area.height.saturating_sub(mh)) / 2,
        mw,
        mh.min(area.height),
    );
    frame.render_widget(Clear, box_area);
    let kind = if browser.instrument { "add instrument \u{203a} plugins" } else { "add fx \u{203a} plugins" };
    frame.render_widget(
        Block::default()
            .style(ratatui::style::Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(format!(" {kind} "), theme::amber_bright().add_modifier(Modifier::BOLD))),
        box_area,
    );
    let inner = Rect::new(box_area.x + 1, box_area.y + 1, box_area.width.saturating_sub(2), box_area.height.saturating_sub(2));
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let width = inner.width as usize;

    let mut lines = vec![filter_line(browser, rows.len())];
    let visible = (inner.height as usize).saturating_sub(1 + usize::from(recent > 0)).max(1);
    let first = browser.cursor.saturating_sub(visible - 1);
    for (index, row) in rows.iter().enumerate().skip(first).take(visible) {
        if recent > 0 && index == recent && index != first {
            lines.push(Line::from(Span::styled("\u{2500}".repeat(width), theme::dim())));
        }
        hits.line(inner, lines.len(), Target::Row(List::Plugins, index));
        lines.push(row_line(nav, browser, row, index == browser.cursor, width));
    }
    if rows.is_empty() {
        lines.push(Line::from(Span::styled("  nothing matches \u{00b7} esc clears", theme::dim())));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

/// What has been typed, or how to type.
fn filter_line(browser: &PluginBrowser, rows: usize) -> Line<'static> {
    if browser.filter.is_empty() {
        Line::from(Span::styled(" type to search \u{00b7} enter picks \u{00b7} esc back", theme::dim()))
    } else {
        Line::from(vec![
            Span::styled(format!(" {}", browser.filter), theme::amber_bright()),
            Span::styled(format!("  {rows} match \u{00b7} esc clears"), theme::dim()),
        ])
    }
}

fn row_line(nav: &NavState, browser: &PluginBrowser, row: &Row, here: bool, width: usize) -> Line<'static> {
    let mark = if here { "\u{25B6} " } else { "  " };
    let bold = |style: ratatui::style::Style| if here { style.add_modifier(Modifier::BOLD) } else { style };
    match row {
        Row::Plugin(id) => {
            let plugin = plugins::plugin_ref(*id);
            let name = plugins::name(*id);
            let vendor = plugin.as_ref().map(|p| p.vendor.clone()).unwrap_or_default();
            let format = plugin.map_or("", |p| p.format.label());
            let style = bold(if here { theme::amber_bright() } else { theme::normal() });
            Line::from(vec![
                Span::styled(mark, style),
                Span::styled(fit(&name, NAME_W.min(width.saturating_sub(8))), style),
                Span::styled(fit(&vendor, VENDOR_W.min(width.saturating_sub(NAME_W + 8))), theme::dim()),
                Span::styled(format!(" {format}"), theme::muted()),
            ])
        }
        Row::Rescan => {
            let text = match &nav.plugin_scan.running {
                Some(line) => line.clone(),
                None => format!("rescan \u{00b7} {}", browser.rescan_summary(&nav.plugin_scan.report)),
            };
            Line::from(vec![
                Span::styled(mark, bold(theme::amber())),
                Span::styled(text, bold(if here { theme::amber_bright() } else { theme::amber() })),
            ])
        }
        Row::Skipped(index) => {
            let Some((path, reason)) = nav.plugin_scan.report.skipped.get(*index) else { return Line::from("") };
            let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let style = bold(super::missing_style());
            Line::from(vec![Span::styled(mark, style), Span::styled(fit(&format!("{file} \u{00b7} {reason}"), width.saturating_sub(2)), style)])
        }
    }
}

/// `text` in exactly `width` columns: cut with an ellipsis, or padded.
fn fit(text: &str, width: usize) -> String {
    format!("{:<width$}", elide_right(text, width))
}
