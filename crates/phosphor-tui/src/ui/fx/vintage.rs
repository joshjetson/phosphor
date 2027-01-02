//! UI rendering: the vintage sampler's panel, and its small picture in the
//! chain list — the converter path's frequency response.
//!
//! A column of knobs, drawn by the same function as the reverb's, the
//! delay's and the tape's. What is its own is the readout: every knob says
//! what it means as well as where it sits — the bandwidth names the clock it
//! sets, the filter its corner (or `open`, once it is past the band), the
//! brilliance its lift at the top of the band, the hiss its level or `off`.

use super::{hz_label, render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::vintage_sampler::{
    brilliance_db, clock_hz, filter_hz, filter_is_open, hiss_dbfs, natural_param, PARAM_BANDWIDTH_HZ,
    PARAM_BRILLIANCE, PARAM_COUNT, PARAM_FILTER, PARAM_HISS_DBFS, PARAM_INPUT_DB, PARAM_MIX,
    PARAM_MONO, PARAM_OUTPUT_DB, response_db,
};

/// Where the brilliance readout reads the shelf: near the top of the band,
/// where its lift is most of what you hear.
const BRILLIANCE_READ_HZ: f64 = 16_000.0;

/// The converter path's response, from the same curves the sound follows:
/// the steep fall at the bandwidth, the filter knob's corner below it and
/// the brilliance tilt, marked at whichever corner is lower.
pub(super) fn picture(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color) {
    let corner = f64::from(at(params, PARAM_BANDWIDTH_HZ)).min(filter_hz(f64::from(at(params, PARAM_FILTER))));
    crate::ui::kit::pictures::filter(buf, area, (corner, &|hz| response_db(params, hz)), ink, false, None);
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
            readout: readout(params, cursor, index),
            count: PARAM_COUNT,
            split_rows: 8,
            width: 19,
            name: &|control| natural_param(control).map_or("", |p| p.name),
            value: &|control| value(params, control),
            // The filter greys while it reads `open`: past the band it does
            // nothing audible, and it still turns, back into the band.
            live: &|control| {
                control != PARAM_FILTER
                    || !filter_is_open(
                        f64::from(at(params, PARAM_FILTER)),
                        f64::from(at(params, PARAM_BANDWIDTH_HZ)),
                    )
            },
            alarm: &|_| false,
            picture: None,
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// Kilohertz to one decimal, dropped when it is whole: `25k`, `18.8k`.
fn khz(hz: f64) -> String {
    let k = hz / 1000.0;
    if (k - k.round()).abs() < 0.05 {
        format!("{k:.0}k")
    } else {
        format!("{k:.1}k")
    }
}

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// One control, in the unit a person reads it in, and what it means.
pub(super) fn value(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    let bandwidth = f64::from(at(params, PARAM_BANDWIDTH_HZ));
    match control {
        PARAM_INPUT_DB | PARAM_OUTPUT_DB => format!("{v:+.1} dB"),
        PARAM_BANDWIDTH_HZ => {
            format!("{:.1}k \u{00b7} {} clock", f64::from(v) / 1000.0, khz(clock_hz(f64::from(v))))
        }
        PARAM_FILTER if filter_is_open(f64::from(v), bandwidth) => format!("{v:.0} \u{00b7} open"),
        PARAM_FILTER => format!("{v:.0} \u{00b7} {}", hz_label(filter_hz(f64::from(v)) as f32)),
        PARAM_BRILLIANCE if v == 0.0 => "0 \u{00b7} flat".to_string(),
        PARAM_BRILLIANCE => format!(
            "{v:+.0} \u{00b7} {:+.1} dB {}",
            brilliance_db(f64::from(v), BRILLIANCE_READ_HZ),
            khz(BRILLIANCE_READ_HZ)
        ),
        PARAM_HISS_DBFS => hiss_dbfs(v).map_or_else(|| "off".to_string(), |db| format!("{db:.0} dBFS")),
        PARAM_MONO => if v >= 0.5 { "on" } else { "off" }.to_string(),
        PARAM_MIX => format!("{v:.0}%"),
        _ => trim_number(v),
    }
}

/// The line that always survives: what the machine is doing, and the knob
/// under the cursor in full, with its travel.
fn readout(params: &[f32], control: usize, slot_index: usize) -> Line<'static> {
    let clock = clock_hz(f64::from(at(params, PARAM_BANDWIDTH_HZ)));
    let mut spans = vec![
        Span::styled(" vs1 ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
        Span::styled(format!("\u{00b7} 12-bit \u{00b7} {} clock ", khz(clock)), theme::muted()),
    ];
    let Some(info) = natural_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("\u{00b7} {} ", info.name), theme::muted()));
    spans.push(Span::styled(value(params, control), theme::normal().add_modifier(Modifier::BOLD)));
    let travel = match control {
        PARAM_MONO => None,
        PARAM_HISS_DBFS => Some(format!("off .. {}", trim_number(info.max))),
        _ => Some(format!("{} .. {}", trim_number(info.min), trim_number(info.max))),
    };
    if let Some(travel) = travel {
        spans.push(Span::styled(format!("  ({travel})"), theme::dim()));
    }
    Line::from(spans)
}
