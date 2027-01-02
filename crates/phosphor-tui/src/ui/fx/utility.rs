//! UI rendering: the utility's panel, and its picture — where the two
//! channels sit and how wide the image is.
//!
//! A front panel of three boxes — the gain, the stereo image, the phase —
//! where there is room, the house column of knobs where there is not. No
//! sound row: there is nothing to recall but the wire it starts as.
//!
//! ```text
//!  UTILITY                                                            slot 3
//!  readout: the control under the cursor, in full
//!  L ██████████████  0.0 dB     R ██████████████  0.0 dB
//!  image ◂━━━━━━━━━━━━━━●━━━━━━━━━━━━━━▸ 100% · mono under 120 Hz
//!  ┌ GAIN ───────────┐ ┌ STEREO ─────────┐ ┌ PHASE ──────────┐
//!  │ (())  (())      │ │ (())  (())      │ │                 │
//!  │ gain  pan       │ │ width bass      │ │                 │
//!  │ law    balance  │ │ mono   off      │ │ inv l  normal   │
//!  │                 │ │ chans  stereo   │ │ inv r  normal   │
//!  │                 │ │                 │ │ dc     off      │
//!  └─────────────────┘ └─────────────────┘ └─────────────────┘
//! ```

use super::rack::{self, Face, Look, Section};
use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::utility::{
    is_on, label, law_of, natural_param, pan_gains, uses, PARAM_BASS_HZ, PARAM_BASS_MONO, PARAM_CHANNELS, PARAM_COUNT,
    PARAM_DC, PARAM_GAIN, PARAM_INVERT_LEFT, PARAM_INVERT_RIGHT, PARAM_LAW, PARAM_PAN, PARAM_WIDTH,
};

use crate::ui::kit::{put_char, put_str};

/// The boxes, left to right, each box's knobs then its switches.
const SECTIONS: [Section; 3] = [
    Section { title: "GAIN", rings: &[PARAM_GAIN, PARAM_PAN], switches: &[PARAM_LAW] },
    Section { title: "STEREO", rings: &[PARAM_WIDTH, PARAM_BASS_HZ], switches: &[PARAM_BASS_MONO, PARAM_CHANNELS] },
    Section { title: "PHASE", rings: &[], switches: &[PARAM_INVERT_LEFT, PARAM_INVERT_RIGHT, PARAM_DC] },
];

/// The picture's rows.
const PICTURE_H: u16 = 2;
/// The title, the readout, the picture, the boxes and the hint.
const PANEL_H: u16 = 2 + PICTURE_H + rack::BOX_H + 1;

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// What a row is called.
pub(crate) fn utility_row_name(row: usize) -> &'static str {
    natural_param(row).map_or("", |p| p.name)
}

/// Why a greyed row will not turn.
pub(crate) fn utility_why_not() -> &'static str {
    "bass is bass mono's corner \u{2014} mono on to use it"
}

/// Each channel's gain in dB, the pan's law and the gain together.
fn channel_db(params: &[f32]) -> (f64, f64) {
    let (l, r) = pan_gains(f64::from(at(params, PARAM_PAN)) / 100.0, law_of(params));
    let gain = f64::from(at(params, PARAM_GAIN));
    let db = |g: f64| if g <= 0.0 { f64::NEG_INFINITY } else { 20.0 * g.log10() + gain };
    (db(l), db(r))
}

/// One row, in the unit a person reads it in.
pub(crate) fn value(params: &[f32], row: usize) -> String {
    let v = at(params, row);
    if let Some(word) = label(row, v) {
        return word.to_string();
    }
    match row {
        PARAM_GAIN => format!("{v:+.1} dB"),
        PARAM_PAN if v == 0.0 => "centre".into(),
        PARAM_PAN if v < 0.0 => format!("{:.0}% left", -v),
        PARAM_PAN => format!("{v:.0}% right"),
        PARAM_WIDTH if v == 0.0 => "0% \u{00b7} mono".into(),
        PARAM_WIDTH => format!("{v:.0}%"),
        PARAM_BASS_HZ => format!("{} Hz", hz_label(v)),
        _ => trim_number(v),
    }
}

/// A knob's value in the six cells a ring's gap has.
fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_GAIN => format!("{v:+.1}"),
        PARAM_PAN if v == 0.0 => "C".into(),
        PARAM_PAN if v < 0.0 => format!("L{:.0}", -v),
        PARAM_PAN => format!("R{v:.0}"),
        PARAM_BASS_HZ => hz_label(v),
        _ => format!("{v:.0}%"),
    }
}

/// Where the two channels sit and how wide the image is: each channel's
/// gain as a bar (0 dB two thirds along, +12 at the end), then the image's
/// width about its centre. Answers the image's row — the span drawn and
/// the cell of its right edge — where a hand takes hold of the width.
pub(super) fn picture(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color) -> Option<(Rect, (u16, u16))> {
    if area.width < 24 || area.height == 0 {
        return None;
    }
    let (l, r) = channel_db(params);
    let half = (area.width - 2) / 2;
    for (side, (name, db)) in [("L", l), ("R", r)].into_iter().enumerate() {
        let x0 = area.x + side as u16 * (half + 2);
        let x = put_str(buf, x0, area.y, name, theme::dim()) + 1;
        let words = if db.is_finite() { format!(" {db:+.1}") } else { " -inf".into() };
        let bar = half.saturating_sub(2 + words.len() as u16);
        let lit = if db.is_finite() { (((db + 48.0) / 60.0).clamp(0.0, 1.0) * f64::from(bar)) as u16 } else { 0 };
        for i in 0..bar {
            let (ch, style) = if i < lit { ('\u{2588}', Style::default().fg(ink)) } else { ('\u{00b7}', theme::dim()) };
            put_char(buf, x + i, area.y, ch, style);
        }
        put_str(buf, x + bar, area.y, &words, theme::muted());
    }
    if area.height < 2 {
        return None;
    }
    let width = f64::from(at(params, PARAM_WIDTH)) / 200.0;
    let x = put_str(buf, area.x, area.y + 1, "image ", theme::dim());
    let span = area.right().saturating_sub(x + 24);
    let centre = x + span / 2;
    let reach = (width * f64::from(span / 2)) as u16;
    for i in x..x + span {
        let inside = i + reach >= centre && i <= centre + reach;
        let (ch, style) = if i == centre { ('\u{25CF}', Style::default().fg(ink)) } else if inside { ('\u{2501}', Style::default().fg(ink)) } else { ('\u{00b7}', theme::dim()) };
        put_char(buf, i, area.y + 1, ch, style);
    }
    let mono = if is_on(params, PARAM_BASS_MONO) { format!(" \u{00b7} mono < {}", hz_label(at(params, PARAM_BASS_HZ))) } else { String::new() };
    put_str(buf, x + span + 1, area.y + 1, &format!("{:.0}%{mono}", width * 200.0), theme::muted());
    Some((Rect::new(x, area.y + 1, span, 1), ((centre + reach).min(x + span.saturating_sub(1)), area.y + 1)))
}

/// The picture on the panel, the image's bar a handle for the width: its
/// right edge follows the pointer along the bar's fixed scale; held
/// anywhere else on the bar, a cell is a key's step, so a press left of
/// the centre never throws the image to mono.
fn picture_held(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color, hits: &mut HitMap) {
    use crate::ui::hit::{Handle, Pull};
    let Some((span, edge)) = picture(buf, area, params, ink) else { return };
    let width = Control::Fx(PARAM_WIDTH);
    hits.add(span, Target::Handle(Handle { across: Some(Pull::step(width)), up: None, wheel: None }));
    crate::ui::hit::handles(hits, span, &[(edge, Handle { across: Some(Pull::follow(width)), up: None, wheel: None })]);
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(PARAM_COUNT - 1);
    if area.width >= rack::boxes_width(&SECTIONS) && area.height >= PANEL_H {
        return panel(frame, area, nav, (slot, index), ink, hits);
    }
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(params, cursor, index, true),
            count: PARAM_COUNT,
            split_rows: 8,
            width: 18,
            name: &utility_row_name,
            value: &|row| value(params, row),
            live: &|row| uses(params, row),
            alarm: &|_| false,
            picture: Some(&|buf, r, hits| picture_held(buf, Rect { height: r.height.min(PICTURE_H), ..r }, params, ink, hits)),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

fn panel(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(PARAM_COUNT - 1);
    let focused = panel_focused(nav);
    let buf = frame.buffer_mut();
    put_str(buf, area.x, area.y, " UTILITY ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
    let tag = format!("slot {} ", index + 1);
    put_str(buf, area.right().saturating_sub(tag.len() as u16), area.y, &tag, theme::dim());
    let readout_line = fit_line(readout(params, cursor, index, false), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });
    let width = rack::boxes_width(&SECTIONS).min(area.width);
    let image = Rect::new(area.x + (area.width - width) / 2, area.y + 2, width, PICTURE_H);
    picture_held(frame.buffer_mut(), image, params, ink, hits);
    let boxes_y = image.bottom();
    let face = Face {
        name: &utility_row_name,
        short: &|control| short(params, control),
        value: &|row| value(params, row),
        live: &|row| uses(params, row),
        alarm: &|_| false,
        bipolar: &|control| matches!(control, PARAM_GAIN | PARAM_PAN),
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    rack::draw_rack(frame, area, boxes_y, &SECTIONS, &face, Look { nav, slot: index, cursor, focused, ink }, hits);
    let hint = rack::hint(view.locked);
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y: boxes_y + rack::BOX_H, height: 1, ..area });
}

/// The line that always survives: in the list, the gain and the width;
/// then the row under the cursor in full and its travel, or why it rests.
fn readout(params: &[f32], row: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let mut spans = Vec::new();
    if summary {
        spans.extend([
            Span::styled(" utl ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(format!("\u{00b7} {} {} \u{00b7} ", value(params, PARAM_GAIN), value(params, PARAM_WIDTH)), theme::muted()),
        ]);
    }
    spans.push(Span::styled(format!("{} ", utility_row_name(row)), theme::muted()));
    spans.push(Span::styled(value(params, row), theme::normal().add_modifier(Modifier::BOLD)));
    if !uses(params, row) {
        spans.push(Span::styled(format!("  \u{2014} {}", utility_why_not()), theme::dim()));
    } else if let Some(info) = natural_param(row).filter(|_| label(row, 0.0).is_none()) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::utility::default_natural_params;

    #[test]
    fn the_rows_read_what_they_mean() {
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&p, PARAM_GAIN), "+0.0 dB");
        assert_eq!(value(&p, PARAM_PAN), "centre");
        assert_eq!(value(&p, PARAM_LAW), "balance");
        assert_eq!(value(&p, PARAM_WIDTH), "100%");
        assert_eq!(value(&p, PARAM_CHANNELS), "stereo");
        assert_eq!(value(&p, PARAM_INVERT_LEFT), "normal");
        assert!(!uses(&p, PARAM_BASS_HZ));
        p[PARAM_PAN] = -30.0;
        p[PARAM_WIDTH] = 0.0;
        assert_eq!(value(&p, PARAM_PAN), "30% left");
        assert_eq!(short(&p, PARAM_PAN), "L30");
        assert_eq!(value(&p, PARAM_WIDTH), "0% \u{00b7} mono");
        let order: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(order, (0..PARAM_COUNT).collect::<Vec<_>>(), "the panel and the keys disagree on order");
    }
}
