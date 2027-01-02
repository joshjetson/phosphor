//! UI rendering: the limiter's panel, and its picture — how much it is
//! taking off now and over the last seconds.
//!
//! Where there is room the panel is a front panel (`panel`): the style in
//! the title with the delay, the reduction meter and its history, and the
//! controls in boxes. Where there is not, it is the house column of knobs
//! with the one line that must survive at any size: the reduction now and
//! the most it took lately.

mod panel;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::master_meter::{lufs_words, too_hot, turn_down_words};
use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::limiter::{
    label, matches_style, natural_param, Listen, CEILING_DEFAULT_DB, PARAM_CEILING, PARAM_CLIP, PARAM_COUNT,
    PARAM_GAIN, PARAM_RELEASE, PARAM_STYLE,
};

use crate::ui::meters::{gr_meter_spans, GR_PANEL_WIDTH};

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// Whether the open chain is the master's: where the loudness readings and
/// the warnings about the safety limiter belong.
fn on_master(nav: &NavState) -> bool {
    !nav.chain_borrowed() && nav.current_track().is_some_and(phosphor_app::state::TrackState::is_master)
}

/// The panel's rows: the controls, then the listen switch, which is not a
/// control — it is never saved, never automated, never copied.
pub(crate) const LIMITER_ROW_LISTEN: usize = PARAM_COUNT;
pub(crate) const LIMITER_ROWS: usize = PARAM_COUNT + 1;

/// What the panel has the speakers listening to, from the meter the
/// effect reads it through.
pub(crate) fn listening(slot: &FxInstance) -> Listen {
    Listen::from_monitor(slot.gr.as_ref().map_or(0, |m| m.monitor()))
}

/// A row's name.
pub(crate) fn row_name(row: usize) -> &'static str {
    if row == LIMITER_ROW_LISTEN { "listen" } else { natural_param(row).map_or("", |p| p.name) }
}

/// A row's reading: a control's value, or what the listen switch plays.
pub(super) fn row_value(slot: &FxInstance, row: usize) -> String {
    if row != LIMITER_ROW_LISTEN {
        return value(&slot.params, row);
    }
    match listening(slot) {
        Listen::Off => "off".into(),
        Listen::Matched => "matched".into(),
        Listen::Delta => "delta".into(),
    }
}

/// What the listen switch plays, in a few more words, for the readout.
fn listen_words(listen: Listen) -> &'static str {
    match listen {
        Listen::Off => "off \u{00b7} the limiter as it renders",
        Listen::Matched => "matched \u{00b7} at the loudness that went in",
        Listen::Delta => "delta \u{00b7} only what it takes away",
    }
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    if panel::fits(area, on_master(nav)) {
        return panel::render(frame, area, nav, (slot, index), ink, hits);
    }
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(LIMITER_ROWS - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(nav, slot, cursor, index, true),
            count: LIMITER_ROWS,
            split_rows: 10,
            width: 19,
            name: &row_name,
            value: &|row| row_value(slot, row),
            live: &|_| true,
            alarm: &|row| alarming(nav, params, row) || (row == LIMITER_ROW_LISTEN && listening(slot) != Listen::Off),
            picture: None,
            meter: Some(meter_line(slot, area.width)),
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// Whether a control is set somewhere it will surprise: on the master, a
/// ceiling above the safety limiter's line, where the two limit the mix
/// twice.
pub(super) fn alarming(nav: &NavState, params: &[f32], control: usize) -> bool {
    control == PARAM_CEILING && on_master(nav) && at(params, PARAM_CEILING) > CEILING_DEFAULT_DB
}

/// What the player should know before trusting the line, in plain words:
/// on the master, a ceiling above the safety limiter's, or a master fader
/// turned up after the limiter.
pub(super) fn warning(nav: &NavState, params: &[f32]) -> Option<String> {
    if !on_master(nav) {
        return None;
    }
    if at(params, PARAM_CEILING) > CEILING_DEFAULT_DB {
        return Some("above \u{2212}1.0 dB the safety limiter acts too \u{00b7} try \u{2212}1.0".into());
    }
    let fader = nav.current_track().and_then(phosphor_app::state::TrackState::volume_db).unwrap_or(0.0);
    (fader > 0.05).then(|| format!("master fader {fader:+.1} dB pushes past the ceiling \u{00b7} set it to 0"))
}

/// The master's loudness as streaming measures it, and what streaming will
/// turn it down by, fitted to `width`; `None` off the master or before the
/// reading has started.
pub(super) fn loudness_line(nav: &NavState, width: usize) -> Option<Line<'static>> {
    if !on_master(nav) {
        return None;
    }
    let reading = nav.master.meter.as_ref()?.reading();
    let peak = reading.true_peak_db.map_or_else(|| "\u{2014}".to_string(), |tp| format!("{tp:.1}"));
    let levels = format!(
        "  {} LUFS-S \u{00b7} {} LUFS-I \u{00b7} {peak} dBTP",
        lufs_words(reading.short_term),
        lufs_words(reading.integrated)
    );
    let room = width.saturating_sub(levels.chars().count() + 3);
    let mut spans = vec![Span::styled(levels, theme::normal())];
    if let Some(words) = turn_down_words(reading.integrated, room) {
        let style = if too_hot(&reading) { alarm_style() } else { theme::muted() };
        spans.push(Span::styled(format!(" \u{00b7} {words}"), style));
    }
    Some(Line::from(spans))
}

/// The meter line's indent and label, before its bar.
const INDENT: &str = "  ";
const METER_INDENT: u16 = INDENT.len() as u16;
const METER_LABEL: &str = "GR";

/// How wide the meter line's bar is in a line `width` wide: as wide as the
/// room allows up to a big meter, never so narrow it cannot say anything.
fn meter_bar_width(width: u16) -> usize {
    // The label, the bar's ends, the reading and "· max -00.0".
    const AROUND: usize = 2 + 3 + 2 + 9 + 12;
    const WIDEST: usize = 64;
    usize::from(width).saturating_sub(AROUND).clamp(4, WIDEST.max(GR_PANEL_WIDTH))
}

/// The meter line's bar in a window, drawn over the line at row `y` of
/// `area` — see [`meter_line`].
pub(super) fn meter_picture(buf: &Buffer, area: Rect, y: u16, slot: &FxInstance) {
    let (current, peak) = slot.gr.as_ref().map_or((0.0, 0.0), |m| m.get());
    let x = crate::ui::meters::gr_bar_x(area.x + METER_INDENT, METER_LABEL);
    let width = (meter_bar_width(area.width) as u16).min(area.right().saturating_sub(x));
    crate::ui::meters::gr_bar_picture(buf, (x, y), current, peak, width);
}

/// The line that survives at any size: the reduction now, as the house's
/// meter bar, and the most it took lately — the bar as wide as `width`
/// leaves room for, so the numbers are never cut off.
pub(super) fn meter_line(slot: &FxInstance, width: u16) -> Line<'static> {
    let (current, peak) = slot.gr.as_ref().map_or((0.0, 0.0), |m| m.get());
    let mut spans = vec![Span::styled(INDENT, theme::bg())];
    spans.extend(gr_meter_spans(METER_LABEL, current, peak, meter_bar_width(width)));
    if peak <= -0.05 {
        spans.push(Span::styled(format!(" \u{00b7} max {peak:.1}"), theme::muted()));
    }
    Line::from(spans)
}

/// An effect's picture in the chain's small tile: the reduction now.
pub(super) fn picture(buf: &mut Buffer, area: Rect, slot: &FxInstance, _ink: Color) {
    if area.width < 6 || area.height == 0 {
        return;
    }
    let (current, peak) = slot.gr.as_ref().map_or((0.0, 0.0), |m| m.get());
    let width = usize::from(area.width.saturating_sub(2)).min(GR_PANEL_WIDTH);
    let text = crate::ui::meters::gr_bar_text(current, peak, width);
    crate::ui::kit::put_str(buf, area.x, area.y, &text, theme::amber());
    crate::ui::meters::gr_bar_picture(buf, (area.x, area.y), current, peak, width as u16);
}

/// One control, in the unit a person reads it in.
pub(super) fn value(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    if let Some(word) = label(control, v) {
        return if control == PARAM_STYLE && !matches_style(params) { format!("{word} \u{00b7}edited") } else { word.to_string() };
    }
    match control {
        PARAM_GAIN => format!("{v:+.1} dB"),
        PARAM_CEILING => format!("{v:.1} dBTP"),
        PARAM_RELEASE if v >= 1000.0 => format!("{:.1} s", v / 1000.0),
        PARAM_RELEASE => format!("{v:.0} ms"),
        PARAM_CLIP if v <= 0.0 => "off".into(),
        PARAM_CLIP => format!("{v:.1} dB"),
        _ => trim_number(v),
    }
}

/// A knob's value in the six cells a ring's gap has.
pub(super) fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_GAIN => format!("{v:+.1}"),
        PARAM_CEILING => format!("{v:.1}"),
        PARAM_RELEASE if v >= 1000.0 => format!("{:.1}s", v / 1000.0),
        PARAM_RELEASE => format!("{v:.0}ms"),
        PARAM_CLIP if v <= 0.0 => "off".into(),
        PARAM_CLIP => format!("{v:.1}"),
        _ => trim_number(v),
    }
}

/// The delay the limiter adds, as the bottom bar and a plugin say theirs.
pub(super) fn delay_words(nav: &NavState) -> String {
    let late = phosphor_app::fx::latency_of(phosphor_app::state::FxType::Limiter, &[], nav.sample_rate);
    phosphor_app::plugins::latency::words(late as u32, nav.sample_rate).unwrap_or_default()
}

/// The line that always survives: in the list, the style and the delay
/// (the front panel's title says those) — or, when there is one, the
/// warning about the line, which outranks them; then the knob under the
/// cursor in full and its travel.
fn readout(nav: &NavState, slot: &FxInstance, control: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let params = &slot.params;
    let mut spans = Vec::new();
    if let Some(words) = warning(nav, params).filter(|_| summary) {
        spans.push(Span::styled(format!(" {words} "), alarm_style()));
    } else if summary {
        spans.extend([
            Span::styled(" lim ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(format!("\u{00b7} {} ", value(params, PARAM_STYLE)), theme::muted()),
            Span::styled(format!("\u{00b7} {} ", delay_words(nav)), theme::dim()),
        ]);
    }
    let lead = if summary { "\u{00b7}" } else { "" };
    if control == LIMITER_ROW_LISTEN {
        spans.push(Span::styled(format!("{lead} listen "), theme::muted()));
        spans.push(Span::styled(listen_words(listening(slot)), theme::normal().add_modifier(Modifier::BOLD)));
        spans.push(Span::styled("  enter switches \u{00b7} h/l off/matched/delta", theme::dim()));
        return Line::from(spans);
    }
    let Some(info) = natural_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("{lead} {} ", info.name), theme::muted()));
    spans.push(Span::styled(value(params, control), theme::normal().add_modifier(Modifier::BOLD)));
    if label(control, 0.0).is_none() {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::limiter::default_natural_params;

    /// The readings a player sees.
    #[test]
    fn the_rows_read_what_they_mean() {
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&p, PARAM_STYLE), "clean");
        assert_eq!(value(&p, PARAM_GAIN), "+0.0 dB");
        assert_eq!(value(&p, PARAM_CEILING), "-1.0 dBTP");
        assert_eq!(value(&p, PARAM_RELEASE), "100 ms");
        assert_eq!(value(&p, PARAM_CLIP), "off");
        p[PARAM_RELEASE] = 60.0;
        assert_eq!(value(&p, PARAM_STYLE), "clean \u{00b7}edited");
        p[PARAM_RELEASE] = 1000.0;
        assert_eq!((value(&p, PARAM_RELEASE).as_str(), short(&p, PARAM_RELEASE).as_str()), ("1.0 s", "1.0s"));
        p[PARAM_GAIN] = 4.5;
        assert_eq!(short(&p, PARAM_GAIN), "+4.5");
    }
}
