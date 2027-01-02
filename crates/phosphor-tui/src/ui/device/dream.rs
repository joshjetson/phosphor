//! The `[inst]` tab of a Dream Synth track: the bank row, the patch row,
//! the layer table and the keyboard with every layer's zone drawn under
//! it.
//!
//! The header says honestly how the song's patch stands against the
//! library on this computer: in step, a newer version there (`U` takes
//! it), or not there at all (`W` puts it back). At 60×16 the same rows,
//! the columns in their short forms.

use super::*;

use phosphor_app::dream::column::Column;
use phosphor_app::dream::snapshot::{DreamTrack, Link};
use phosphor_app::dream::{Layer, Patch, MAX_LAYERS};
use phosphor_app::sound_ref::SoundRef;
use phosphor_app::state::dream_panel::Row;
use phosphor_app::state::elide_right;

/// Below this width the columns take their short forms.
const NARROW: usize = 64;

/// The panel for track `dream`.
pub(in crate::ui) fn render(frame: &mut Frame, area: Rect, nav: &NavState, dream: &DreamTrack, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w < 8 || h == 0 {
        return;
    }
    let focused = nav.focused_pane == Pane::ClipView
        && nav.clip_view.focus == ClipViewFocus::PianoRoll
        && nav.clip_view.clip_tab == ClipTab::InstConfig;
    let panel = &nav.dream;
    if panel.stage {
        return super::dream_stage::render(frame, area, nav, dream, hits);
    }
    // A walk of the library by patch id and one comparison of the patch,
    // a frame, while this tab is open: the library is the player's own
    // banks — tens of patches, not thousands — and keeping a cached answer
    // in step with another Phosphor's saves would cost more than this.
    let link = dream.link(&panel.library);
    let mut lines = vec![title(nav, link, w, focused)];
    lines.push(bank_row(nav, focused, w));
    lines.push(patch_row(nav, dream, focused, w));
    let patch = dream.patch.as_ref();
    // A hardware layer's settings, open in place of the table: the
    // external synth's own panel, the same rows and port list.
    let hardware = panel.hardware.and_then(|l| patch?.layers.get(l)).and_then(|l| match &l.source {
        phosphor_app::dream::Source::External(ext) => Some(ext),
        phosphor_app::dream::Source::Sound(_) => None,
    });
    if let Some(ext) = hardware {
        let top = (lines.len() as u16 + 1).min(area.height);
        frame.render_widget(Paragraph::new(lines), Rect { height: top, ..area });
        super::external::render(frame, Rect { y: area.y + top, height: area.height - top, ..area }, nav, ext, hits);
        return;
    }
    // The bank and patch rows: a drag steps them as h/l do, their ‹ › a
    // click a step; a double click is Enter.
    for (line, row) in [(1, Row::Bank), (2, Row::Patch)] {
        let control = Control::DreamRow(row);
        hits.line(area, line, Target::Control(control));
        let y = area.y + line as u16;
        if let Some(span) = lines[line].spans.get(2) {
            let x = area.x + 8;
            let w = span.width() as u16;
            hits.add(Rect::new(x, y, 1, 1).intersection(area), Target::Nudge(control, false));
            hits.add(Rect::new(x + w.saturating_sub(1), y, 1, 1).intersection(area), Target::Nudge(control, true));
        }
    }
    let layers = patch.map_or(0, |p| p.layers.len());
    // The keyboard takes a ruler and a row a layer, when there is room
    // for it beneath the table.
    let table_rows = 1 + layers + usize::from(layers < MAX_LAYERS && patch.is_some());
    let strip_rows = 1 + layers.max(1);
    let gap = usize::from(h >= lines.len() + table_rows + strip_rows + 2);
    if gap == 1 {
        lines.push(Line::from(""));
    }
    if let Some(patch) = patch {
        let head = lines.len();
        table(&mut lines, nav, patch, focused, w);
        table_hits(hits, area, head, nav, patch, w);
    }
    if h >= lines.len() + strip_rows + gap && layers > 0 {
        if gap == 1 {
            lines.push(Line::from(""));
        }
        super::dream_keyboard::lines(&mut lines, nav, patch.map_or(&[][..], |p| &p.layers), w, false);
    }
    lines.truncate(h);
    frame.render_widget(Paragraph::new(lines), area);
}

/// The top line: the instrument, and where the song's patch stands.
fn title(nav: &NavState, link: Link, w: usize, focused: bool) -> Line<'static> {
    let red = Style::default().fg(theme::rec_active_val());
    let (state, style) = match link {
        Link::Empty if nav.dream.library.is_empty() => ("no banks yet \u{b7} a on the bank row", theme::dim()),
        Link::Empty if nav.dream.bank().is_some_and(|b| !b.patches.is_empty()) => ("no patch \u{b7} h/l on the patch row", theme::dim()),
        Link::Empty => ("no patch \u{b7} a on the patch row makes one", theme::dim()),
        Link::InStep => ("in step with library", theme::dim()),
        Link::Newer => ("library has a newer version \u{b7} U takes it", theme::amber_bright()),
        Link::Gone if nav.dream.library.is_empty() => ("this song's patch only \u{b7} W saves it", red),
        Link::Gone => ("not in the library \u{b7} W puts it back", red),
    };
    let head = "  DREAM SYNTH";
    let room = w.saturating_sub(head.len() + 3);
    let state = elide_right(state, room);
    let pad = w.saturating_sub(head.len() + state.chars().count() + 1);
    let head_style = if focused { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::dim() };
    Line::from(vec![Span::styled(head, head_style), Span::raw(" ".repeat(pad.max(1))), Span::styled(state, style)])
}

/// A row's label and its value, the value lit while the cursor is on it.
fn chooser(label: &str, value: String, count: String, here: bool, w: usize) -> Line<'static> {
    let name = if here { theme::amber_bright() } else { theme::normal() };
    let lit = if here { Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val()) } else { theme::bright() };
    let value = elide_right(&value, w.saturating_sub(12 + count.chars().count()));
    Line::from(vec![
        Span::styled(if here { "\u{25B8} " } else { "  " }, name),
        Span::styled(format!("{label:<6}"), name),
        Span::styled(format!("\u{2039} {value} \u{203A}"), lit),
        Span::styled(format!(" {count}"), theme::dim()),
    ])
}

fn bank_row(nav: &NavState, focused: bool, w: usize) -> Line<'static> {
    let here = focused && nav.dream.row == Row::Bank;
    let banks = nav.dream.library.banks();
    match nav.dream.bank() {
        Some(bank) => chooser("bank", bank.name.clone(), format!("{} of {}", nav.dream.bank + 1, banks.len()), here, w),
        None => chooser("bank", "no banks yet".into(), "a makes one".into(), here, w),
    }
}

fn patch_row(nav: &NavState, dream: &DreamTrack, focused: bool, w: usize) -> Line<'static> {
    let here = focused && nav.dream.row == Row::Patch;
    let count = nav.dream.bank().map_or(0, |b| b.patches.len());
    let Some(patch) = dream.patch.as_ref() else {
        let words = if count == 0 { "a makes one" } else { "h/l chooses" };
        return chooser("patch", "none".into(), words.into(), here, w);
    };
    let place = nav.dream.library.find(&patch.id).filter(|p| p.bank == nav.dream.bank);
    let where_ = match place {
        Some(p) => format!("{} of {count}", p.patch + 1),
        None => "song's copy".to_string(),
    };
    // A favourite wears its star, as a patch control does: one look in a
    // set by the patch's id.
    let star = if nav.favourites().contains(&SoundRef::dream(patch)) { "\u{2605} " } else { "" };
    chooser("patch", patch.name.clone(), format!("{star}{where_}"), here, w)
}

/// The layer table: a heading, a row a layer, and "+ layer" while there is
/// room.
fn table(lines: &mut Vec<Line<'static>>, nav: &NavState, patch: &Patch, focused: bool, w: usize) {
    let narrow = w < NARROW;
    let shown = columns(nav.dream.column, w);
    let widths = widths(&shown, w, narrow);
    let mut head = vec![Span::styled("  # ", theme::dim())];
    for (column, &width) in shown.iter().zip(&widths) {
        head.push(Span::styled(format!("{:<width$} ", column.label()), theme::dim()));
    }
    lines.push(Line::from(head));
    for (i, layer) in patch.layers.iter().enumerate() {
        let on_row = focused && nav.dream.row == Row::Layer(i);
        let ink = Style::default().fg(layer_colour(i));
        let mut spans = vec![Span::styled(if on_row { "\u{25B8} " } else { "  " }, theme::amber_bright()), Span::styled(format!("{} ", i + 1), ink)];
        for (column, &width) in shown.iter().zip(&widths) {
            let text = cell(*column, layer, narrow);
            let here = on_row && nav.dream.column == *column;
            let style = if here && nav.dream.held {
                Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val())
            } else if here {
                theme::amber_bright().add_modifier(Modifier::REVERSED)
            } else if layer.mix.muted {
                theme::dim().add_modifier(Modifier::CROSSED_OUT)
            } else if *column == Column::Sound && layer.instrument().is_none() && !is_hardware(layer) {
                Style::default().fg(theme::rec_active_val())
            } else if is_hardware(layer) && matches!(column, Column::Vol | Column::Pan) {
                // A hardware layer's level and pan are its synth's own.
                theme::dim()
            } else {
                theme::normal()
            };
            spans.push(Span::styled(format!("{:<width$}", elide_right(&text, width)), style));
            spans.push(Span::raw(" "));
        }
        lines.push(Line::from(spans));
    }
    if patch.layers.len() < MAX_LAYERS {
        let here = focused && nav.dream.row == Row::Layer(patch.layers.len());
        let style = if here { theme::amber_bright() } else { theme::dim() };
        let words = if patch.layers.is_empty() { "+ layer (a) \u{b7} your favourites, any synth, MIDI out" } else { "+ layer (a)" };
        lines.push(Line::from(vec![Span::styled(if here { "\u{25B8} " } else { "  " }, style), Span::styled(elide_right(words, w.saturating_sub(2)), style)]));
    }
}

/// The table's clicks, its heading at line `head` of `area`: each layer's
/// cell picks as j/k and h/l walk to it, drags held as Enter holds it, and
/// its double click is Enter; the "+ layer" row adds one on a double click.
fn table_hits(hits: &mut HitMap, area: Rect, head: usize, nav: &NavState, patch: &Patch, w: usize) {
    let shown = columns(nav.dream.column, w);
    let widths = widths(&shown, w, w < NARROW);
    for i in 0..patch.layers.len() {
        let y = head + 1 + i;
        // The marker and the layer's number, then a cell and a gap each.
        let mut x = area.x + 4;
        for (column, &width) in shown.iter().zip(&widths) {
            if let Ok(line) = u16::try_from(y).map(|y| area.y + y) {
                let cell = Rect::new(x, line, width as u16, 1).intersection(area);
                if line < area.bottom() {
                    hits.add(cell, Target::Control(Control::DreamCell(i, *column)));
                }
            }
            x = x.saturating_add(width as u16 + 1);
        }
    }
    if patch.layers.len() < MAX_LAYERS {
        hits.line(area, head + 1 + patch.layers.len(), Target::Control(Control::DreamRow(Row::Layer(patch.layers.len()))));
    }
}

fn is_hardware(layer: &Layer) -> bool {
    matches!(layer.source, phosphor_app::dream::Source::External(_))
}

/// Below this width the table keeps the sound, its keys and where they
/// land, and whichever column the cursor is on: the status line says the
/// cell in full, so nothing h/l walks to is ever off the screen.
const CRAMPED: usize = 48;

/// The columns drawn at width `w`, the cursor's `column` always among them.
fn columns(column: Column, w: usize) -> Vec<Column> {
    if w >= CRAMPED {
        return Column::ALL.to_vec();
    }
    let mut shown = vec![Column::Sound, Column::Keys, Column::Plays];
    shown.push(if shown.contains(&column) { Column::Vol } else { column });
    shown
}

/// Each column's width: the sound takes what the others leave, to a
/// reading length.
fn widths(shown: &[Column], w: usize, narrow: bool) -> Vec<usize> {
    let width = |c: Column| match (c, narrow) {
        (Column::Sound, _) => 0,
        (Column::Keys, true) | (Column::Plays, true) | (Column::Vel, true) => 6,
        (Column::Keys, false) | (Column::Vel, false) => 7,
        (Column::Plays, false) => 11,
        (Column::Vol, _) => 5,
        (Column::Pan, _) => 4,
        (Column::Ped | Column::Hold, true) => 1,
        (Column::Ped | Column::Hold, false) => 3,
        // `2·AB`: how many effects, and the letters it sends to.
        (Column::Fx, _) => 4,
    };
    let used: usize = 4 + shown.iter().map(|&c| width(c) + 1).sum::<usize>() + 1;
    let sound = w.saturating_sub(used).clamp(4, 40);
    shown.iter().map(|&c| if c == Column::Sound { sound } else { width(c) }).collect()
}

/// A cell's text: the column's own, or its short form on a narrow screen.
fn cell(column: Column, layer: &Layer, narrow: bool) -> String {
    use phosphor_app::dream::snapshot::value;
    use phosphor_core::dream::Field;
    if !narrow {
        return column.text(layer);
    }
    let note = |n| phosphor_app::dream::note_name(n);
    match column {
        Column::Keys => format!("{}-{}", note(value(layer, Field::Low)), note(value(layer, Field::High))),
        Column::Plays => format!("{}{:+}", note((value(layer, Field::Low) + value(layer, Field::Shift)).clamp(0, 127)), value(layer, Field::Shift)),
        Column::Vel => format!("{}-{}", value(layer, Field::VelLow), value(layer, Field::VelHigh)),
        Column::Ped => if layer.mix.pedal { "\u{25CF}" } else { "\u{25CB}" }.to_string(),
        Column::Hold => if layer.mix.hold { "\u{25CF}" } else { "\u{25CB}" }.to_string(),
        other => other.text(layer),
    }
}

/// Layer `i`'s colour, the same in the table and on the keyboard.
pub(in crate::ui) fn layer_colour(i: usize) -> Color {
    theme::lighten(theme::track_color(i * 3 + 1), 30)
}
