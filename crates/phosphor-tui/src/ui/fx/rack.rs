//! A rack face: an effect's controls in boxes side by side, as a hardware
//! unit groups them — knob rings for what turns, words for what switches.
//!
//! Shared by the effects drawn as front panels (the time processor, the
//! pitch shifter): each says which controls go in which box and how each
//! reads, and this draws the boxes, the rings, the switches, the cursor and
//! the click targets the same way for all of them. The controls are
//! numbered in the order the eye reads the face — each box's knobs, then
//! its switches, box by box from the left — so `j` and `k` walk it that
//! way, and every ring and every word is a control the mouse can click,
//! drag and double-click as on any panel.

use super::*;

use ratatui::widgets::{Block, Borders};

use crate::ui::kit::knob::{knob, KnobSize, Ring};
use crate::ui::kit::pictures::smooth::{panel, FRAME_MARKS};
use crate::ui::kit::{put_char, put_str};

/// One box of a face: its knobs, then its switches.
pub(super) struct Section {
    pub(super) title: &'static str,
    pub(super) rings: &'static [usize],
    pub(super) switches: &'static [usize],
}

/// A ring's cells across, with the gap to the next.
pub(super) const RING_W: u16 = 7;
/// The widest switch line: marker, name, value — `wave   ramp down`.
pub(super) const SWITCH_W: u16 = 17;
/// A box's rows: border, ring, name, three lines of switches, border.
pub(super) const BOX_H: u16 = 9;

pub(super) fn box_width(section: &Section) -> u16 {
    (section.rings.len() as u16 * RING_W + 1).max(SWITCH_W) + 2
}

pub(super) fn boxes_width(sections: &[Section]) -> u16 {
    sections.iter().map(box_width).sum::<u16>() + sections.len().saturating_sub(1) as u16
}

/// How a face reads its controls: everything a box asks of the effect.
pub(super) struct Face<'a> {
    /// A control's name under its ring or before its switch.
    pub(super) name: &'a dyn Fn(usize) -> &'static str,
    /// A ring's value in the six cells its gap has.
    pub(super) short: &'a dyn Fn(usize) -> String,
    /// A switch's value, in words.
    pub(super) value: &'a dyn Fn(usize) -> String,
    /// Whether a control does anything at these settings.
    pub(super) live: &'a dyn Fn(usize) -> bool,
    /// Whether a ring should light up in the warning colour.
    pub(super) alarm: &'a dyn Fn(usize) -> bool,
    /// Whether a ring's travel is centred on zero.
    pub(super) bipolar: &'a dyn Fn(usize) -> bool,
    /// A control's travel and where it sits on it: least, most, now.
    pub(super) travel: &'a dyn Fn(usize) -> Option<(f32, f32, f32)>,
}

/// Where a face is drawn and what has the cursor.
#[derive(Clone, Copy)]
pub(super) struct Look<'a> {
    pub(super) nav: &'a NavState,
    pub(super) slot: usize,
    pub(super) cursor: usize,
    pub(super) focused: bool,
    pub(super) ink: Color,
}

/// The boxes as one rack face along the row at `y` of `area`, a few
/// columns apart at most and centred in the room there is, so a wide pane
/// does not scatter them. Answers each box's inside, for what an effect
/// draws in a box's spare room.
pub(super) fn draw_rack(frame: &mut Frame, area: Rect, y: u16, sections: &[Section], face: &Face<'_>, look: Look<'_>, hits: &mut HitMap) -> Vec<Rect> {
    let spare = area.width.saturating_sub(boxes_width(sections));
    let count = sections.len() as u16;
    let gap = (1 + spare / count.max(1)).min(3);
    let mut x = area.x + (spare - (gap - 1) * count.saturating_sub(1)) / 2;
    let mut insides = Vec::with_capacity(sections.len());
    for section in sections {
        let rect = Rect::new(x, y, box_width(section), BOX_H);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme::dim())
            .title(Span::styled(format!(" {} ", section.title), Style::default().fg(look.ink).add_modifier(Modifier::BOLD)));
        frame.render_widget(block, rect);
        let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
        draw_box(frame.buffer_mut(), inner, section, face, look, hits);
        // In a window, the box as a panel under its knobs. The title sits
        // a column in from the corner, as the block draws it.
        let title = (rect.x + 1, rect.x + 1 + section.title.chars().count() as u16 + 2);
        crate::pixels::add_under(frame.buffer_mut(), rect, crate::pixels::Takes::Marks(FRAME_MARKS), |pen| {
            panel(pen, rect, title, theme::dim_val());
        });
        insides.push(inner);
        x += rect.width + gap;
    }
    insides
}

/// One box's insides: its rings with their names under them, then its
/// switches a line each.
fn draw_box(buf: &mut Buffer, inner: Rect, section: &Section, face: &Face<'_>, look: Look<'_>, hits: &mut HitMap) {
    let Look { nav, slot, cursor, focused, ink } = look;
    for (i, &control) in section.rings.iter().enumerate() {
        let x = inner.x + 1 + i as u16 * RING_W;
        let here = cursor == control;
        let lit = if !(face.live)(control) {
            theme::glow().knob_unlit
        } else if (face.alarm)(control) {
            theme::rec_active_val()
        } else if here && focused {
            theme::glow().knob_lit
        } else {
            ink
        };
        let (value, _) = (face.travel)(control).map_or((0.0, false), |(min, max, at)| natural_position(at, min, max));
        let text = (face.short)(control);
        knob(buf, x, inner.y, &Ring { value, bipolar: (face.bipolar)(control), lit, text: &text, size: KnobSize::Small, swing: None });
        if here && focused {
            crate::pixels::light(Rect::new(x, inner.y, RING_W - 1, 4).intersection(inner), crate::pixels::FOCUS);
        }
        let name = (face.name)(control);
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
        if here && focused {
            let strength = if nav.clip_view.fx.locked { crate::pixels::HELD } else { crate::pixels::FOCUS };
            crate::pixels::light(Rect::new(inner.x, y, inner.width, 1).intersection(inner), strength);
        }
        let name = row_name(nav, slot, control, (face.name)(control), here);
        let x = put_str(buf, inner.x, y, &name, if here && focused { theme::amber_bright() } else { theme::dim() });
        let style = cell_style(here, nav.clip_view.fx.locked, (face.live)(control), focused);
        // Kept inside the box: a long value is cut short, never drawn over
        // the border or into the next box.
        let value = phosphor_app::state::elide_right(&(face.value)(control), usize::from(inner.right().saturating_sub(x)));
        put_str(buf, x, y, &value, style);
        hits.add(Rect::new(inner.x, y, inner.width, 1).intersection(inner), Target::Control(Control::Fx(control)));
    }
}

/// Six level lights in a box's spare line, after `label`: lit up to the
/// threshold (dB) `level_db` reaches, in the meter's own colours, the last
/// light the clip — the time processor's headroom, the saturator's heat.
pub(super) fn lights(buf: &mut Buffer, area: Rect, label: &str, thresholds: &[f32; 6], level_db: Option<f32>) {
    let x = put_str(buf, area.x + 1, area.y, label, theme::dim());
    let glow = theme::glow();
    for (i, &threshold) in thresholds.iter().enumerate() {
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

/// The line under a face: what the keys do here.
pub(super) fn hint(locked: bool) -> &'static str {
    if locked {
        "  held \u{00b7} h/l turns \u{00b7} H/L strides \u{00b7} esc lets go"
    } else {
        "  j/k picks \u{00b7} h/l turns \u{00b7} H/L strides \u{00b7} enter holds \u{00b7} click or drag any knob"
    }
}
