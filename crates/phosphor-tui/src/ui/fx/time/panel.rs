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
//! What turns is a knob ring, the house's, as on the device faces and the
//! mixer; what switches is a word. The controls are numbered in the order
//! the eye reads the panel — each box's knobs, then its switches, box by box
//! from the left — so `j` and `k` walk it that way, and every ring and every
//! word is a control the mouse can click, drag and double-click as on any
//! panel.

use super::*;

use phosphor_dsp::fx::time_processor::{
    PARAM_DIVISION, PARAM_ROUTE, PARAM_SWEEP_B, PARAM_SYNC, PARAM_WAVE,
};
use ratatui::widgets::{Block, Borders};

use crate::ui::kit::knob::{knob, KnobSize, Ring};
use crate::ui::kit::{put_char, put_str};

/// One box of the panel: its knobs, then its switches.
pub(super) struct Section {
    pub(super) title: &'static str,
    pub(super) rings: &'static [usize],
    pub(super) switches: &'static [usize],
}

/// The boxes, left to right, as the unit's front panel groups its controls.
pub(super) const SECTIONS: [Section; 5] = [
    Section { title: "LINE A", rings: &[PARAM_DELAY_A, PARAM_DEPTH_A], switches: &[PARAM_PHASE_A] },
    Section { title: "LINE B", rings: &[PARAM_DELAY_B, PARAM_DEPTH_B], switches: &[PARAM_PHASE_B, PARAM_SWEEP_B] },
    Section { title: "SWEEP", rings: &[PARAM_RATE], switches: &[PARAM_WAVE, PARAM_SYNC, PARAM_DIVISION] },
    Section { title: "ROUTING", rings: &[PARAM_FEEDBACK, PARAM_BALANCE, PARAM_SPREAD], switches: &[PARAM_ROUTE] },
    Section { title: "OUTPUT", rings: &[PARAM_MIX, PARAM_INPUT_DB, PARAM_OUTPUT_DB], switches: &[] },
];

/// A ring's cells across, with the gap to the next.
const RING_W: u16 = 7;
/// The widest switch line: marker, name, value — `wave   ramp down`.
const SWITCH_W: u16 = 17;
/// A box's rows: border, ring, name, three lines of switches, border.
const BOX_H: u16 = 9;
/// The fewest rows the picture is drawn in.
const PICTURE_H: u16 = 5;
/// The title, the readout, the picture, the boxes and the hint.
const PANEL_H: u16 = 2 + PICTURE_H + BOX_H + 1;
/// The headroom meter's six lights, in dB against the stages' clip, as the
/// hardware's six LEDs: the last two warn, the last is the clip.
const HEADROOM_DB: [f32; 6] = [-24.0, -18.0, -12.0, -6.0, -3.0, 0.0];

fn box_width(section: &Section) -> u16 {
    (section.rings.len() as u16 * RING_W + 1).max(SWITCH_W) + 2
}

fn boxes_width() -> u16 {
    SECTIONS.iter().map(box_width).sum::<u16>() + SECTIONS.len() as u16 - 1
}

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect) -> bool {
    area.width >= boxes_width() && area.height >= PANEL_H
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

    // The boxes as one rack face, a few columns apart at most and centred
    // in the room there is, so a wide pane does not scatter them.
    let spare = area.width - boxes_width();
    let gap = (1 + spare / SECTIONS.len() as u16).min(3);
    let mut x = area.x + (spare - (gap - 1) * (SECTIONS.len() as u16 - 1)) / 2;
    let headroom = slot.gr.as_ref().and_then(|m| m.input_db());
    for section in &SECTIONS {
        let rect = Rect::new(x, boxes_y, box_width(section), BOX_H);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme::dim())
            .title(Span::styled(format!(" {} ", section.title), Style::default().fg(ink).add_modifier(Modifier::BOLD)));
        frame.render_widget(block, rect);
        let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
        draw_box(frame.buffer_mut(), inner, section, Look { nav, params, slot: index, cursor, focused, ink }, hits);
        if section.switches.is_empty() {
            headroom_meter(frame.buffer_mut(), Rect { y: inner.y + 4, height: 1, ..inner }, headroom);
        }
        x += rect.width + gap;
    }

    let hint = if view.locked {
        "  held \u{00b7} h/l turns \u{00b7} H/L strides \u{00b7} esc lets go"
    } else {
        "  j/k picks \u{00b7} h/l turns \u{00b7} H/L strides \u{00b7} enter holds \u{00b7} click or drag any knob"
    };
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y: boxes_y + BOX_H, height: 1, ..area });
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

/// What every box draws its controls by.
#[derive(Clone, Copy)]
struct Look<'a> {
    nav: &'a NavState,
    params: &'a [f32],
    slot: usize,
    cursor: usize,
    focused: bool,
    ink: Color,
}

/// One box's insides: its rings with their names under them, then its
/// switches a line each.
fn draw_box(buf: &mut Buffer, inner: Rect, section: &Section, look: Look<'_>, hits: &mut HitMap) {
    let Look { nav, params, slot, cursor, focused, ink } = look;
    for (i, &control) in section.rings.iter().enumerate() {
        let x = inner.x + 1 + i as u16 * RING_W;
        let here = cursor == control;
        let live = uses(params, control);
        let lit = if !live {
            theme::glow().knob_unlit
        } else if alarming(params, control) {
            theme::rec_active_val()
        } else if here && focused {
            theme::glow().knob_lit
        } else {
            ink
        };
        let info = natural_param(control);
        let (value, _) = info.map_or((0.0, false), |p| natural_position(at(params, control), p.min, p.max));
        let text = short(params, control);
        knob(buf, x, inner.y, &Ring { value, bipolar: control == PARAM_BALANCE, lit, text: &text, size: KnobSize::Small, swing: None });
        let name = short_name(control);
        let name_x = x + (6u16.saturating_sub(name.len() as u16)) / 2;
        let style = if here && focused { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::muted() };
        put_str(buf, name_x, inner.y + 3, name, style);
        if here {
            put_char(buf, x.saturating_sub(1), inner.y + 3, '\u{25B8}', style);
        }
        hits.add(Rect::new(x, inner.y, RING_W - 1, 4).intersection(inner), Target::Control(Control::Fx(control)));
    }
    for (row, &control) in section.switches.iter().enumerate() {
        let y = inner.y + 4 + row as u16;
        let here = cursor == control;
        let name = row_name(nav, slot, control, short_name(control), here);
        let x = put_str(buf, inner.x, y, &name, if here && focused { theme::amber_bright() } else { theme::dim() });
        let style = cell_style(here, nav.clip_view.fx.locked, uses(params, control), focused);
        put_str(buf, x, y, &value(params, control), style);
        hits.add(Rect::new(inner.x, y, inner.width, 1).intersection(inner), Target::Control(Control::Fx(control)));
    }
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
        assert!(boxes_width() <= 112, "the boxes need {} columns", boxes_width());
    }
}
