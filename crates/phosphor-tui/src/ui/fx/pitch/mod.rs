//! UI rendering: the pitch shifter's panel.
//!
//! The house column of knobs, reading every control in the words a player
//! uses: the shift in semitones and what interval it is, the glide's time,
//! the mode, and the mix.

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::pitch::{
    label, matches_sound, natural_param, uses, PARAM_CENTS, PARAM_COUNT, PARAM_DELAY, PARAM_DETUNE, PARAM_FEEDBACK,
    PARAM_FORMANT, PARAM_GLIDE, PARAM_MIX, PARAM_SEMI, PARAM_SOUND,
};

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// Why a greyed row will not turn, said the way the delay says it.
pub(crate) fn pitch_why_not(control: usize) -> &'static str {
    match control {
        PARAM_FORMANT => "formant is clean's \u{2014} mode clean to use it",
        PARAM_FEEDBACK => "feedbk is the harmonizer's \u{2014} mode harmonizer to use it",
        PARAM_DELAY => "delay is the harmonizer's \u{2014} mode harmonizer to use it",
        _ => "detune is the harmonizer's \u{2014} mode harmonizer to use it",
    }
}

/// The picture, at any size. Nothing yet: the panel's stage draws it.
pub(super) fn picture(_buf: &mut Buffer, _area: Rect, _slot: &FxInstance, _ink: Color) {}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(PARAM_COUNT - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(params, cursor, index),
            count: PARAM_COUNT,
            split_rows: 10,
            width: 19,
            name: &|control| natural_param(control).map_or("", |p| p.name),
            value: &|control| value(params, control),
            live: &|control| uses(params, control),
            alarm: &|_| false,
            picture: Some(&|buf, r| picture(buf, r, slot, ink)),
            meter: None,
        },
        hits,
    );
}

/// One control, in the unit a person reads it in, and what it means.
pub(super) fn value(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    if let Some(word) = label(control, v) {
        return if control == PARAM_SOUND && !matches_sound(params) { format!("{word} \u{00b7}edited") } else { word.to_string() };
    }
    match control {
        PARAM_SEMI if v == 0.0 => "0 st".into(),
        PARAM_SEMI => format!("{v:+.0} st"),
        PARAM_CENTS if v == 0.0 => "0 c".into(),
        PARAM_CENTS => format!("{v:+.0} c"),
        PARAM_GLIDE => format!("{v:.0} ms"),
        PARAM_DELAY => format!("{v:.0} ms"),
        PARAM_DETUNE if v == 0.0 => "off".into(),
        PARAM_DETUNE => format!("\u{00b1}{v:.0} c"),
        PARAM_MIX if v >= 100.0 => "100% \u{00b7} wet only".into(),
        PARAM_FEEDBACK | PARAM_MIX => format!("{v:.0}%"),
        _ => trim_number(v),
    }
}

/// The line that always survives: the knob under the cursor in full, and
/// its travel.
fn readout(params: &[f32], control: usize, slot_index: usize) -> Line<'static> {
    let mut spans = vec![
        Span::styled(" pit ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
    ];
    let Some(info) = natural_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("\u{00b7} {} ", info.name), theme::muted()));
    spans.push(Span::styled(value(params, control), theme::normal().add_modifier(Modifier::BOLD)));
    if label(control, 0.0).is_none() {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}
