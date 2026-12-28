//! UI rendering: the limiter's panel, and its picture — how much it is
//! taking off now and over the last seconds.
//!
//! Where there is room the panel is a front panel (`panel`): the style in
//! the title with the delay, the reduction meter and its history, and the
//! controls in boxes. Where there is not, it is the house column of knobs
//! with the one line that must survive at any size: the reduction now and
//! the most it took lately.

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::limiter::{
    label, matches_style, natural_param, PARAM_CEILING, PARAM_CLIP, PARAM_COUNT, PARAM_GAIN, PARAM_RELEASE, PARAM_STYLE,
};

use crate::ui::meters::{gr_meter_spans, GR_PANEL_WIDTH};

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, hits: &mut HitMap) {
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(PARAM_COUNT - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(nav, params, cursor, index, true),
            count: PARAM_COUNT,
            split_rows: 10,
            width: 19,
            name: &|control| natural_param(control).map_or("", |p| p.name),
            value: &|control| value(params, control),
            live: &|_| true,
            alarm: &|_| false,
            picture: None,
            meter: Some(meter_line(slot)),
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// The line that survives at any size: the reduction now, as the house's
/// meter bar, and the most it took lately.
pub(super) fn meter_line(slot: &FxInstance) -> Line<'static> {
    let (current, peak) = slot.gr.as_ref().map_or((0.0, 0.0), |m| m.get());
    let mut spans = vec![Span::styled("  ", theme::bg())];
    spans.extend(gr_meter_spans("GR", current, peak, GR_PANEL_WIDTH));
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

/// The delay the limiter adds, as the bottom bar and a plugin say theirs.
pub(super) fn delay_words(nav: &NavState) -> String {
    let late = phosphor_app::fx::latency_of(phosphor_app::state::FxType::Limiter, &[], nav.sample_rate);
    phosphor_app::plugins::latency::words(late as u32, nav.sample_rate).unwrap_or_default()
}

/// The line that always survives: in the list, the style and the delay
/// (the front panel's title says those); then the knob under the cursor in
/// full and its travel.
fn readout(nav: &NavState, params: &[f32], control: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let mut spans = Vec::new();
    if summary {
        spans.extend([
            Span::styled(" lim ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(format!("\u{00b7} {} ", value(params, PARAM_STYLE)), theme::muted()),
            Span::styled(format!("\u{00b7} {} ", delay_words(nav)), theme::dim()),
        ]);
    }
    let Some(info) = natural_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("{} {} ", if summary { "\u{00b7}" } else { "" }, info.name), theme::muted()));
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
        assert_eq!(value(&p, PARAM_RELEASE), "1.0 s");
    }
}
