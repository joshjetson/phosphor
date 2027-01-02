//! The delay's panel and face.
//!
//! Its picture is its repeats: a bar at each multiple of the delay time,
//! each the feedback quieter than the last, alternating sides when it
//! ping-pongs. That is the delay's whole shape in time and needs nothing it
//! does not already declare. The filters' colour is left out: a comb whose
//! teeth are half a hertz apart is not a picture anyone reads.
//!
//! Three controls are conditional and all three grey out rather than
//! disappearing: `div` and `time` are the two halves of one clock and only
//! one is live, `heads` belongs to the tape transport, `wander` to the
//! bucket brigade's clock. A control that vanished when a mode changed would
//! make the list jump under the cursor; a control that greys stays put.

use super::*;

use phosphor_dsp::fx::delay::{
    natural_param as delay_param, synced_seconds, uses as delay_uses, Routing, HEAD_LABELS, SYNC_LABELS,
    PARAM_COUNT as DELAY_PARAMS, PARAM_DIVISION, PARAM_FEEDBACK, PARAM_FREEZE, PARAM_HEADS,
    PARAM_HIGH_CUT_HZ as DELAY_HIGH_CUT, PARAM_LOW_CUT_HZ as DELAY_LOW_CUT, PARAM_MODE, PARAM_OFFSET,
    PARAM_ROUTING, PARAM_SYNC, PARAM_TIME_MODE, PARAM_TIME_MS,
};

use crate::ui::hit::{Handle, Pull};
use crate::ui::kit::pictures::fx::taps;

/// The delay time in force, in seconds, and whether the sync law had to fold
/// it to fit the line.
pub(crate) fn delay_resolved(params: &[f32], bpm: f64) -> (f64, u32) {
    if params.get(PARAM_SYNC).copied().unwrap_or(1.0) >= 0.5 {
        let division = params.get(PARAM_DIVISION).copied().unwrap_or(0.0).round().max(0.0) as usize;
        synced_seconds(division, bpm)
    } else {
        (f64::from(params.get(PARAM_TIME_MS).copied().unwrap_or(0.0)) / 1000.0, 0)
    }
}

/// A delay time, in the unit that reads best at that length.
fn ms_label(seconds: f64) -> String {
    let ms = seconds * 1000.0;
    if ms >= 1000.0 {
        format!("{:.2} s", seconds)
    } else if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{ms:.1} ms")
    }
}

/// One control, in the unit a person reads it in.
pub(crate) fn delay_value(params: &[f32], control: usize, bpm: f64) -> String {
    let value = params.get(control).copied().unwrap_or(0.0);
    let index = value.round().max(0.0) as usize;
    match control {
        PARAM_MODE => phosphor_dsp::fx::delay::Mode::from_index(index).label().to_string(),
        PARAM_ROUTING => Routing::from_index(index).label().to_string(),
        PARAM_SYNC | PARAM_FREEZE => if value >= 0.5 { "on" } else { "off" }.to_string(),
        // **The clamp is announced.** A whole note at 40 BPM is six seconds
        // and the line is five, so it ships as three — and a player who is not
        // told hears the grid break for no reason they can see.
        PARAM_DIVISION => {
            let label = SYNC_LABELS[index.min(SYNC_LABELS.len() - 1)];
            let (seconds, halvings) = synced_seconds(index, bpm);
            if halvings > 0 {
                format!("{label} \u{2192} {} clamped", ms_label(seconds))
            } else {
                format!("{label}  {}", ms_label(seconds))
            }
        }
        PARAM_TIME_MS => ms_label(f64::from(value) / 1000.0),
        PARAM_TIME_MODE => phosphor_dsp::fx::delay::TimeMode::from_index(index).label().to_string(),
        // The derived repeat count is worth more on a panel than any taper
        // cleverness. Past unity there is no count, and the word for that is
        // the honest one.
        PARAM_FEEDBACK => match phosphor_dsp::fx::delay::repeats_to_silence(value) {
            Some(repeats) => format!("{value:.0}%  ~{repeats:.0} rpts"),
            None if value <= 0.0 => "0%  no repeat".to_string(),
            None => format!("{value:.0}%  sings"),
        },
        DELAY_LOW_CUT | DELAY_HIGH_CUT => format!("{} Hz", hz_label(value)),
        PARAM_OFFSET => format!("{value:+.0}%"),
        PARAM_HEADS => HEAD_LABELS[index.min(HEAD_LABELS.len() - 1)].to_string(),
        _ => format!("{value:.0}%"),
    }
}

/// The line that always survives: what the control under the cursor is, in
/// full, with its travel — and what the delay is doing overall.
fn delay_readout(params: &[f32], control: usize, slot_index: usize, bpm: f64) -> Line<'static> {
    let mode = phosphor_dsp::fx::delay::mode_of(params);
    let routing = phosphor_dsp::fx::delay::routing_of(params);
    let (seconds, halvings) = delay_resolved(params, bpm);
    let mut spans = vec![
        Span::styled(" dly ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
        Span::styled(format!("\u{00b7} {} {} \u{00b7} {} ", mode.label(), routing.label(), ms_label(seconds)), theme::muted()),
    ];
    if halvings > 0 {
        spans.push(Span::styled("(clamped) ", alarm_style()));
    }
    let Some(info) = delay_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("\u{00b7} {} ", info.name), theme::muted()));
    spans.push(Span::styled(delay_value(params, control, bpm), theme::normal().add_modifier(Modifier::BOLD)));
    if delay_uses(params, control) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    } else {
        // Greyed on the list and refused by the keys, said once more here in
        // words rather than left as a cell that will not move.
        spans.push(Span::styled(format!("  \u{2014} {}", delay_why_not(params, control)), theme::dim()));
    }
    Line::from(spans)
}

/// Why a greyed control is greyed, in the words a player would use.
pub(crate) fn delay_why_not(params: &[f32], control: usize) -> String {
    let mode = phosphor_dsp::fx::delay::mode_of(params);
    match control {
        PARAM_DIVISION => "the clock is free-running".to_string(),
        PARAM_TIME_MS => "the clock is following the tempo".to_string(),
        PARAM_HEADS => format!("only the tape has three heads, not the {}", mode.label()),
        _ => format!("only the bbd has a clock to drift, not the {}", mode.label()),
    }
}

/// Feedback past unity is drawn in the warning colour: the loop is bounded
/// there by construction, but it is also singing, and a knob that is
/// singing should look like one.
fn sings(params: &[f32], control: usize) -> bool {
    control == PARAM_FEEDBACK && params.get(control).copied().unwrap_or(0.0) > 100.0
}

/// The repeats, from the time in force and the feedback, across four of
/// them or two seconds, whichever is longer.
pub(super) fn picture(buf: &mut Buffer, area: Rect, params: &[f32], bpm: f64, ink: Color) {
    let (seconds, _) = delay_resolved(params, bpm);
    let feedback = f64::from(params.get(PARAM_FEEDBACK).copied().unwrap_or(0.0)) / 100.0;
    let ping_pong = phosphor_dsp::fx::delay::routing_of(params) == Routing::PingPong;
    taps(buf, area, seconds, feedback, ping_pong, (seconds * 8.0).max(2.0), ink);
}

/// The repeats on the panel and the face, the first repeat's top a handle:
/// across its time — the division while it follows the tempo — and up the
/// feedback, a step a cell each, since the picture's span grows with the
/// time.
fn picture_held(buf: &mut Buffer, area: Rect, params: &[f32], bpm: f64, ink: Color, hits: &mut HitMap) {
    picture(buf, area, params, bpm, ink);
    let (seconds, _) = delay_resolved(params, bpm);
    if area.width < 4 || area.height < 1 || seconds <= 0.0 {
        return;
    }
    // Where `taps` puts the first bar: two dots a cell across.
    let dots = f64::from(area.width) * 2.0 - 1.0;
    let x = area.x + ((seconds / (seconds * 8.0).max(2.0) * dots).round() as u16) / 2;
    let synced = params.get(PARAM_SYNC).copied().unwrap_or(1.0) >= 0.5;
    let time = Control::Fx(if synced { PARAM_DIVISION } else { PARAM_TIME_MS });
    let handle = Handle { across: Some(Pull::step(time)), up: Some(Pull::step(Control::Fx(PARAM_FEEDBACK))), wheel: None };
    crate::ui::hit::handles(hits, area, &[((x, area.y), handle)]);
}

/// The delay's sixteen controls as a column of knobs, the repeats beside.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let bpm = f64::from(nav.tempo_bpm);
    let cursor = nav.clip_view.fx.band.min(DELAY_PARAMS - 1);
    let repeats = |buf: &mut Buffer, r: Rect, hits: &mut HitMap| picture_held(buf, r, params, bpm, ink, hits);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: delay_readout(params, cursor, index, bpm),
            count: DELAY_PARAMS,
            split_rows: 10,
            width: 15,
            name: &|control| delay_param(control).map_or("", |p| p.name),
            value: &|control| delay_value(params, control, bpm),
            live: &|control| delay_uses(params, control),
            alarm: &|control| sings(params, control),
            picture: Some(&repeats),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// The delay's face: the repeats, and its sixteen knobs on two pages.
pub(super) fn render_face(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let bpm = f64::from(nav.tempo_bpm);
    let (seconds, _) = delay_resolved(params, bpm);
    let repeats = |buf: &mut Buffer, r: Rect, hits: &mut HitMap| picture_held(buf, r, params, bpm, ink, hits);
    render_list_face(
        frame,
        area,
        nav,
        ink,
        ListFace {
            title: format!(
                "Delay \u{00B7} {} \u{00B7} {}{}",
                phosphor_dsp::fx::delay::mode_of(params).label(),
                ms_label(seconds),
                if slot.bypass { " \u{00B7} bypassed" } else { "" }
            ),
            pages: &["TIME", "TONE"],
            count: DELAY_PARAMS,
            name: &|control| delay_param(control).map_or("", |p| p.name),
            value: &|control| delay_value(params, control, bpm),
            live: &|control| delay_uses(params, control),
            position: &|control| {
                delay_param(control).map_or((0.0, false), |p| natural_position(params.get(control).copied().unwrap_or(0.0), p.min, p.max))
            },
            picture: &repeats,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}
