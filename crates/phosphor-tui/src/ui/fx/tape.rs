//! The tape's panel: its twelve controls as a column of knobs, and its small
//! picture in the chain list.
//!
//! What a tape machine does to a signal is a *transfer curve* whose
//! interesting part is a hysteresis loop — two-valued, so it is not a
//! function of the input and cannot be drawn as one on a line — plus a
//! wobble that is a tenth of a percent deep. The chain list's picture is
//! that loop, traced by the medium's own solver and drawn as a loop. The
//! panel is the numbers, and the numbers are the ones the effect derives
//! rather than the ones the knobs hold: `wow` reads the deviation it is
//! asking for, `bump` reads the frequency the speed puts it at, `azimth`
//! reads the corner it is taking the top off at, and `mkauto` reads the gain
//! it has decided on.
//!
//! One control greys: the output trim is the automatic makeup's manual
//! alternative and is inert while the automatic is on. Turning it anyway
//! takes the makeup back rather than refusing the key, which is the
//! compressor's idiom and the same control.

use super::*;

use phosphor_dsp::fx::tape::{
    auto_makeup_db, azimuth_hz, bump_hz, flutter_percent, hiss_dbfs, loss_hz, natural_param as tape_param,
    uses as tape_uses, wow_percent, PARAM_AUTO_MAKEUP as TAPE_AUTO_MAKEUP, PARAM_AZIMUTH_DEG as TAPE_AZIMUTH,
    PARAM_BUMP_DB as TAPE_BUMP_DB, PARAM_COUNT as TAPE_PARAMS, PARAM_FLUTTER as TAPE_FLUTTER,
    PARAM_HISS as TAPE_HISS, PARAM_SPEED as TAPE_SPEED, PARAM_TRIM_DB as TAPE_TRIM, PARAM_WOW as TAPE_WOW,
    PARAM_BIAS as TAPE_BIAS, PARAM_DRIVE as TAPE_DRIVE, PARAM_SAT as TAPE_SAT,
};

/// Points round the loop: enough for a chain tile's dots.
const LOOP_POINTS: usize = 96;

/// The controls that shape the loop: the medium's three and the gain after
/// it. Nothing else moves the picture.
const LOOP_SHAPERS: [usize; 5] = [TAPE_DRIVE, TAPE_SAT, TAPE_BIAS, TAPE_TRIM, TAPE_AUTO_MAKEUP];

/// The settings a traced loop was traced at, exactly.
type LoopKey = [u32; LOOP_SHAPERS.len()];

/// A traced loop beside the settings it was traced at.
type Traced = (LoopKey, Vec<(f64, f64)>);

thread_local! {
    /// The loops traced lately, one per tape on screen at most. A trace is
    /// two thousand solver steps — about 0.4 ms measured in a release build,
    /// far too much to repeat every frame for a picture that only changes
    /// when a knob does — so each is kept until a knob moves it.
    static TRACED: std::cell::RefCell<Vec<Traced>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The loop the medium traces at these settings, full scale.
pub(super) fn picture(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color) {
    let key = LOOP_SHAPERS.map(|control| params.get(control).copied().unwrap_or(0.0).to_bits());
    TRACED.with_borrow_mut(|traced| {
        let at = match traced.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None => {
                if traced.len() >= phosphor_core::fx::MAX_FX_SLOTS {
                    traced.remove(0);
                }
                traced.push((key, phosphor_dsp::fx::tape::transfer_loop(params, LOOP_POINTS)));
                traced.len() - 1
            }
        };
        crate::ui::kit::pictures::fx::hysteresis_loop(buf, area, &traced[at].1, ink);
    });
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, hits: &mut HitMap) {
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(TAPE_PARAMS - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: tape_readout(params, cursor, index),
            count: TAPE_PARAMS,
            split_rows: 9,
            width: 17,
            name: &|control| tape_param(control).map_or("", |p| p.name),
            value: &|control| tape_value(params, control),
            live: &|control| tape_uses(params, control),
            alarm: &|_| false,
            picture: None,
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// A speed deviation, in the decimals it needs and no more: 0.10% reads as
/// two, 0.013% as three.
fn deviation_label(percent: f64) -> String {
    if percent >= 0.1 {
        format!("{percent:.2}%")
    } else {
        format!("{percent:.3}%")
    }
}

/// One control, in the unit a person reads it in — and, where there is one,
/// the number it *means* next to the number it holds.
pub(crate) fn tape_value(params: &[f32], control: usize) -> String {
    let value = params.get(control).copied().unwrap_or(0.0);
    let speed = phosphor_dsp::fx::tape::speed_of(params);
    match control {
        TAPE_SPEED => speed.label().to_string(),
        // The deviation, because "wow 50%" means nothing and "0.10%" is the
        // number every specification sheet in the field is written in.
        TAPE_WOW => format!("{value:.0}%  {}", deviation_label(wow_percent(value))),
        TAPE_FLUTTER => format!("{value:.0}%  {}", deviation_label(flutter_percent(value))),
        // The centre comes from the speed, so the row says where the bump is
        // rather than making a player derive it.
        TAPE_BUMP_DB => {
            if value <= 0.0 {
                "off".to_string()
            } else {
                format!("{value:+.1} dB {} Hz", hz_label(bump_hz(speed) as f32))
            }
        }
        TAPE_AZIMUTH => {
            if value <= 0.0 {
                "true".to_string()
            } else {
                format!("{value:.2}\u{b0} {} Hz", hz_label(azimuth_hz(value, speed) as f32))
            }
        }
        TAPE_HISS => match hiss_dbfs(value) {
            None => "off".to_string(),
            Some(db) => format!("{value:.0}%  {db:.0} dBFS"),
        },
        TAPE_TRIM => format!("{value:+.1} dB"),
        // The gain it has settled on, because a switch that says "on" is a
        // switch that has not told you what it did.
        TAPE_AUTO_MAKEUP => {
            if value >= 0.5 {
                format!("auto {:+.1} dB", auto_makeup_db(params))
            } else {
                "manual".to_string()
            }
        }
        _ => format!("{value:.0}%"),
    }
}

/// The line that always survives: what the machine is doing overall, and what
/// the control under the cursor is, in full, with its travel.
fn tape_readout(params: &[f32], control: usize, slot_index: usize) -> Line<'static> {
    let speed = phosphor_dsp::fx::tape::speed_of(params);
    let mut spans = vec![
        Span::styled(" tap ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
        Span::styled(
            format!(
                "\u{00b7} {} \u{00b7} bump {} Hz \u{00b7} top {} Hz ",
                speed.label(),
                hz_label(bump_hz(speed) as f32),
                hz_label(loss_hz(speed) as f32)
            ),
            theme::muted(),
        ),
    ];
    let Some(info) = tape_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("\u{00b7} {} ", info.name), theme::muted()));
    spans.push(Span::styled(tape_value(params, control), theme::normal().add_modifier(Modifier::BOLD)));
    if control == TAPE_AUTO_MAKEUP {
        // **What "level-matched" means, said where a player will read it.**
        // The makeup is the reciprocal of the medium's small-signal gain
        // with a lineup constant on top, and the constant is measured on
        // programme material: a tone at the same peak has a third of the
        // crest factor, drives the medium far harder, and comes back
        // quieter. Music matches; a sine does not, and that is not a fault.
        spans.push(Span::styled("  \u{2014} matched on programme, not on a tone", theme::dim()));
    } else if tape_uses(params, control) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    } else {
        // Greyed on the list and said once more here in words. Turning it
        // anyway is not refused — it takes the makeup back.
        spans.push(Span::styled(format!("  \u{2014} {}", tape_why_not(control)), theme::dim()));
    }
    Line::from(spans)
}

/// Why a greyed control is greyed, in the words a player would use.
pub(crate) fn tape_why_not(control: usize) -> String {
    match control {
        TAPE_TRIM => "the makeup is automatic \u{00b7} turning this takes it back".to_string(),
        _ => "not on this machine".to_string(),
    }
}
