//! UI rendering: the gate's panel, and its picture — the level the gate
//! hears against the two lines that open and close it, and how far it is
//! taking the sound down now.
//!
//! Where there is room the panel is a front panel ([`panel`]); where there
//! is not, the house column of knobs. Two rows are not parameters: the key
//! the gate hears (Enter picks it, as on the compressor's source row) and
//! listen, which plays what the gate hears — never saved, never exported,
//! and off once the panel goes.

mod panel;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::sidechain::KeyAt;
use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::gate::{
    is_flipped, label, matches_sound, natural_param, PARAM_ATTACK, PARAM_COUNT, PARAM_FLIP, PARAM_HIGH_PASS, PARAM_HOLD,
    PARAM_LOOKAHEAD, PARAM_LOW_PASS, PARAM_RANGE, PARAM_RELEASE, PARAM_RETURN, PARAM_SOUND, PARAM_THRESHOLD,
    HIGH_PASS_OFF_HZ, LOW_PASS_OFF_HZ, RANGE_SHUT_DB,
};

/// The row that picks the key the gate hears, and the one that listens to
/// it.
pub(crate) const GATE_ROW_KEY: usize = PARAM_COUNT;
pub(crate) const GATE_ROW_LISTEN: usize = PARAM_COUNT + 1;
/// How many rows the panel has.
pub(crate) const GATE_ROWS: usize = PARAM_COUNT + 2;

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// What a row is called.
pub(crate) fn gate_row_name(row: usize) -> &'static str {
    match row {
        GATE_ROW_KEY => "key",
        GATE_ROW_LISTEN => "listen",
        _ => natural_param(row).map_or("", |p| p.name),
    }
}

/// Whether a row does anything here: the key and listen where a track can
/// be named — a loop's or a bus's gate hears itself.
pub(crate) fn gate_row_live(nav: &NavState, row: usize) -> bool {
    match row {
        GATE_ROW_KEY => nav.loop_fx().is_none() && nav.current_track().is_some_and(phosphor_app::sidechain::keys),
        GATE_ROW_LISTEN => nav.loop_fx().is_none(),
        _ => row < PARAM_COUNT,
    }
}

/// Why a greyed row will not turn.
pub(crate) fn gate_why_not(nav: &NavState) -> &'static str {
    if nav.loop_fx().is_some() { "a loop has no other track to key it" } else { "a bus can't be keyed \u{2014} put it on a track" }
}

/// Whether the open gate is listening to its key.
pub(crate) fn gate_listening(slot: &FxInstance) -> bool {
    slot.gr.as_ref().is_some_and(|m| m.monitor() & 3 == phosphor_app::fx::gate::LISTEN)
}

/// The key the gate hears, as its row reads it.
fn key_words(nav: &NavState) -> String {
    match KeyAt::panel(nav).map(|at| phosphor_app::sidechain::label(nav, at)) {
        Some(label) if label != "off" => label,
        Some(_) => "this track \u{00b7} enter picks".into(),
        None => "this loop".into(),
    }
}

/// One row, in the unit a person reads it in.
pub(crate) fn value(nav: &NavState, slot: &FxInstance, params: &[f32], row: usize) -> String {
    match row {
        GATE_ROW_KEY => return key_words(nav),
        GATE_ROW_LISTEN => return if gate_listening(slot) { "on \u{00b7} the key alone".into() } else { "off".into() },
        _ => {}
    }
    let v = at(params, row);
    if let Some(word) = label(row, v) {
        return match row {
            PARAM_SOUND if !matches_sound(params) => format!("{word} \u{00b7}edited"),
            PARAM_FLIP if v >= 0.5 => "duck \u{00b7} quieter on the key".into(),
            PARAM_LOOKAHEAD if v >= 0.5 => format!("{word} \u{00b7} the mix waits"),
            _ => word.to_string(),
        };
    }
    match row {
        PARAM_THRESHOLD => format!("{v:.1} dB"),
        PARAM_RETURN => format!("{v:.1} dB \u{00b7} shuts at {:.1}", at(params, PARAM_THRESHOLD) - v),
        PARAM_RANGE if v <= RANGE_SHUT_DB => "shut".into(),
        PARAM_RANGE => format!("{v:.1} dB"),
        PARAM_ATTACK | PARAM_HOLD | PARAM_RELEASE => milliseconds(v),
        PARAM_HIGH_PASS if v <= HIGH_PASS_OFF_HZ => "off".into(),
        PARAM_LOW_PASS if v >= LOW_PASS_OFF_HZ => "off".into(),
        PARAM_HIGH_PASS | PARAM_LOW_PASS => format!("{} Hz", hz_label(v)),
        _ => trim_number(v),
    }
}

/// A knob's value in the six cells a ring's gap has.
fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_THRESHOLD | PARAM_RETURN => format!("{v:.0}dB"),
        PARAM_RANGE if v <= RANGE_SHUT_DB => "shut".into(),
        PARAM_RANGE => format!("{v:.0}dB"),
        PARAM_ATTACK | PARAM_HOLD | PARAM_RELEASE => milliseconds_short(v),
        PARAM_HIGH_PASS if v <= HIGH_PASS_OFF_HZ => "off".into(),
        PARAM_LOW_PASS if v >= LOW_PASS_OFF_HZ => "off".into(),
        PARAM_HIGH_PASS | PARAM_LOW_PASS => hz_label(v),
        _ => trim_number(v),
    }
}

/// The level the gate hears against its two lines, as a bar across the
/// area: the level lit (bright while open), the opening line `│` and the
/// closing one `┆`, and under it the reduction now. −80 to 0 dBFS.
/// Where the meter row puts a level of `db`, across `area` after its words.
fn column(area: Rect, db: f32) -> u16 {
    const LABEL_W: u16 = 7;
    let width = area.width.saturating_sub(LABEL_W).max(1);
    area.x + LABEL_W + (((db + 80.0) / 80.0).clamp(0.0, 1.0) * f32::from(width - 1)) as u16
}

/// The picture on the panel, the threshold's rule a handle a drag moves
/// across the meter's fixed scale, following the pointer.
pub(super) fn picture_held(buf: &mut Buffer, area: Rect, slot: &FxInstance, ink: Color, hits: &mut HitMap) {
    picture(buf, area, slot, ink);
    if area.width < 12 || area.height == 0 {
        return;
    }
    let x = column(area, at(&slot.params, PARAM_THRESHOLD));
    let handle = crate::ui::hit::Handle { across: Some(crate::ui::hit::Pull::follow(Control::Fx(PARAM_THRESHOLD))), up: None, wheel: None };
    crate::ui::hit::handles(hits, area, &[((x, area.y), handle)]);
}

pub(super) fn picture(buf: &mut Buffer, area: Rect, slot: &FxInstance, ink: Color) {
    use crate::ui::kit::{put_char, put_str};
    if area.width < 12 || area.height == 0 {
        return;
    }
    let params = &slot.params;
    let meter = slot.gr.as_ref();
    let level = meter.and_then(|m| m.input_db()).unwrap_or(-140.0);
    let open = meter.and_then(|m| m.position()).is_some_and(|p| p > 0.5);
    let label_w = 7u16;
    let column = |db: f32| column(area, db);
    put_str(buf, area.x, area.y, if open { "open  " } else { "shut  " }, if open { Style::default().fg(ink) } else { theme::dim() });
    let lit = column(level);
    for x in area.x + label_w..area.x + area.width {
        let on = level > -80.0 && x <= lit;
        let (ch, style) = if on { ('\u{2588}', Style::default().fg(if open { ink } else { theme::glow().meter_lo })) } else { ('\u{00b7}', theme::dim()) };
        put_char(buf, x, area.y, ch, style);
    }
    let threshold = at(params, PARAM_THRESHOLD);
    put_char(buf, column(threshold - at(params, PARAM_RETURN)), area.y, '\u{2506}', theme::amber());
    put_char(buf, column(threshold), area.y, '\u{2502}', theme::amber_bright());
    if area.height < 2 {
        return;
    }
    let (reduction, _) = meter.map_or((0.0, 0.0), |m| m.get());
    let words = if is_flipped(params) { "duck" } else { "gain" };
    put_str(buf, area.x, area.y + 1, words, theme::dim());
    let to = column(-80.0 - reduction.max(-80.0));
    for x in area.x + label_w..to.max(area.x + label_w) {
        put_char(buf, x, area.y + 1, '\u{2580}', Style::default().fg(theme::rec_active_val()));
    }
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    if panel::fits(area) {
        return panel::render(frame, area, nav, (slot, index), ink, hits);
    }
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(GATE_ROWS - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(nav, slot, cursor, index, true),
            count: GATE_ROWS,
            split_rows: 9,
            width: 20,
            name: &gate_row_name,
            value: &|row| value(nav, slot, params, row),
            live: &|row| gate_row_live(nav, row),
            alarm: &|row| row == GATE_ROW_LISTEN && gate_listening(slot),
            picture: Some(&|buf, r, hits| picture_held(buf, Rect { height: r.height.min(2), ..r }, slot, ink, hits)),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// The line that always survives: in the list, the threshold and the key
/// (the front panel says them elsewhere); then the row under the cursor in
/// full and its travel or what it is for.
fn readout(nav: &NavState, slot: &FxInstance, row: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let params = &slot.params;
    let mut spans = Vec::new();
    if summary {
        spans.extend([
            Span::styled(" gat ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(format!("\u{00b7} {} \u{00b7} ", value(nav, slot, params, PARAM_THRESHOLD)), theme::muted()),
        ]);
    }
    spans.push(Span::styled(format!("{} ", gate_row_name(row)), theme::muted()));
    spans.push(Span::styled(value(nav, slot, params, row), theme::normal().add_modifier(Modifier::BOLD)));
    if !gate_row_live(nav, row) {
        spans.push(Span::styled(format!("  \u{2014} {}", gate_why_not(nav)), theme::dim()));
    } else if row == GATE_ROW_KEY {
        spans.push(Span::styled("  \u{2014} the track that opens it \u{00b7} enter picks", theme::dim()));
    } else if row == GATE_ROW_LISTEN {
        spans.push(Span::styled("  \u{2014} enter hears the key through its filter", theme::dim()));
    } else if let Some(info) = natural_param(row).filter(|_| label(row, 0.0).is_none()) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}

/// The bottom bar on the gate's panel: on the key row the list Enter
/// opens; on listen, the switch.
pub(crate) fn gate_hints(nav: &NavState) -> Vec<(&'static str, &'static str)> {
    match nav.clip_view.fx.band {
        GATE_ROW_KEY if gate_row_live(nav, GATE_ROW_KEY) => vec![("enter", "pick"), ("hl", "step"), ("jk", "knob"), ("b", "byp"), ("esc", "back")],
        GATE_ROW_LISTEN => vec![("enter", "listen"), ("hl", "off/on"), ("jk", "knob"), ("b", "byp"), ("esc", "back")],
        _ => vec![("jk", "knob"), ("hl", "turn"), ("H/L", "stride"), ("enter", "hold"), ("~", "lfo"), ("b", "byp"), ("esc", "back")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::gate::default_natural_params;

    #[test]
    fn the_rows_read_what_they_mean() {
        let nav = NavState::new(Vec::new());
        let slot = FxInstance::new(crate::state::FxType::Gate, default_natural_params().to_vec());
        let p = &slot.params;
        assert_eq!(value(&nav, &slot, p, PARAM_SOUND), "drums");
        assert_eq!(value(&nav, &slot, p, PARAM_THRESHOLD), "-40.0 dB");
        assert_eq!(value(&nav, &slot, p, PARAM_RETURN), "3.0 dB \u{00b7} shuts at -43.0");
        assert_eq!(value(&nav, &slot, p, PARAM_RANGE), "shut");
        assert_eq!(value(&nav, &slot, p, PARAM_LOOKAHEAD), "off");
        assert_eq!(value(&nav, &slot, p, PARAM_HIGH_PASS), "off");
        assert_eq!(value(&nav, &slot, p, GATE_ROW_LISTEN), "off");
        assert_eq!(short(p, PARAM_ATTACK), "0.5ms");
        for row in 0..GATE_ROWS {
            assert!(gate_row_name(row).len() <= 6);
            assert!(short(p, row.min(PARAM_COUNT - 1)).chars().count() <= 6);
        }
    }
}
