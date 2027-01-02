//! The reverb's panel and face.
//!
//! Its picture is a sketch, and says so: a reverb's real decay is an
//! energy-decay curve that would need an impulse response to draw and a
//! second of audio to update. What the settings *ask for* — the pre-delay's
//! gap, the room's early reflections, the level falling sixty decibels over
//! the decay time and the highs falling sooner where the damping takes them —
//! can be drawn honestly, as long as it is called what it is.

use super::*;

use phosphor_dsp::fx::reverb::{
    natural_param as reverb_param, Algorithm, PARAM_ALGORITHM, PARAM_COUNT as REVERB_PARAMS, PARAM_DAMP_HZ,
    PARAM_DECAY_S, PARAM_LOW_CUT_HZ, PARAM_MOD_RATE_HZ, PARAM_PREDELAY_MS, PARAM_SIZE,
};

use crate::ui::kit::pictures::fx::decay_sketch;

/// The algorithm a parameter vector names.
pub(crate) fn reverb_algorithm(params: &[f32]) -> Algorithm {
    Algorithm::from_index(params.get(PARAM_ALGORITHM).copied().unwrap_or(0.0).round().max(0.0) as usize)
}

/// One control, in the unit a person reads it in.
pub(crate) fn reverb_value(params: &[f32], control: usize) -> String {
    let value = params.get(control).copied().unwrap_or(0.0);
    match control {
        PARAM_ALGORITHM => reverb_algorithm(params).label().to_string(),
        PARAM_PREDELAY_MS => format!("{value:.0} ms"),
        // Two decimals under a second and one above it: the difference
        // between 0.45 and 0.50 is audible and the difference between 8.0 and
        // 8.05 is not.
        PARAM_DECAY_S => {
            if value < 1.0 {
                format!("{value:.2} s")
            } else {
                format!("{value:.1} s")
            }
        }
        PARAM_SIZE => format!("{value:.2}"),
        PARAM_DAMP_HZ | PARAM_LOW_CUT_HZ => format!("{} Hz", hz_label(value)),
        PARAM_MOD_RATE_HZ => format!("{value:.2} Hz"),
        _ => format!("{value:.0}%"),
    }
}

/// The line that always survives: what the control under the cursor is, in
/// full, with its travel.
fn reverb_readout(params: &[f32], control: usize, slot_index: usize) -> Line<'static> {
    let algorithm = reverb_algorithm(params);
    let mut spans = vec![
        Span::styled(" rvb ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
        Span::styled(format!("\u{00b7} {} ", algorithm.label()), theme::muted()),
    ];
    let Some(info) = reverb_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("\u{00b7} {} ", info.name), theme::muted()));
    spans.push(Span::styled(reverb_value(params, control), theme::normal().add_modifier(Modifier::BOLD)));
    if algorithm.uses(control) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    } else {
        // Greyed on the strip and refused by the keys, said once more here in
        // words: the spring's input stage is its dispersion chain, so there
        // are no diffuser coefficients for this control to scale.
        spans.push(Span::styled(format!("  \u{2014} no effect on the {}", algorithm.label()), theme::dim()));
    }
    Line::from(spans)
}

/// The decay sketch, from the controls that shape it.
pub(super) fn picture(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color) {
    let at = |i: usize| f64::from(params.get(i).copied().unwrap_or(0.0));
    let decay = at(PARAM_DECAY_S).max(0.05);
    // The damping's corner against the top of the band: a damp at 20 kHz
    // leaves the highs as long as the rest, one at 2 kHz takes them in a
    // fraction of the time.
    let highs = decay * (at(PARAM_DAMP_HZ) / 20_000.0).clamp(0.1, 1.0).sqrt();
    decay_sketch(buf, area, at(PARAM_PREDELAY_MS) / 1000.0, decay, at(PARAM_SIZE), highs, ink);
}

/// The reverb's twelve controls as a column of knobs, the sketch beside.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let algorithm = reverb_algorithm(params);
    let cursor = nav.clip_view.fx.band.min(REVERB_PARAMS - 1);
    let sketch = |buf: &mut Buffer, r: Rect, _: &mut HitMap| picture(buf, r, params, ink);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: reverb_readout(params, cursor, index),
            count: REVERB_PARAMS,
            split_rows: 8,
            width: 11,
            name: &|control| reverb_param(control).map_or("", |p| p.name),
            value: &|control| reverb_value(params, control),
            live: &|control| algorithm.uses(control),
            alarm: &|_| false,
            picture: Some(&sketch),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// The reverb's face: the sketch, and its twelve knobs on two pages.
pub(super) fn render_face(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let algorithm = reverb_algorithm(params);
    let sketch = |buf: &mut Buffer, r: Rect, _: &mut HitMap| picture(buf, r, params, ink);
    render_list_face(
        frame,
        area,
        nav,
        ink,
        ListFace {
            title: format!("Reverb \u{00B7} {}{}", algorithm.label(), if slot.bypass { " \u{00B7} bypassed" } else { "" }),
            pages: &["ROOM", "MOD"],
            count: REVERB_PARAMS,
            name: &|control| reverb_param(control).map_or("", |p| p.name),
            value: &|control| reverb_value(params, control),
            live: &|control| algorithm.uses(control),
            position: &|control| {
                reverb_param(control).map_or((0.0, false), |p| natural_position(params.get(control).copied().unwrap_or(0.0), p.min, p.max))
            },
            picture: &sketch,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}
