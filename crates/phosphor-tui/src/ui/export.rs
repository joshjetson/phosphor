//! The export panel (Space+B): its rows, the render's progress, and what
//! the render made. The state and every word on it are
//! [`phosphor_app::state::export_panel`]'s; this only lays them out.

use super::*;

use phosphor_app::export::stems;
use phosphor_app::state::export_panel::{self, ExportView, Phase, Row};
use phosphor_app::state::{elide_left, elide_right};

/// The panel's width: wide enough for a path, never wider than the screen.
const WIDTH: u16 = 64;

pub(super) fn render_export(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    let width = WIDTH.min(area.width.saturating_sub(4)).max(20);
    let text_width = usize::from(width.saturating_sub(4));
    let footer = |text: &str| Line::from(Span::styled(text.to_string(), theme::dim()));
    // The rows' lines, for the clicks laid on them once the panel is placed.
    let mut rows: Vec<Line<'static>> = Vec::new();
    let lines = match &nav.export.phase {
        Phase::Settings => {
            let mut lines = settings_lines(nav, text_width);
            rows = lines.iter().take(nav.export.rows().len()).cloned().collect();
            lines.push(Line::from(""));
            lines.push(footer(&format!(
                "j/k row \u{00b7} h/l change \u{00b7} enter {} \u{00b7} esc close",
                nav.export.enter_word()
            )));
            lines
        }
        Phase::Running(running) => {
            let what = match nav.export.stem_count {
                Some(count) => format!("stems \u{00b7} {} files", count + 1),
                None => nav.export.target().file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            };
            let filled = (running.fraction() * text_width as f64).round() as usize;
            vec![
                Line::from(Span::styled(format!("exporting {what}"), theme::normal())),
                Line::from(vec![
                    Span::styled("\u{2588}".repeat(filled), theme::amber_bright()),
                    Span::styled("\u{2591}".repeat(text_width.saturating_sub(filled)), theme::dim()),
                ]),
                Line::from(Span::styled(running.line(), theme::amber_bright())),
                Line::from(""),
                footer("esc cancels \u{00b7} nothing is written until it is done"),
            ]
        }
        Phase::Done(report) => {
            let mut lines = vec![Line::from(Span::styled(
                "exported",
                theme::amber_bright().add_modifier(Modifier::BOLD),
            ))];
            // The paths keep their ends — the file's name — and the rest of
            // the lines their beginnings, where what matters is said first.
            let paths = report.paths.len();
            lines.extend(report.lines().into_iter().enumerate().map(|(i, line)| {
                let shown = if i < paths { elide_left(&line, text_width) } else { elide_right(&line, text_width) };
                Line::from(Span::styled(shown, theme::normal()))
            }));
            lines.push(Line::from(""));
            lines.push(footer("enter back \u{00b7} esc close"));
            lines
        }
    };

    let height = (lines.len() as u16 + 2).min(area.height.saturating_sub(2)).max(3);
    let x = (area.width.saturating_sub(width)) / 2;
    let y = (area.height.saturating_sub(height)) / 2;
    let rect = Rect::new(x, y, width, height);
    clear(frame, rect);
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(" export ", theme::amber_bright().add_modifier(Modifier::BOLD))),
        rect,
    );
    let inner = Rect::new(x + 2, y + 1, width.saturating_sub(4), height.saturating_sub(2));
    frame.render_widget(Paragraph::new(lines), inner);
    super::hit::stepped_rows(hits, inner, &rows, List::Export);
}

/// The rows, the cursor's marked, and the mute/solo warning under them.
fn settings_lines(nav: &NavState, width: usize) -> Vec<Line<'static>> {
    let panel = &nav.export;
    let brace = (nav.loop_editor.end > nav.loop_editor.start).then(|| nav.loop_editor.display(&nav.tempo));
    let cursor = panel.row();
    // A walk of the rows a frame, only while stems are chosen: the count
    // follows a mute or a solo a controller flips under the open panel, as
    // the warning below does.
    let stems = if panel.settings.stems() { stems::plan(nav).len() } else { 0 };
    let mut lines: Vec<Line<'static>> = panel
        .lines(&ExportView { brace, stems })
        .into_iter()
        .map(|(row, label, value)| {
            let here = row == cursor;
            let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
            let marker = if here { "\u{25b6} " } else { "  " };
            match row {
                Row::Export => Line::from(vec![Span::styled(marker, style), Span::styled(value, style)]),
                // Not a setting to step but a place to go: it says so
                // with a `›` while the cursor is on it.
                Row::To => {
                    let more = if here { " \u{203a}" } else { "" };
                    Line::from(vec![
                        Span::styled(marker, style),
                        Span::styled(format!("{label:<8}"), theme::dim()),
                        Span::styled(elide_left(&value, width.saturating_sub(12)), style),
                        Span::styled(more, style),
                    ])
                }
                _ => Line::from(vec![
                    Span::styled(marker, style),
                    Span::styled(format!("{label:<8}"), theme::dim()),
                    Span::styled(format!("\u{25c0} {value} \u{25b6}"), style),
                ]),
            }
        })
        .collect();
    // Warnings wrap rather than lose their end — "the file sounds as you
    // hear it now" is the half that says what to expect — and where one
    // has to break, it breaks between its sentences first.
    let wrapped = |text: &str| -> Vec<Line<'static>> {
        let parts: Vec<String> = if text.chars().count() <= width {
            vec![text.to_string()]
        } else {
            let mut parts: Vec<String> = text.split(" \u{b7} ").map(|p| format!("{p} \u{b7}")).collect();
            if let Some(last) = parts.last_mut() {
                last.truncate(last.len() - " \u{b7}".len());
            }
            parts
        };
        parts
            .iter()
            .flat_map(|part| phosphor_app::state::wrap(part, width))
            .map(|l| Line::from(Span::styled(l, theme::amber())))
            .collect()
    };
    if let Some(warning) = export_panel::mix_warning(&nav.tracks) {
        lines.push(Line::from(""));
        lines.extend(wrapped(&warning));
    }
    // What stems are and are not, said before they are made.
    if panel.settings.stems() {
        if let Some(solo) = stems::solo_note(&nav.tracks) {
            lines.extend(wrapped(&solo));
        }
        lines.push(Line::from(Span::styled(elide_right(stems::SKIPS_MASTER, width), theme::dim())));
    }
    // The mono check is the speakers', not the file's: said, so a player
    // listening in mono does not expect a mono file.
    if nav.master.mono {
        lines.push(Line::from(Span::styled(elide_right("mono is on: a listening check \u{00b7} the export is stereo", width), theme::dim())));
    }
    lines
}

