//! The time processor's front panel: laid out like the rack unit it
//! follows.
//!
//! ```text
//!  TIME PROCESSOR 1   ◂ CHORUS ▸                                  slot 1
//!  readout: the control under the cursor, in full
//!  ┄┄┄┄┄┄┄┄┄ the two lines on a time axis, sweeps and live dots ┄┄┄┄┄┄┄┄┄
//!  ┌ LINE A ──────┐ ┌ LINE B ──────┐ ┌ SWEEP ───────┐ ┌ ROUTING ─────────┐ ┌ OUTPUT ──────────┐
//!  │ (()) (())    │ │ (()) (())    │ │ (())         │ │ (()) (()) (())   │ │ (()) (()) (())   │
//!  │ delay depth  │ │ delay depth  │ │ rate         │ │ feedbk bal spread│ │ mix  input output│
//!  │ phase normal │ │ phase normal │ │ wave triangle│ │ route parallel   │ │ head ▮▮▮▯▯▯      │
//!  └──────────────┘ └ sweep invert ┘ └ sync / div ──┘ └──────────────────┘ └──────────────────┘
//! ```
//!
//! The boxes are the house's rack face (`fx::rack`); what is here is which
//! control goes where, the title, and the headroom lights in the output box.

use super::super::rack::{self, Face, Look, Section};
use super::*;

use phosphor_dsp::fx::time_processor::{
    PARAM_DIVISION, PARAM_ROUTE, PARAM_SWEEP_B, PARAM_SYNC, PARAM_WAVE,
};

use crate::ui::kit::{put_char, put_str};

/// The boxes, left to right, as the unit's front panel groups its controls.
pub(super) const SECTIONS: [Section; 5] = [
    Section { title: "LINE A", rings: &[PARAM_DELAY_A, PARAM_DEPTH_A], switches: &[PARAM_PHASE_A] },
    Section { title: "LINE B", rings: &[PARAM_DELAY_B, PARAM_DEPTH_B], switches: &[PARAM_PHASE_B, PARAM_SWEEP_B] },
    Section { title: "SWEEP", rings: &[PARAM_RATE], switches: &[PARAM_WAVE, PARAM_SYNC, PARAM_DIVISION] },
    Section { title: "ROUTING", rings: &[PARAM_FEEDBACK, PARAM_BALANCE, PARAM_SPREAD], switches: &[PARAM_ROUTE] },
    Section { title: "OUTPUT", rings: &[PARAM_MIX, PARAM_INPUT_DB, PARAM_OUTPUT_DB], switches: &[] },
];

/// The fewest rows the picture is drawn in.
const PICTURE_H: u16 = 5;
/// The title, the readout, the picture, the boxes and the hint.
const PANEL_H: u16 = 2 + PICTURE_H + rack::BOX_H + 1;
/// The headroom meter's six lights, in dB against the stages' clip, as the
/// hardware's six LEDs: the last two warn, the last is the clip.
const HEADROOM_DB: [f32; 6] = [-24.0, -18.0, -12.0, -6.0, -3.0, 0.0];

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect) -> bool {
    area.width >= rack::boxes_width(&SECTIONS) && area.height >= PANEL_H
}

/// A control's name under its ring or before its switch: the box says
/// which line, so the name need not.
fn short_name(control: usize) -> &'static str {
    match control {
        PARAM_DELAY_A | PARAM_DELAY_B => "delay",
        PARAM_DEPTH_A | PARAM_DEPTH_B => "depth",
        PARAM_PHASE_A | PARAM_PHASE_B => "phase",
        PARAM_SWEEP_B => "sweep",
        other => natural_param(other).map_or("", |p| p.name),
    }
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(PARAM_COUNT - 1);
    let focused = panel_focused(nav);

    title(frame.buffer_mut(), Rect { height: 1, ..area }, params, (index, cursor == PARAM_SOUND && focused), ink, hits);
    let readout_line = fit_line(readout(params, cursor, index), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });

    // Everything kept together from the top, the picture only as tall as
    // it needs, so a tall pane leaves its room below rather than a gap
    // between the lines and their knobs.
    let picture = Rect { y: area.y + 2, height: PICTURE_H, ..area };
    super::picture(frame.buffer_mut(), picture, slot, ink);
    let boxes_y = picture.bottom();

    let face = Face {
        name: &short_name,
        short: &|control| short(params, control),
        value: &|control| value(params, control),
        live: &|control| uses(params, control),
        alarm: &|control| alarming(params, control),
        bipolar: &|control| control == PARAM_BALANCE,
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    let insides = rack::draw_rack(frame, area, boxes_y, &SECTIONS, &face, Look { nav, slot: index, cursor, focused, ink }, hits);
    let headroom = slot.gr.as_ref().and_then(|m| m.input_db());
    for (section, inner) in SECTIONS.iter().zip(insides) {
        if section.switches.is_empty() {
            headroom_meter(frame.buffer_mut(), Rect { y: inner.y + 4, height: 1, ..inner }, headroom);
        }
    }
    let hint = rack::hint(view.locked);
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y: boxes_y + rack::BOX_H, height: 1, ..area });
}

/// The unit's name, and the sound in large type between the arrows that
/// say `h`/`l` steps it.
fn title(buf: &mut Buffer, area: Rect, params: &[f32], (slot, here): (usize, bool), ink: Color, hits: &mut HitMap) {
    let x = put_str(buf, area.x, area.y, " TIME PROCESSOR 1 ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
    let name = label(PARAM_SOUND, at(params, PARAM_SOUND)).unwrap_or("").to_uppercase();
    let style = if here { theme::amber_bright() } else { theme::bright() }.add_modifier(Modifier::BOLD);
    let start = x + 2;
    let end = put_str(buf, start, area.y, &format!("\u{25C2} {name} \u{25B8}"), style);
    hits.add(Rect::new(start, area.y, end - start, 1).intersection(area), Target::Control(Control::Fx(PARAM_SOUND)));
    if !matches_sound(params) {
        put_str(buf, end + 1, area.y, "\u{00b7}edited", theme::dim());
    }
    let tag = format!("slot {} ", slot + 1);
    put_str(buf, area.right().saturating_sub(tag.len() as u16), area.y, &tag, theme::dim());
}

/// The six headroom lights after the input: how hard the input drives the
/// stages, the meter's own colours, the last light the clip.
fn headroom_meter(buf: &mut Buffer, area: Rect, level_db: Option<f32>) {
    let x = put_str(buf, area.x + 1, area.y, "head ", theme::dim());
    let glow = theme::glow();
    for (i, &threshold) in HEADROOM_DB.iter().enumerate() {
        let on = level_db.is_some_and(|db| db >= threshold);
        let colour = match i {
            5 => glow.clip,
            4 => glow.meter_hot,
            3 => glow.meter_mid,
            _ => glow.meter_lo,
        };
        let (ch, style) = if on { ('\u{2588}', Style::default().fg(colour)) } else { ('\u{00b7}', theme::dim()) };
        put_char(buf, x + i as u16, area.y, ch, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every control but the sound is on the panel once, in the reading
    /// order the keys walk: each box's knobs, then its switches.
    #[test]
    fn the_panel_reads_in_the_order_the_keys_walk() {
        let order: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(order, (1..PARAM_COUNT).collect::<Vec<_>>());
        assert!(rack::boxes_width(&SECTIONS) <= 112, "the boxes need {} columns", rack::boxes_width(&SECTIONS));
    }
}
