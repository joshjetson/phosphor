//! The audio setup card (Space G): the devices and the lists they are
//! chosen from (`i`, `O`), the input and its meters,
//! how late recordings arrive and the player's correction, and a test
//! tone. Every fact on it is [`phosphor_app::audio_track::setup`]'s; this
//! only lays them out.

use super::*;

use super::kit::choices::Choice;
use phosphor_app::audio_track::devices::{DevicePicker, Side};
use phosphor_app::audio_track::setup::{AudioSetup, CardRow, INTERFACE};
use phosphor_app::state::elide_right;

/// The card's width: room for a device name, never wider than the screen.
const WIDTH: u16 = 60;

pub(super) fn render_audio_setup(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    let width = WIDTH.min(area.width.saturating_sub(2)).max(20);
    let text = usize::from(width.saturating_sub(4));
    let midi = nav.midi_out.setup_midi;
    let mut lines = vec![tab_row(midi)];
    // The MIDI tab's port rows: what the screen holds less the border, the
    // tabs, the sync line, the heading and the two lines under the list.
    let room = usize::from(area.height.saturating_sub(8)).max(1);
    // Which line each clickable row took, for the clicks laid over them.
    let (body, marks) = match nav.audio_setup.picker.as_ref() {
        _ if midi => {
            let shown = kit::choices::shown(nav.midi_out.setup_ports().len(), nav.midi_out.setup_row, room);
            let marks = shown.clone().enumerate().map(|(k, i)| (3 + k, Target::Row(List::SetupPorts, i))).collect();
            (midi_lines(nav, text, room), marks)
        }
        Some(picker) => {
            let shown = kit::choices::shown(picker.rows.len(), picker.cursor, room.saturating_sub(1));
            let marks = shown.clone().enumerate().map(|(k, i)| (2 + k, Target::Row(List::SetupDevices, i))).collect();
            (device_lines(picker, text, room), marks)
        }
        None => card_lines(nav, text),
    };
    lines.extend(body);
    let height = (lines.len() as u16 + 2).min(area.height);
    let x = area.width.saturating_sub(width) / 2;
    let y = area.height.saturating_sub(height) / 2;
    let card = Rect::new(x, y, width, height);
    clear(frame, card);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" audio & MIDI setup ", theme::amber_bright().add_modifier(Modifier::BOLD)));
    let inner = block.inner(card);
    frame.render_widget(block, card);
    frame.render_widget(Paragraph::new(lines), inner);
    // The two tabs, as Tab steps between them; then each row, a click the
    // cursor walking there, a double click Enter on it.
    hits.add(Rect::new(inner.x, inner.y, 7, 1).intersection(inner), Target::Row(List::SetupTabs, 0));
    hits.add(Rect::new(inner.x + 8, inner.y, 6, 1).intersection(inner), Target::Row(List::SetupTabs, 1));
    for (line, target) in marks {
        hits.line(inner, line, target);
    }
}

/// The two tabs along the top, the one showing lit: Tab moves between them.
fn tab_row(midi: bool) -> Line<'static> {
    let tab = |name: &'static str, on: bool| {
        if on {
            Span::styled(format!(" {name} "), Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val()))
        } else {
            Span::styled(format!(" {name} "), theme::dim())
        }
    };
    Line::from(vec![tab("AUDIO", !midi), Span::raw(" "), tab("MIDI", midi), Span::styled("  tab switches", theme::muted())])
}

/// The MIDI tab: which clock the song follows, every output port, and
/// where the clock goes. A port the clock is set for that is not plugged
/// in keeps its row, red; one the clock is held from while the song
/// follows it says so.
fn midi_lines(nav: &NavState, width: usize, room: usize) -> Vec<Line<'static>> {
    use phosphor_app::midi_out::clock::mode_label;
    use phosphor_app::midi_out::field::latency_words;
    let panel = &nav.midi_out;
    let sync = &nav.midi_sync;
    let rows = panel.setup_ports();
    let gone = sync.following() && !sync.present();
    let sync_style = if gone { Style::default().fg(theme::rec_active_val()) } else { theme::normal() };
    let mut lines = vec![
        Line::from(vec![
            Span::styled("sync    ", theme::dim()),
            Span::styled(elide_right(&sync.card_words(), width.saturating_sub(8)), sync_style),
        ]),
        Line::from(Span::styled(elide_right(&format!("{:<24} {:<14} offset", "output", "clock"), width), theme::dim())),
    ];
    if rows.is_empty() {
        lines.push(Line::from(Span::styled(elide_right("no MIDI outputs found \u{b7} plug a device in", width), theme::dim())));
    }
    let at = panel.setup_row.min(rows.len().saturating_sub(1));
    for (i, row) in rows.iter().enumerate().skip(at.saturating_sub(room - 1)).take(room) {
        let clock = panel.clock.of(&row.name);
        let on = clock.mode != phosphor_midi::out::schedule::ClockMode::Off;
        let offset = if on { latency_words((clock.offset_us / 100) as i16) } else { String::new() };
        let mut name = row.name.clone();
        if !row.present {
            name.push_str(" (gone)");
        }
        // Never sent back to the master the song follows.
        let mode = if on && sync.holds_clock_out(&row.name) { "held \u{b7} synced" } else { mode_label(clock.mode) };
        // Trimmed: padding past the last word would be drawn in the row's
        // own colour, a dark patch on the card where no offset is shown.
        let text = format!("{:<24} {:<14} {offset}", elide_right(&name, 24), mode).trim_end().to_string();
        let style = if i == at {
            Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val())
        } else if !row.present {
            Style::default().fg(theme::rec_active_val())
        } else if on {
            theme::normal()
        } else {
            theme::muted()
        };
        lines.push(Line::from(Span::styled(elide_right(&text, width), style)));
    }
    lines.push(Line::from(Span::styled(
        elide_right("external synths: Space+a \u{b7} Tracks \u{b7} External synth", width),
        theme::dim(),
    )));
    lines.push(Line::from(Span::styled(
        elide_right("f sync \u{b7} F internal \u{b7} [ ] delay \u{b7} j/k port \u{b7} enter clock \u{b7} h/l offset", width),
        theme::muted(),
    )));
    lines
}

/// The device list for the input or the output, in place of the card's
/// rows: the system default, every device that way, and a chosen one not
/// plugged in, red.
fn device_lines(picker: &DevicePicker, width: usize, room: usize) -> Vec<Line<'static>> {
    let heading = format!("choose the {} \u{b7} kept for this computer", picker.side.word());
    let mut lines = vec![Line::from(Span::styled(elide_right(&heading, width), theme::dim()))];
    let rows: Vec<Choice> = picker
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| Choice { text: row.text.clone(), current: i == picker.chosen, present: row.present, dim: false })
        .collect();
    lines.extend(super::kit::choices::lines(&rows, picker.cursor, (width, room.saturating_sub(1))));
    lines
}

/// The most inputs the card meters: a line each, so a wide interface does
/// not push the rest of the card off a small screen.
const METERED: usize = 4;

/// The card's rows, `width` columns wide. The most useful first, so a short
/// terminal cuts the least useful. Answers with them the line each row the
/// cursor stops on took, under the tabs' line, for its click.
fn card_lines(nav: &NavState, width: usize) -> (Vec<Line<'static>>, Vec<(usize, Target)>) {
    let setup: &AudioSetup = &nav.audio_setup;
    let mut marks = Vec::new();
    let mut mark = |lines: &Vec<Line<'static>>, at: CardRow| {
        let row = CardRow::ALL.iter().position(|&r| r == at).unwrap_or(0);
        marks.push((lines.len() + 1, Target::Row(List::Setup, row)));
    };
    // A row, lit when it is the one under the cursor — `at` names it, for
    // the rows the cursor stops on.
    let row = |at: Option<CardRow>, label: &str, value: String| {
        let here = at.is_some_and(|at| at == setup.card_row());
        let (label_style, value_style) = if here {
            (theme::amber_bright(), Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val()))
        } else {
            (theme::dim(), theme::normal())
        };
        Line::from(vec![
            Span::styled(if here { "\u{25B8}" } else { " " }, theme::amber_bright()),
            Span::styled(format!("{label:<8}"), label_style),
            Span::styled(elide_right(&value, width.saturating_sub(9)), value_style),
        ])
    };
    // What the choice for a side came to, under its row: red when the
    // device chosen is not here.
    let note = |side: Side| {
        setup.device_note(side, width.saturating_sub(9)).map(|(words, red)| {
            let style = if red { Style::default().fg(theme::rec_active_val()) } else { theme::dim() };
            Line::from(Span::styled(elide_right(&format!("         {words}"), width), style))
        })
    };
    let mut lines = Vec::new();
    match &setup.input {
        Some(input) => {
            mark(&lines, CardRow::Input);
            lines.push(row(Some(CardRow::Input), "input", format!("{} \u{b7} {} in", input.name, input.channels)));
            lines.extend(note(Side::Input));
            let clipped = setup.clipped(INTERFACE);
            let bar = width.saturating_sub(18).min(32) as u16;
            let shown = usize::from(input.channels).clamp(2, METERED);
            for channel in 0..shown {
                let (left, right) = input.status.meters[channel / 2].get();
                let level = if channel % 2 == 0 { left } else { right };
                lines.push(super::kit::meter::input_line(&format!(" in {:<5}", channel + 1), level, bar, clipped));
            }
            // Late: the output asked before the input delivered. Lost: the
            // input arrived with nowhere to go — the output had stalled.
            let underruns = input.status.underruns.load(std::sync::atomic::Ordering::Relaxed);
            let overruns = input.status.overruns.load(std::sync::atomic::Ordering::Relaxed);
            if underruns + overruns > 0 {
                lines.push(Line::from(Span::styled(
                    elide_right(
                        &format!("input late {underruns}\u{d7} \u{b7} lost {overruns}\u{d7} \u{b7} a larger buffer helps"),
                        width,
                    ),
                    Style::default().fg(theme::rec_active_val()),
                )));
            }
        }
        None => {
            let why = setup.no_input.clone().unwrap_or_else(|| "arming an audio track opens it".into());
            mark(&lines, CardRow::Input);
            lines.push(row(Some(CardRow::Input), "input", format!("none \u{b7} {why}")));
            lines.extend(note(Side::Input));
        }
    }
    mark(&lines, CardRow::Output);
    lines.push(row(
        Some(CardRow::Output),
        "output",
        format!("{} \u{b7} {} Hz", setup.output.as_deref().unwrap_or("none"), setup.sample_rate),
    ));
    lines.extend(note(Side::Output));
    let measured = setup.measured_ms().map_or_else(|| "not measured yet".to_string(), |ms| format!("{ms:.1} ms"));
    mark(&lines, CardRow::Latency);
    lines.push(row(Some(CardRow::Latency), "latency", format!("{measured} \u{b7} nudge {:+} ms", setup.nudge_ms)));
    if setup.plugin_delay > 0 {
        lines.push(row(None, "delay", format!("{:.1} ms \u{b7} every track kept in time", setup.plugin_delay_ms())));
    }
    mark(&lines, CardRow::Tone);
    lines.push(row(Some(CardRow::Tone), "tone", if setup.test_tone { "on \u{b7} 440 Hz".into() } else { "off".into() }));
    mark(&lines, CardRow::Cue);
    lines.push(row(Some(CardRow::Cue), "cue", setup.cue_words()));
    mark(&lines, CardRow::Computer);
    lines.push(row(Some(CardRow::Computer), phosphor_app::audio_track::computer::LABEL, setup.computer.card_words()));
    mark(&lines, CardRow::Plugins);
    lines.push(row(Some(CardRow::Plugins), "plugins", nav.plugin_scan.line()));
    if setup.input.is_some() && cfg!(target_os = "macos") {
        lines.push(Line::from(Span::styled(
            elide_right("silent input? allow the terminal in Privacy \u{b7} Microphone", width),
            theme::dim(),
        )));
    }
    lines.push(Line::from(Span::styled(
        elide_right("j/k row \u{b7} enter picks \u{b7} h/l nudge \u{b7} i in \u{b7} O out \u{b7} esc", width),
        theme::muted(),
    )));
    (lines, marks)
}
