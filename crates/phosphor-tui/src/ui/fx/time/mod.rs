//! UI rendering: the time processor's panel, and its picture — the two
//! lines on a time axis, each sweep drawn as far as it reaches, with the
//! hardware's limit lights and a live dot where each line is now.
//!
//! Where there is room the panel is a front panel ([`panel`]): the sound's
//! name across the top, the picture, and the unit's sections side by side
//! in boxes — line A, line B, the sweep, the routing, the output — with
//! knob rings for what turns and words for what switches. Where there is
//! not, it is the house column of knobs. Both read every control the same
//! way: the delays the clock they set, the depths the range they sweep (in
//! the warning colour when the sweep is held at an end), the feedback the
//! loop's polarity and when it sings, the `sound` row whether the controls
//! are still the sound it names.

mod panel;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::time_processor::{
    is_on, label, matches_sound, natural_param, route_of, sweep_ms, swept_ms, uses, Route, PARAM_BALANCE,
    PARAM_COUNT, PARAM_DELAY_A, PARAM_DELAY_B, PARAM_DEPTH_A, PARAM_DEPTH_B, PARAM_FEEDBACK, PARAM_INPUT_DB,
    PARAM_MIX, PARAM_OUTPUT_DB, PARAM_PHASE_A, PARAM_PHASE_B, PARAM_RATE, PARAM_SOUND, PARAM_SPREAD,
};

use crate::ui::kit::pictures::sweeps::{sweeps, Sweep};

/// Stages in a line's queue, over two: the chips' own clock, which the
/// readout names, runs at half the rate the multiplexed pair samples at.
const CLOCK_STAGES: f64 = 1024.0;

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// Why a greyed row will not turn, said the way the delay says it.
pub(crate) fn time_why_not(control: usize) -> &'static str {
    match control {
        PARAM_RATE => "rate rests while the sweep follows the tempo \u{2014} sync off to free it",
        _ => "div is the synced rate \u{2014} sync on to use it",
    }
}

/// The two lines' sweeps, for the picture, with each line's place now when
/// the effect has said where its sweep is.
fn lines(params: &[f32], phase: Option<f32>) -> [Sweep; 2] {
    [(0, PARAM_DELAY_A), (1, PARAM_DELAY_B)].map(|(line, knob)| {
        let (lo, hi, low, high) = sweep_ms(params, line);
        let now = phase.map(|p| f64::from(swept_ms(params, line, f64::from(p))));
        Sweep { lo: f64::from(lo), hi: f64::from(hi), at: f64::from(at(params, knob)), limits: (low, high), now }
    })
}

/// Where the slot's sweep is, 0..1, from the meter its effect publishes to.
fn phase_of(slot: &FxInstance) -> Option<f32> {
    slot.gr.as_ref().and_then(|meter| meter.position())
}

/// The picture, at any size: a chain tile's one row or a panel's column.
pub(super) fn picture(buf: &mut Buffer, area: Rect, slot: &FxInstance, ink: Color) {
    sweeps(buf, area, &lines(&slot.params, phase_of(slot)), ink);
}

/// The picture on the panel, each line's letter a handle: across its
/// delay, following the pointer along the axis's fixed scale; up its
/// sweep's depth, a step a row.
pub(super) fn picture_held(buf: &mut Buffer, area: Rect, slot: &FxInstance, ink: Color, hits: &mut HitMap) {
    use crate::ui::hit::{Handle, Pull};
    let Some(letters) = sweeps(buf, area, &lines(&slot.params, phase_of(slot)), ink) else { return };
    let handle = |delay, depth| Handle { across: Some(Pull::follow(Control::Fx(delay))), up: Some(Pull::step(Control::Fx(depth))), wheel: None };
    let held = [(letters[0], handle(PARAM_DELAY_A, PARAM_DEPTH_A)), (letters[1], handle(PARAM_DELAY_B, PARAM_DEPTH_B))];
    crate::ui::hit::handles(hits, area, &held);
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
            readout: readout(params, cursor, index),
            count: PARAM_COUNT,
            split_rows: 10,
            width: 19,
            name: &|control| natural_param(control).map_or("", |p| p.name),
            value: &|control| value(params, control),
            live: &|control| uses(params, control),
            alarm: &|control| alarming(params, control),
            picture: Some(&|buf, r, hits| picture_held(buf, r, slot, ink, hits)),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// The sweep of line `line` is held against an end of the range.
fn held(params: &[f32], line: usize) -> bool {
    let (_, _, low, high) = sweep_ms(params, line);
    low || high
}

fn alarming(params: &[f32], control: usize) -> bool {
    match control {
        PARAM_FEEDBACK => at(params, PARAM_FEEDBACK) > 100.0,
        PARAM_DEPTH_A => held(params, 0),
        PARAM_DEPTH_B => held(params, 1),
        _ => false,
    }
}

/// A delay the way a person reads it: two places under 2 ms, one above.
fn ms(value: f32) -> String {
    if value < 2.0 { format!("{value:.2} ms") } else { format!("{value:.1} ms") }
}

/// The loop's polarity as the phase switches set it, in the words a
/// flanger is described in: both lines upright, both inverted, or one each
/// way.
fn polarity(params: &[f32]) -> &'static str {
    match (is_on(params, PARAM_PHASE_A), is_on(params, PARAM_PHASE_B)) {
        (false, false) => "pos flange",
        (true, true) => "neg flange",
        _ => "mixed",
    }
}

/// One control, in the unit a person reads it in, and what it means.
pub(super) fn value(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    if let Some(word) = label(control, v) {
        return if control == PARAM_SOUND && !matches_sound(params) { format!("{word} \u{00b7}edited") } else { word.to_string() };
    }
    match control {
        PARAM_DELAY_A | PARAM_DELAY_B => format!("{} \u{00b7} {:.0}k clk", ms(v), CLOCK_STAGES / f64::from(v)),
        PARAM_DEPTH_A | PARAM_DEPTH_B => {
            let (lo, hi, _, _) = sweep_ms(params, usize::from(control == PARAM_DEPTH_B));
            if v == 0.0 { "0% \u{00b7} still".into() } else { format!("{v:.0}% \u{00b7} {lo:.1}\u{2013}{hi:.1}") }
        }
        PARAM_RATE if v < 1.0 => format!("{v:.2} Hz \u{00b7} {:.1} s", 1.0 / v),
        PARAM_RATE => format!("{v:.2} Hz"),
        PARAM_FEEDBACK if v > 100.0 => format!("{v:.0}% \u{00b7} sings"),
        PARAM_FEEDBACK if v == 0.0 => "0%".into(),
        PARAM_FEEDBACK => format!("{v:.0}% \u{00b7} {}", polarity(params)),
        PARAM_BALANCE if v == 0.0 => "centre".into(),
        PARAM_BALANCE if v < 0.0 => format!("A {:.0}%", -v),
        PARAM_BALANCE => format!("B {v:.0}%"),
        PARAM_MIX if v >= 100.0 => "100% \u{00b7} wet only".into(),
        PARAM_SPREAD | PARAM_MIX => format!("{v:.0}%"),
        PARAM_INPUT_DB | PARAM_OUTPUT_DB => format!("{v:+.1} dB"),
        _ => trim_number(v),
    }
}

/// A knob's value in the six cells a ring's gap has: the number, and the
/// unit where it fits.
fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_DELAY_A | PARAM_DELAY_B if v < 2.0 => format!("{v:.2}ms"),
        PARAM_DELAY_A | PARAM_DELAY_B => format!("{v:.1}ms"),
        PARAM_RATE if v < 10.0 => format!("{v:.2}Hz"),
        PARAM_RATE => format!("{v:.1}Hz"),
        PARAM_BALANCE if v == 0.0 => "C".into(),
        PARAM_BALANCE if v < 0.0 => format!("A{:.0}", -v),
        PARAM_BALANCE => format!("B{v:.0}"),
        PARAM_INPUT_DB | PARAM_OUTPUT_DB => format!("{v:+.1}"),
        _ => format!("{v:.0}%"),
    }
}

/// What the two lines are doing to each other, when it is worth a word:
/// two identical lines in antiphase cancel to silence, which reads as a
/// broken effect unless the panel says so; a near pair is the through-zero
/// flange.
fn cancelling(params: &[f32]) -> Option<(&'static str, bool)> {
    let antiphase = is_on(params, PARAM_PHASE_A) != is_on(params, PARAM_PHASE_B);
    let centred = at(params, PARAM_SPREAD) == 0.0 && at(params, PARAM_BALANCE) == 0.0 && at(params, PARAM_MIX) >= 100.0;
    if !(antiphase && centred) || route_of(params) == Route::Series {
        return None;
    }
    let same = at(params, PARAM_DELAY_A) == at(params, PARAM_DELAY_B);
    let still = at(params, PARAM_DEPTH_A) == 0.0 && at(params, PARAM_DEPTH_B) == 0.0;
    Some(if same && still { ("A and B cancel \u{2014} move a delay", true) } else { ("thru-zero", false) })
}

/// The line that always survives: the two lines, the route, the knob under
/// the cursor in full, and its travel.
fn readout(params: &[f32], control: usize, slot_index: usize) -> Line<'static> {
    let route = match route_of(params) {
        Route::Series => format!("A+B {}", ms(at(params, PARAM_DELAY_A) + at(params, PARAM_DELAY_B))),
        _ => format!("A {:.1} B {:.1} ms", at(params, PARAM_DELAY_A), at(params, PARAM_DELAY_B)),
    };
    let mut spans = vec![
        Span::styled(" tp1 ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
        Span::styled(format!("\u{00b7} {route} "), theme::muted()),
    ];
    if let Some((words, alarm)) = cancelling(params) {
        spans.push(Span::styled(format!("\u{00b7} {words} "), if alarm { super::alarm_style() } else { theme::amber() }));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use super::panel::SECTIONS;
    use phosphor_dsp::fx::time_processor::{default_natural_params, PARAM_SYNC};

    /// The readings a player sees on the factory setting, and the warnings
    /// that only show when they mean something.
    #[test]
    fn the_rows_read_what_they_mean() {
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&p, PARAM_SOUND), "chorus");
        assert_eq!(value(&p, PARAM_DELAY_A), "7.0 ms \u{00b7} 146k clk");
        assert_eq!(value(&p, PARAM_DEPTH_A), "15% \u{00b7} 3.3\u{2013}10.7");
        assert_eq!(value(&p, PARAM_BALANCE), "centre");
        p[PARAM_DEPTH_A] = 16.0;
        assert_eq!(value(&p, PARAM_SOUND), "chorus \u{00b7}edited");
        p[PARAM_FEEDBACK] = 60.0;
        assert_eq!(value(&p, PARAM_FEEDBACK), "60% \u{00b7} pos flange");
        p[PARAM_PHASE_A] = 1.0;
        p[PARAM_PHASE_B] = 1.0;
        assert_eq!(value(&p, PARAM_FEEDBACK), "60% \u{00b7} neg flange");
        p[PARAM_FEEDBACK] = 105.0;
        assert!(alarming(&p, PARAM_FEEDBACK));
        assert_eq!(short(&p, PARAM_DELAY_A), "7.0ms");
        assert!(SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches)).count() == PARAM_COUNT - 1, "a control is off the panel");
        p[PARAM_DELAY_A] = 1.0;
        p[PARAM_DEPTH_A] = 50.0;
        assert!(alarming(&p, PARAM_DEPTH_A), "a sweep held at the bottom lights up");
        assert_eq!(value(&p, PARAM_DELAY_A), "1.00 ms \u{00b7} 1024k clk");
        p[PARAM_MIX] = 100.0;
        assert_eq!(value(&p, PARAM_MIX), "100% \u{00b7} wet only");
        assert_eq!(cancelling(&p), None);
        // Two identical still lines in antiphase, in the middle: silence,
        // and the panel says why.
        let mut q = default_natural_params().to_vec();
        q[PARAM_DELAY_B] = q[PARAM_DELAY_A];
        q[PARAM_DEPTH_A] = 0.0;
        q[PARAM_DEPTH_B] = 0.0;
        q[PARAM_PHASE_B] = 1.0;
        q[PARAM_SPREAD] = 0.0;
        q[PARAM_MIX] = 100.0;
        assert_eq!(cancelling(&q).map(|c| c.1), Some(true));
        q[PARAM_DEPTH_B] = 10.0;
        assert_eq!(cancelling(&q), Some(("thru-zero", false)));
        q[PARAM_SYNC] = 1.0;
        assert!(!uses(&q, PARAM_RATE));
    }
}
