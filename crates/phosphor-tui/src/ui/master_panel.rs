//! UI rendering: the master's own page, beside its rack — a master strip:
//! the mix's level on two big meters, the safety limiter and what it takes
//! off, the master's fader, mute and mono check, and how loud the mix is as
//! a streaming service measures it (see `phosphor_app::master_meter`).
//!
//! Tall, every part has a line of its own. Short — the smallest screen
//! gives the page a handful of rows — the meters go first, then the whole
//! reading on one line, then the controls as room allows.

use super::kit::meter::{dbfs, meter_h, peak_words, send_bar, Level};
use super::*;
use phosphor_app::master_meter::{lufs_words, PageRow, Reading, TRUE_PEAK_CEILING_DB};

/// Rows a page needs for its tall form.
const TALL: usize = 11;

/// The master's page.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let (w, h) = (area.width, usize::from(area.height));
    let Some(index) = nav.tracks.iter().position(|t| t.is_master()) else { return };
    if w < 8 || h == 0 {
        return;
    }
    let master = &nav.tracks[index];
    let reading = nav.master.meter.as_ref().map_or(Reading::default(), |m| m.reading());
    let held = nav.meters.at(index);
    let (reduction, lim_peak) = nav.limiter_gr.get();
    let focused = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll;
    let tall = h >= TALL;
    let mut lines: Vec<(Line<'static>, Option<Target>)> = Vec::new();

    // The meters: two rows, drawn into the buffer after the text.
    let meter_rows = if h >= 4 { 2 } else { 0 };
    for _ in 0..meter_rows {
        lines.push((Line::from(""), None));
    }
    if tall {
        // The held peak, red from full scale up as the top bar's is, and
        // the limiter named for what it is.
        lines.push((
            Line::from(vec![
                Span::styled(" peak ", theme::dim()),
                Span::styled(format!("{} dB", peak_words(held.max).trim_start()), peak_style(held.max)),
            ]),
            None,
        ));
        let mut limiter = vec![Span::styled(" safety limiter \u{00b7} \u{2212}1 dBFS \u{00b7} always on  ", theme::dim())];
        limiter.extend(super::meters::gr_meter_spans("GR", reduction, lim_peak, super::meters::GR_COMPACT_WIDTH));
        lines.push((Line::from(limiter), None));
        lines.push((Line::from(""), None));
    } else {
        lines.push((summary_line(reading, held.max, reduction), Some(Target::MasterReading)));
    }

    // The controls, one row each, the cursor's marked.
    let bar_w = usize::from(w).saturating_sub(24).clamp(4, 20);
    for row in PageRow::ALL {
        if !tall && row == PageRow::Loudness {
            continue;
        }
        let here = focused && nav.master.row == row;
        let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
        let mark = Span::styled(if here { " \u{25B6} " } else { "   " }, style);
        let (label, value, target): (&str, Vec<Span<'static>>, Target) = match row {
            PageRow::Level => {
                let held_style = if here && nav.master.held { theme::amber() } else { theme::muted() };
                let db = format!("{} dB", phosphor_app::format::fader_db(master.volume));
                (
                    "level",
                    vec![
                        Span::styled(send_bar(super::track_header::fader_position(master.volume), bar_w, None), held_style),
                        Span::styled(format!(" {db}"), style),
                    ],
                    Target::Track(index, TrackElement::Volume),
                )
            }
            PageRow::Mute => (
                "mute",
                vec![Span::styled(if master.muted { "on \u{00b7} the mix is silent" } else { "off" }, on_style(master.muted))],
                Target::Track(index, TrackElement::Mute),
            ),
            PageRow::Mono => (
                "mono",
                vec![
                    Span::styled(if nav.master.mono { "on" } else { "off" }, on_style(nav.master.mono)),
                    Span::styled(" \u{00b7} a listening check, exports stay stereo", theme::dim()),
                ],
                Target::Track(index, TrackElement::Mono),
            ),
            PageRow::Loudness => ("loudness", loudness_spans(reading, usize::from(w)), Target::MasterReading),
        };
        let mut spans = vec![mark, Span::styled(format!("{label:<9}"), style)];
        spans.extend(value);
        lines.push((Line::from(spans), Some(target)));
    }

    // The way to every strip at once, where a player looking for the mixer
    // on the master would look.
    lines.push((
        Line::from(vec![
            Span::styled(" spc 4", theme::amber()),
            Span::styled(" \u{00b7} the whole mixer: every strip side by side", theme::dim()),
        ]),
        Some(Target::Action(SpaceAction::Mixer)),
    ));
    if tall {
        lines.push((Line::from(""), None));
        let keys = if nav.master.held {
            " h/l level \u{00b7} H/L in fives \u{00b7} esc lets go"
        } else {
            " j/k pick \u{00b7} enter hold or switch \u{00b7} m mute \u{00b7} h the rack"
        };
        lines.push((Line::from(Span::styled(keys, theme::dim())), None));
    }

    // Down: the text, its hits, then the meters into their rows.
    for (y, (line, target)) in lines.into_iter().take(h).enumerate() {
        let rect = Rect::new(area.x, area.y + y as u16, w, 1);
        if let Some(target) = target {
            hits.add(rect, target);
        }
        frame.render_widget(Paragraph::new(fit_line(line, usize::from(w))), rect);
    }
    if meter_rows > 0 {
        let (l, r) = master.vu_levels();
        let meter_w = w.saturating_sub(10);
        let buf = frame.buffer_mut();
        for (y, (label, linear)) in [("L", l), ("R", r)].into_iter().enumerate() {
            let y = area.y + y as u16;
            kit::put_str(buf, area.x + 1, y, label, theme::muted());
            let level = Level { db: dbfs(linear), peak_db: dbfs(held.tick()), clipped: held.clipped };
            meter_h(buf, area.x + 3, y, meter_w, level, theme::bg_val());
            kit::put_str(buf, area.x + 4 + meter_w, y, &peak_words(linear), theme::dim());
        }
    }
}

/// A held peak's colour: red from full scale up, as the top bar's.
fn peak_style(peak: f32) -> Style {
    if peak <= 0.0 {
        theme::dim()
    } else if dbfs(peak) >= 0.0 {
        Style::default().fg(theme::glow().clip).bg(theme::bg_val()).add_modifier(Modifier::BOLD)
    } else {
        theme::normal()
    }
}

/// A switch's word, lit while it is on.
fn on_style(on: bool) -> Style {
    if on { theme::amber_bright() } else { theme::dim() }
}

/// The true peak, red above the ceiling streaming services ask for.
fn true_peak(reading: Reading) -> (String, Style) {
    let words = reading.true_peak_db.map_or_else(|| "\u{2014}".to_string(), |db| format!("{db:.1}"));
    let hot = reading.true_peak_db.is_some_and(|db| db > TRUE_PEAK_CEILING_DB);
    let style = if hot { Style::default().fg(theme::glow().clip).bg(theme::bg_val()).add_modifier(Modifier::BOLD) } else { theme::normal() };
    (words, style)
}

/// `M -14.2  S -14.8  I -15.1 LUFS  TP -0.8 dBTP`, for the tall page.
fn loudness_spans(r: Reading, w: usize) -> Vec<Span<'static>> {
    let (tp, tp_style) = true_peak(r);
    let unit = if w >= 56 { " LUFS" } else { "" };
    vec![
        Span::styled("M ", theme::dim()),
        Span::styled(lufs_words(r.momentary), theme::normal()),
        Span::styled("  S ", theme::dim()),
        Span::styled(lufs_words(r.short_term), theme::normal()),
        Span::styled("  I ", theme::dim()),
        Span::styled(lufs_words(r.integrated), theme::normal().add_modifier(Modifier::BOLD)),
        Span::styled(unit, theme::dim()),
        Span::styled("  TP ", theme::dim()),
        Span::styled(tp, tp_style),
    ]
}

/// The whole reading on one line, for a short page:
/// `-14.2 LUFS-S · -9.8 I · pk -1.0 · GR 0.4`.
fn summary_line(r: Reading, peak: f32, reduction: f32) -> Line<'static> {
    let gr = if reduction <= -0.05 { format!("{:.1}", -reduction) } else { "0.0".into() };
    Line::from(vec![
        Span::styled(format!(" {}", lufs_words(r.short_term)), theme::normal().add_modifier(Modifier::BOLD)),
        Span::styled(" LUFS-S \u{00b7} ", theme::dim()),
        Span::styled(lufs_words(r.integrated), theme::normal()),
        Span::styled(" I \u{00b7} pk ", theme::dim()),
        Span::styled(peak_words(peak).trim_start().to_string(), peak_style(peak)),
        Span::styled(" \u{00b7} GR ", theme::dim()),
        Span::styled(gr, theme::normal()),
    ])
}
