//! UI rendering: the filter's panel, and its picture — the response curve
//! at the corner where the LFO and the envelope have it now, so a sweep is
//! seen as it is heard.
//!
//! Where there is room the panel is a front panel ([`panel`]): the sound's
//! name across the top, the curve, and the controls in boxes — the filter,
//! the LFO, the envelope, the output. Where there is not, it is the house
//! column of knobs. Both read every control the same way.
//!
//! One row is not a parameter: the key the envelope follows. With none it
//! follows the track itself; with one — the kick — it opens on that.
//! Enter on it opens the list of tracks, as the compressor's source row
//! does.

mod panel;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use crate::ui::hit::{Handle, Pull};
use crate::ui::kit::pictures::signal::Behind;
use phosphor_app::sidechain::KeyAt;
use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::filter::{
    kind_of, label, matches_sound, natural_param, response_db, uses, PARAM_ATTACK, PARAM_COUNT, PARAM_CUTOFF,
    PARAM_DIVISION, PARAM_DRIVE, PARAM_ENV_AMOUNT, PARAM_LFO_AMOUNT, PARAM_MIX, PARAM_OUTPUT, PARAM_PHASE,
    PARAM_RATE, PARAM_RELEASE, PARAM_RESONANCE, PARAM_SOUND, PARAM_SYNC, PARAM_TYPE, PARAM_WAVE,
};

/// The row that picks the key the envelope follows.
pub(crate) const FILTER_ROW_KEY: usize = PARAM_COUNT;

/// How many rows the panel has: the controls and the key.
pub(crate) const FILTER_ROWS: usize = PARAM_COUNT + 1;

/// The order the rows are drawn and walked in: the front panel's reading
/// order — the sound in the title, then each box's knobs before its
/// switches, box by box from the left, the key last in the envelope's box.
const FILTER_ORDER: [usize; FILTER_ROWS] = [
    PARAM_SOUND,
    PARAM_CUTOFF,
    PARAM_RESONANCE,
    PARAM_DRIVE,
    PARAM_TYPE,
    PARAM_LFO_AMOUNT,
    PARAM_RATE,
    PARAM_PHASE,
    PARAM_WAVE,
    PARAM_SYNC,
    PARAM_DIVISION,
    PARAM_ENV_AMOUNT,
    PARAM_ATTACK,
    PARAM_RELEASE,
    FILTER_ROW_KEY,
    PARAM_MIX,
    PARAM_OUTPUT,
];

/// The panel's rows in the order they are drawn and walked.
pub(crate) const FILTER_LIST_ORDER: ListOrder<'static> = ListOrder { rows: &FILTER_ORDER, section: None };

/// The resonance past which the filter rings on its own.
const RINGS_AT: f32 = 93.0;

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// What a row is called.
pub(crate) fn filter_row_name(row: usize) -> &'static str {
    match row {
        FILTER_ROW_KEY => "key",
        _ => natural_param(row).map_or("", |p| p.name),
    }
}

/// Whether a row does anything here: the controls by the filter's rule,
/// the key row where a track can be named.
pub(crate) fn filter_row_live(nav: &NavState, params: &[f32], row: usize) -> bool {
    match row {
        FILTER_ROW_KEY => !nav.chain_borrowed() && nav.current_track().is_some_and(phosphor_app::sidechain::keys),
        _ => uses(params, row),
    }
}

/// Why a greyed row will not turn, said the way the delay says it.
pub(crate) fn filter_why_not(nav: &NavState, row: usize) -> &'static str {
    match row {
        PARAM_RATE => "rate rests while the lfo follows the tempo \u{2014} sync off to free it",
        PARAM_DIVISION => "div is the synced rate \u{2014} sync on to use it",
        _ if nav.loop_fx().is_some() => "a loop has no other track to key it",
        _ if nav.layer_rack().is_some() => "a layer has no other track to key it",
        _ => "a bus can't be keyed \u{2014} put it on a track",
    }
}

/// The key the envelope follows, as its row reads it.
fn key_words(nav: &NavState) -> String {
    match KeyAt::panel(nav).map(|at| phosphor_app::sidechain::label(nav, at)) {
        Some(label) if label != "off" => label,
        Some(_) => "this track \u{00b7} enter picks".into(),
        None => "this loop".into(),
    }
}

/// Where the corner is now, from the meter its effect publishes to — the
/// knob's own place when nothing has played yet.
fn live_cutoff(slot: &FxInstance) -> f64 {
    slot.gr
        .as_ref()
        .and_then(|meter| meter.position())
        .map_or_else(|| f64::from(at(&slot.params, PARAM_CUTOFF)), phosphor_app::fx::filter::cutoff_at)
}

/// The picture, at any size: a chain tile's one row or a panel's curve.
/// Answers where its corner's handle is, on a labelled one.
pub(super) fn picture(buf: &mut Buffer, area: Rect, slot: &FxInstance, sample_rate: u32, ink: Color, behind: Option<Behind<'_>>) -> Option<(u16, u16)> {
    let params = &slot.params;
    let (kind, res) = (kind_of(params), f64::from(at(params, PARAM_RESONANCE)) / 100.0);
    let corner = live_cutoff(slot);
    let rate = 2.0 * f64::from(sample_rate.max(8_000));
    crate::ui::kit::pictures::filter(buf, area, (corner, &|hz| response_db(kind, corner, res, hz, rate)), ink, false, behind)
}

/// The picture on the panel, its corner a handle: across the cutoff, up the
/// resonance, a step a cell each — the corner rides the LFO and the
/// envelope, so it is no fixed mark to follow.
pub(super) fn picture_held(buf: &mut Buffer, area: Rect, slot: &FxInstance, sample_rate: u32, ink: Color, behind: Option<Behind<'_>>, hits: &mut HitMap) {
    if let Some(corner) = picture(buf, area, slot, sample_rate, ink, behind) {
        let handle = Handle {
            across: Some(Pull::step(Control::Fx(PARAM_CUTOFF))),
            up: Some(Pull::step(Control::Fx(PARAM_RESONANCE))),
            wheel: None,
        };
        let rows = area.y..area.bottom().saturating_sub(1);
        crate::ui::hit::handles(hits, area, &crate::ui::hit::along_rule(corner, rows, handle));
    }
}

/// Whether a ring should light up in the warning colour: a resonance that
/// rings on its own.
fn alarming(params: &[f32], control: usize) -> bool {
    control == PARAM_RESONANCE && at(params, PARAM_RESONANCE) >= RINGS_AT
}

/// One row, in the unit a person reads it in.
pub(crate) fn value(nav: &NavState, params: &[f32], row: usize) -> String {
    if row == FILTER_ROW_KEY {
        return key_words(nav);
    }
    let v = at(params, row);
    if let Some(word) = label(row, v) {
        return if row == PARAM_SOUND && !matches_sound(params) { format!("{word} \u{00b7}edited") } else { word.to_string() };
    }
    match row {
        PARAM_CUTOFF => format!("{} Hz", hz_label(v)),
        PARAM_RESONANCE if v >= RINGS_AT => format!("{v:.0}% \u{00b7} rings"),
        PARAM_DRIVE if v == 0.0 => "off".into(),
        PARAM_DRIVE | PARAM_OUTPUT => format!("{v:+.1} dB"),
        PARAM_LFO_AMOUNT if v == 0.0 => "off".into(),
        PARAM_LFO_AMOUNT => format!("{v:.2} oct"),
        PARAM_ENV_AMOUNT if v == 0.0 => "off".into(),
        PARAM_ENV_AMOUNT => format!("{v:+.2} oct"),
        PARAM_RATE if v < 1.0 => format!("{v:.2} Hz \u{00b7} {:.1} s", 1.0 / v),
        PARAM_RATE => format!("{v:.2} Hz"),
        PARAM_PHASE if v == 0.0 => "0\u{b0} \u{00b7} mono".into(),
        PARAM_PHASE => format!("{v:.0}\u{b0}"),
        PARAM_ATTACK | PARAM_RELEASE => milliseconds(v),
        PARAM_MIX if v >= 100.0 => "100% \u{00b7} wet only".into(),
        _ => format!("{v:.0}%"),
    }
}

/// A knob's value in the six cells a ring's gap has.
fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_CUTOFF => hz_label(v),
        PARAM_DRIVE | PARAM_OUTPUT => format!("{v:+.1}"),
        PARAM_LFO_AMOUNT | PARAM_ENV_AMOUNT if v == 0.0 => "off".into(),
        PARAM_LFO_AMOUNT => format!("{v:.1}oct"),
        PARAM_ENV_AMOUNT => format!("{v:+.1}"),
        PARAM_RATE if v < 10.0 => format!("{v:.2}Hz"),
        PARAM_RATE => format!("{v:.1}Hz"),
        PARAM_PHASE => format!("{v:.0}\u{b0}"),
        PARAM_ATTACK | PARAM_RELEASE => milliseconds_short(v),
        _ => format!("{v:.0}%"),
    }
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    if panel::fits(area) {
        return panel::render(frame, area, nav, (slot, index), ink, hits);
    }
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(FILTER_ROWS - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(nav, params, cursor, index, true),
            count: FILTER_ROWS,
            split_rows: 10,
            width: 20,
            name: &filter_row_name,
            value: &|row| value(nav, params, row),
            live: &|row| filter_row_live(nav, params, row),
            alarm: &|row| alarming(params, row),
            picture: Some(&|buf, r, hits| picture_held(buf, r, slot, nav.sample_rate, ink, super::signal::behind(nav, index), hits)),
            meter: None,
            order: FILTER_LIST_ORDER,
        },
        hits,
    );
}

/// The line that always survives: in the list, the type and the corner
/// (the front panel's title and curve say them); then the row under the
/// cursor in full, and its travel or why it is greyed.
fn readout(nav: &NavState, params: &[f32], row: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let mut spans = Vec::new();
    if summary {
        spans.extend([
            Span::styled(" flt ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(
                format!("\u{00b7} {} {} \u{00b7} ", value(nav, params, PARAM_TYPE), value(nav, params, PARAM_CUTOFF)),
                theme::muted(),
            ),
        ]);
    }
    spans.push(Span::styled(format!("{} ", filter_row_name(row)), theme::muted()));
    spans.push(Span::styled(value(nav, params, row), theme::normal().add_modifier(Modifier::BOLD)));
    if !filter_row_live(nav, params, row) {
        spans.push(Span::styled(format!("  \u{2014} {}", filter_why_not(nav, row)), theme::dim()));
    } else if row == FILTER_ROW_KEY {
        spans.push(Span::styled("  \u{2014} the track the envelope follows \u{00b7} enter picks", theme::dim()));
    } else if let Some(info) = natural_param(row).filter(|_| label(row, 0.0).is_none()) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}

/// The bottom bar on the filter's panel: on the key row, the list Enter
/// opens.
pub(crate) fn filter_hints(nav: &NavState) -> Vec<(&'static str, &'static str)> {
    let live = nav.clip_view.fx.slot.and_then(|s| nav.fx_chain_here().get(s)).is_some_and(|fx| filter_row_live(nav, &fx.params, FILTER_ROW_KEY));
    if nav.clip_view.fx.band == FILTER_ROW_KEY && live {
        return vec![("enter", "pick"), ("hl", "step"), ("jk", "knob"), ("b", "byp"), ("esc", "back")];
    }
    vec![("jk", "knob"), ("hl", "turn"), ("H/L", "stride"), ("enter", "hold"), ("~", "lfo"), ("b", "byp"), ("esc", "back")]
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::filter::default_natural_params;

    /// Every row is walked once, the key last among the envelope's.
    #[test]
    fn every_row_is_walked_once() {
        let mut seen = FILTER_ORDER.to_vec();
        seen.sort_unstable();
        assert_eq!(seen, (0..FILTER_ROWS).collect::<Vec<_>>());
    }

    /// The readings a player sees, and the warning that only shows when it
    /// means something.
    #[test]
    fn the_rows_read_what_they_mean() {
        let nav = NavState::new(Vec::new());
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&nav, &p, PARAM_SOUND), "open");
        assert_eq!(value(&nav, &p, PARAM_TYPE), "lp 24");
        assert_eq!(value(&nav, &p, PARAM_CUTOFF), "20k Hz");
        assert_eq!(value(&nav, &p, PARAM_LFO_AMOUNT), "off");
        assert_eq!(value(&nav, &p, PARAM_DIVISION), "1/4");
        assert_eq!(short(&p, PARAM_ATTACK), "5.0ms");
        p[PARAM_CUTOFF] = 1_250.0;
        p[PARAM_RESONANCE] = 96.0;
        assert_eq!(value(&nav, &p, PARAM_CUTOFF), "1.2k Hz");
        assert_eq!(value(&nav, &p, PARAM_RESONANCE), "96% \u{00b7} rings");
        assert!(alarming(&p, PARAM_RESONANCE));
        assert_eq!(value(&nav, &p, PARAM_SOUND), "open \u{00b7}edited");
        p[PARAM_ENV_AMOUNT] = -2.5;
        assert_eq!(short(&p, PARAM_ENV_AMOUNT), "-2.5");
        for row in 0..FILTER_ROWS {
            assert!(filter_row_name(row).len() <= 6, "{}", filter_row_name(row));
            assert!(short(&p, row).chars().count() <= 6, "{}", short(&p, row));
        }
    }
}
