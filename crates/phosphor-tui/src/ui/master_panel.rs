//! UI rendering: the master's own page, beside its rack — the mix's level,
//! what the safety limiter takes off, and how loud it is as a streaming
//! service measures it (see `phosphor_app::master_meter`).
//!
//! Tall: the two sides' meters across the page, the held peak and the
//! limiter's reduction, then momentary, short-term and integrated LUFS and
//! the true peak, then the mono check and the keys. Short — the smallest
//! screen gives the page three rows or so — the meters go first and the
//! loudness keeps one line.

use super::kit::meter::{dbfs, meter_h, peak_words, Level};
use super::*;
use phosphor_app::master_meter::{lufs_words, Reading, TRUE_PEAK_CEILING_DB};

/// The master's page.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let (w, h) = (area.width, usize::from(area.height));
    let Some(index) = nav.tracks.iter().position(|t| t.is_master()) else { return };
    if w < 8 || h == 0 {
        return;
    }
    let reading = nav.master.meter.as_ref().map(|m| m.reading());
    let mut y = area.y;
    let bottom = area.y + area.height;

    // The meters, when there is room for them and the loudness under.
    if h >= 3 {
        let (l, r) = nav.tracks[index].vu_levels();
        let held = nav.meters.at(index);
        let bar_w = w.saturating_sub(10);
        let buf = frame.buffer_mut();
        for (label, linear) in [("L", l), ("R", r)] {
            kit::put_str(buf, area.x + 1, y, label, theme::muted());
            let level = Level { db: dbfs(linear), peak_db: dbfs(held.tick()), clipped: held.clipped };
            meter_h(buf, area.x + 3, y, bar_w, level, theme::bg_val());
            kit::put_str(buf, area.x + 4 + bar_w, y, &peak_words(linear), theme::dim());
            y += 1;
        }
        if h >= 6 {
            // The held peak — red from full scale up, as the top bar's —
            // and the limiter, through the widget the top bar draws it with.
            let peak_style = if held.max <= 0.0 {
                theme::dim()
            } else if dbfs(held.max) >= 0.0 {
                Style::default().fg(theme::glow().clip).bg(theme::bg_val()).add_modifier(Modifier::BOLD)
            } else {
                theme::normal()
            };
            let (reduction, lim_peak) = nav.limiter_gr.get();
            let mut spans = vec![
                Span::styled(" peak ", theme::dim()),
                Span::styled(format!("{} dB", peak_words(held.max).trim_start()), peak_style),
                Span::styled("   ", theme::bg()),
            ];
            spans.extend(super::meters::gr_meter_spans("lim", reduction, lim_peak, super::meters::GR_COMPACT_WIDTH));
            frame.render_widget(Paragraph::new(fit_line(Line::from(spans), usize::from(w))), Rect::new(area.x, y, w, 1));
            y += 2;
        }
    }

    // The loudness: one line, the readings a master is judged by.
    if y < bottom {
        let line = loudness_line(reading, usize::from(w));
        hits.add(Rect::new(area.x, y, w, 1), Target::MasterReading);
        frame.render_widget(Paragraph::new(line), Rect::new(area.x, y, w, 1));
        y += 1;
    }
    if y + 1 < bottom && h >= 6 {
        y += 1;
    }
    if y < bottom {
        let mono = if nav.master.mono { "mono on" } else { "mono off" };
        let hint = Line::from(vec![
            Span::styled(format!(" {mono}"), if nav.master.mono { theme::amber_bright() } else { theme::dim() }),
            Span::styled(" \u{00b7} enter measures again \u{00b7} a adds an effect", theme::dim()),
        ]);
        frame.render_widget(Paragraph::new(fit_line(hint, usize::from(w))), Rect::new(area.x, y, w, 1));
    }
}

/// `M -14.2  S -14.8  I -15.1 LUFS  TP -0.8`, the true peak red above
/// the ceiling streaming services ask for; shortened to fit.
fn loudness_line(reading: Option<Reading>, w: usize) -> Line<'static> {
    let r = reading.unwrap_or(Reading { momentary: None, short_term: None, integrated: None, true_peak_db: None });
    let tp = r.true_peak_db.map_or_else(|| "\u{2014}".to_string(), |db| format!("{db:.1}"));
    let hot = r.true_peak_db.is_some_and(|db| db > TRUE_PEAK_CEILING_DB);
    let tp_style = if hot {
        Style::default().fg(theme::glow().clip).bg(theme::bg_val()).add_modifier(Modifier::BOLD)
    } else {
        theme::normal()
    };
    let label = theme::dim;
    let unit = if w >= 46 { " LUFS" } else { "" };
    let tp_unit = if w >= 46 { " dBTP" } else { "" };
    let line = Line::from(vec![
        Span::styled(" M ", label()),
        Span::styled(lufs_words(r.momentary), theme::normal()),
        Span::styled("  S ", label()),
        Span::styled(lufs_words(r.short_term), theme::normal()),
        Span::styled("  I ", label()),
        Span::styled(lufs_words(r.integrated), theme::normal().add_modifier(Modifier::BOLD)),
        Span::styled(unit, label()),
        Span::styled("  TP ", label()),
        Span::styled(tp, tp_style),
        Span::styled(tp_unit, label()),
    ]);
    fit_line(line, w)
}
