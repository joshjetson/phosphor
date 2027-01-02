//! UI rendering: the saturator's panel, and its picture — the curve the
//! sound is bent through, at the drive and bias set, so a turn of the
//! drive shows the knee coming in.
//!
//! Where there is room the panel is a front panel ([`panel`]): the sound's
//! name across the top, the curve, and the controls in boxes — the drive
//! with its heat lights, the crush, the output. Where there is not, it is
//! the house column of knobs. Both read every control the same way.

mod panel;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::saturator::{
    label, matched_db, matches_sound, natural_param, transfer, PARAM_AUTO, PARAM_BIAS, PARAM_BITS, PARAM_COUNT,
    PARAM_DRIVE, PARAM_MIX, PARAM_MODE, PARAM_OUTPUT, PARAM_RATE, PARAM_SOUND, PARAM_TONE, BITS_OFF, RATE_OFF_HZ,
};

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// What a row is called.
pub(crate) fn sat_row_name(row: usize) -> &'static str {
    natural_param(row).map_or("", |p| p.name)
}

/// The curve as the sound is bent through it, input −1..1 across, output
/// scaled to fill the height with the automatic gain's view of it: at a
/// quiet drive a straight line, at a loud one a knee or a fold.
///
/// `input_db`, while the signal plays, marks where its peaks are riding the
/// curve, as Ableton's saturator rides a dot on its: right of the middle by
/// the input's level, so a dot in the bend is a sound being driven.
pub(super) fn picture(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color, input_db: Option<f32>) {
    let top = (0..=64).map(|i| transfer(params, f64::from(i) / 32.0 - 1.0).abs()).fold(1.0e-9, f64::max);
    let riding = input_db
        .filter(|&db| db > phosphor_app::analyser::LEVEL_FLOOR_DB)
        .map(|db| 0.5 + 0.5 * f64::from(10f32.powf(db / 20.0).min(1.0)));
    crate::ui::kit::pictures::wave(buf, area, &|x| transfer(params, 2.0 * x - 1.0) / top, ink, riding);
}

/// The curve on a panel, all of it a handle for the drive — dragged up the
/// sound bends harder, as the knob under it turns, a key's step a row; the
/// wheel turns it too.
pub(super) fn picture_held(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color, input_db: Option<f32>, hits: &mut HitMap) {
    use crate::ui::hit::{Handle, Pull};
    picture(buf, area, params, ink, input_db);
    let drive = Control::Fx(PARAM_DRIVE);
    hits.add(area, Target::Handle(Handle { across: None, up: Some(Pull::step(drive)), wheel: Some(drive) }));
}

/// The input's level while the analyser listens at the open panel's
/// `index`: where the picture's dot rides.
fn input_db(nav: &NavState, index: usize) -> Option<f32> {
    super::signal::listening(nav, index).map(|a| a.level_db(phosphor_app::analyser::Which::In))
}

/// One row, in the unit a person reads it in.
pub(crate) fn value(params: &[f32], row: usize) -> String {
    let v = at(params, row);
    if let Some(word) = label(row, v) {
        return match row {
            PARAM_SOUND if !matches_sound(params) => format!("{word} \u{00b7}edited"),
            PARAM_AUTO if v >= 0.5 => "on \u{00b7} same loudness".into(),
            _ => word.to_string(),
        };
    }
    match row {
        PARAM_DRIVE | PARAM_OUTPUT => format!("{v:+.1} dB"),
        PARAM_TONE if v == 0.0 => "flat".into(),
        PARAM_TONE => format!("{v:+.1} dB {}", if v > 0.0 { "brighter" } else { "darker" }),
        PARAM_BITS if v >= BITS_OFF => "off".into(),
        PARAM_BITS => format!("{v:.1} bits"),
        PARAM_RATE if v >= RATE_OFF_HZ => "off".into(),
        PARAM_RATE => format!("{} Hz", hz_label(v)),
        PARAM_MIX if v >= 100.0 => "100% \u{00b7} wet only".into(),
        _ => format!("{v:.0}%"),
    }
}

/// A knob's value in the six cells a ring's gap has.
fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_DRIVE | PARAM_TONE | PARAM_OUTPUT => format!("{v:+.1}"),
        PARAM_BITS if v >= BITS_OFF => "off".into(),
        PARAM_BITS => format!("{v:.1}b"),
        PARAM_RATE if v >= RATE_OFF_HZ => "off".into(),
        PARAM_RATE => hz_label(v),
        _ => format!("{v:.0}%"),
    }
}

/// How much the automatic gain is taking off for the drive: the readout's
/// word on what the knob is doing, so a quiet result is not taken for a
/// broken one.
fn gain_words(params: &[f32]) -> Option<String> {
    let taken = matched_db(params);
    (at(params, PARAM_AUTO) >= 0.5 && taken.abs() >= 0.5).then(|| format!("auto {taken:+.1} dB"))
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    if panel::fits(area) {
        return panel::render(frame, area, nav, (slot, index), ink, hits);
    }
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(PARAM_COUNT - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(params, cursor, index, true),
            count: PARAM_COUNT,
            split_rows: 8,
            width: 20,
            name: &sat_row_name,
            value: &|row| value(params, row),
            live: &|_| true,
            alarm: &|_| false,
            picture: Some(&|buf, r, hits| picture_held(buf, r, params, ink, input_db(nav, index), hits)),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// The line that always survives: in the list, the mode and the drive
/// (the front panel's title and curve say them); then the row under the
/// cursor in full and its travel, and what the automatic gain is doing.
fn readout(params: &[f32], row: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let mut spans = Vec::new();
    if summary {
        spans.extend([
            Span::styled(" sat ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(format!("\u{00b7} {} {} \u{00b7} ", value(params, PARAM_MODE), value(params, PARAM_DRIVE)), theme::muted()),
        ]);
    }
    spans.push(Span::styled(format!("{} ", sat_row_name(row)), theme::muted()));
    spans.push(Span::styled(value(params, row), theme::normal().add_modifier(Modifier::BOLD)));
    if let Some(info) = natural_param(row).filter(|_| label(row, 0.0).is_none()) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    if let Some(words) = gain_words(params).filter(|_| matches!(row, PARAM_DRIVE | PARAM_BIAS | PARAM_MODE | PARAM_AUTO)) {
        spans.push(Span::styled(format!("  \u{00b7} {words}"), theme::dim()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::saturator::default_natural_params;

    /// The readings a player sees.
    #[test]
    fn the_rows_read_what_they_mean() {
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&p, PARAM_SOUND), "tube glow");
        assert_eq!(value(&p, PARAM_MODE), "tube");
        assert_eq!(value(&p, PARAM_DRIVE), "+6.0 dB");
        assert_eq!(value(&p, PARAM_BITS), "off");
        assert_eq!(value(&p, PARAM_RATE), "off");
        assert_eq!(value(&p, PARAM_AUTO), "on \u{00b7} same loudness");
        p[PARAM_BITS] = 8.0;
        p[PARAM_RATE] = 11_025.0;
        p[PARAM_TONE] = -2.0;
        assert_eq!(value(&p, PARAM_BITS), "8.0 bits");
        assert_eq!(value(&p, PARAM_RATE), "11k Hz");
        assert_eq!(value(&p, PARAM_TONE), "-2.0 dB darker");
        assert_eq!(value(&p, PARAM_SOUND), "tube glow \u{00b7}edited");
        p[PARAM_DRIVE] = 24.0;
        assert!(gain_words(&p).is_some_and(|w| w.starts_with("auto -")), "{:?}", gain_words(&p));
        for row in 0..PARAM_COUNT {
            assert!(short(&p, row).chars().count() <= 6, "{}", short(&p, row));
        }
    }
}
