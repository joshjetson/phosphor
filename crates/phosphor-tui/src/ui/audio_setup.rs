//! The audio setup card (Space G): the devices, the input and its meters,
//! how late recordings arrive and the player's correction, and a test
//! tone. Every fact on it is [`phosphor_app::audio_track::setup`]'s; this
//! only lays them out.

use super::*;

use phosphor_app::audio_track::setup::{AudioSetup, INTERFACE};
use phosphor_app::state::elide_right;

/// The card's width: room for a device name, never wider than the screen.
const WIDTH: u16 = 60;

pub(super) fn render_audio_setup(frame: &mut Frame, nav: &NavState) {
    let area = frame.area();
    let width = WIDTH.min(area.width.saturating_sub(2)).max(20);
    let text = usize::from(width.saturating_sub(4));
    let midi = nav.midi_out.setup_midi;
    let mut lines = vec![tab_row(midi)];
    // The MIDI tab's port rows: what the screen holds less the border, the
    // tabs, the heading and the two lines under the list.
    let room = usize::from(area.height.saturating_sub(7)).max(1);
    lines.extend(if midi { midi_lines(nav, text, room) } else { card_lines(nav, text) });
    let height = (lines.len() as u16 + 2).min(area.height);
    let x = area.width.saturating_sub(width) / 2;
    let y = area.height.saturating_sub(height) / 2;
    let card = Rect::new(x, y, width, height);
    frame.render_widget(Clear, card);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" audio & MIDI setup ", theme::amber_bright().add_modifier(Modifier::BOLD)));
    let inner = block.inner(card);
    frame.render_widget(block, card);
    frame.render_widget(Paragraph::new(lines), inner);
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

/// The MIDI tab: every output port, and where the clock goes. A port the
/// clock is set for that is not plugged in keeps its row, red.
fn midi_lines(nav: &NavState, width: usize, room: usize) -> Vec<Line<'static>> {
    use phosphor_app::midi_out::clock::mode_label;
    use phosphor_app::midi_out::field::latency_words;
    let panel = &nav.midi_out;
    let rows = panel.setup_ports();
    let mut lines = vec![Line::from(Span::styled(
        elide_right(&format!("{:<24} {:<14} offset", "output", "clock"), width),
        theme::dim(),
    ))];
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
        // Trimmed: padding past the last word would be drawn in the row's
        // own colour, a dark patch on the card where no offset is shown.
        let text = format!("{:<24} {:<14} {offset}", elide_right(&name, 24), mode_label(clock.mode)).trim_end().to_string();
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
        elide_right("j/k port \u{b7} enter clock \u{b7} h/l offset \u{b7} H/L by 1 ms \u{b7} esc", width),
        theme::muted(),
    )));
    lines
}

/// The card's rows, `width` columns wide. The most useful first, so a short
/// terminal cuts the least useful.
fn card_lines(nav: &NavState, width: usize) -> Vec<Line<'static>> {
    let setup: &AudioSetup = &nav.audio_setup;
    let row = |label: &str, value: String| {
        Line::from(vec![
            Span::styled(format!("{label:<9}"), theme::dim()),
            Span::styled(elide_right(&value, width.saturating_sub(9)), theme::normal()),
        ])
    };
    let mut lines = Vec::new();
    match &setup.input {
        Some(input) => {
            lines.push(row("input", format!("{} \u{b7} {} ch", input.name, input.channels)));
            let (one, two) = input.status.meter.get();
            let clipped = setup.clipped(INTERFACE);
            let bar = width.saturating_sub(18).min(32) as u16;
            lines.push(super::kit::meter::input_line("in 1     ", one, bar, clipped));
            lines.push(super::kit::meter::input_line("in 2     ", two, bar, clipped));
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
            lines.push(row("input", format!("none \u{b7} {why}")));
        }
    }
    lines.push(row(
        "output",
        format!("{} \u{b7} {} Hz", setup.output.as_deref().unwrap_or("none"), setup.sample_rate),
    ));
    let measured = setup.measured_ms().map_or_else(|| "not measured yet".to_string(), |ms| format!("{ms:.1} ms"));
    lines.push(row("latency", format!("{measured} \u{b7} nudge {:+} ms", setup.nudge_ms)));
    if setup.plugin_delay > 0 {
        lines.push(row("delay", format!("{:.1} ms \u{b7} every track kept in time", setup.plugin_delay_ms())));
    }
    lines.push(row("tone", if setup.test_tone { "on \u{b7} 440 Hz".into() } else { "off".into() }));
    lines.push(row("cue", setup.cue_words()));
    lines.push(row("plugins", nav.plugin_scan.line()));
    if setup.input.is_some() && cfg!(target_os = "macos") {
        lines.push(Line::from(Span::styled(
            elide_right("silent input? allow the terminal in Privacy \u{b7} Microphone", width),
            theme::dim(),
        )));
    }
    lines.push(Line::from(Span::styled(
        elide_right("h/l nudge \u{b7} H/L by 10 \u{b7} t tone \u{b7} o cue \u{b7} s scan \u{b7} esc", width),
        theme::muted(),
    )));
    lines
}
