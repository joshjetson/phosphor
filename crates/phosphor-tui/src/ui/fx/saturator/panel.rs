//! The saturator's front panel.
//!
//! ```text
//!  SATURATOR   ◂ TUBE GLOW ▸                                         slot 2
//!  readout: the control under the cursor, in full
//!  ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄ the curve at the drive and bias set ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄
//!  ┌ DRIVE ───────────────┐ ┌ CRUSH ──────────┐ ┌ OUTPUT ─────────┐
//!  │ (())  (())  (())     │ │ (())  (())      │ │ (())  (())      │
//!  │ drive bias  tone     │ │ bits  rate      │ │ mix   output    │
//!  │ mode   tube          │ │                 │ │                 │
//!  │ auto   on            │ │                 │ │                 │
//!  │ heat ▮▮▮▯▯▯          │ │                 │ │                 │
//!  └──────────────────────┘ └─────────────────┘ └─────────────────┘
//! ```

use super::super::rack::{self, Face, Look, Section};
use super::*;

use crate::ui::kit::put_str;

/// The boxes, left to right, each box's knobs then its switches.
pub(super) const SECTIONS: [Section; 3] = [
    Section { title: "DRIVE", rings: &[PARAM_DRIVE, PARAM_BIAS, PARAM_TONE], switches: &[PARAM_MODE, PARAM_AUTO] },
    Section { title: "CRUSH", rings: &[PARAM_BITS, PARAM_RATE], switches: &[] },
    Section { title: "OUTPUT", rings: &[PARAM_MIX, PARAM_OUTPUT], switches: &[] },
];

/// The fewest rows the curve is drawn in.
const PICTURE_H: u16 = 5;
/// The title, the readout, the curve, the boxes and the hint.
const PANEL_H: u16 = 2 + PICTURE_H + rack::BOX_H + 1;
/// The heat lights, in dB against the curve's knee: the last two are well
/// into it, the last is squared off.
const HEAT_DB: [f32; 6] = [-18.0, -12.0, -6.0, 0.0, 12.0, 24.0];

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect) -> bool {
    area.width >= rack::boxes_width(&SECTIONS) && area.height >= PANEL_H
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(PARAM_COUNT - 1);
    let focused = panel_focused(nav);

    title(frame.buffer_mut(), Rect { height: 1, ..area }, params, (index, cursor == PARAM_SOUND && focused), ink, hits);
    let readout_line = fit_line(readout(params, cursor, index, false), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });

    let width = rack::boxes_width(&SECTIONS).min(area.width);
    let curve = Rect::new(area.x + (area.width - width) / 2, area.y + 2, width, PICTURE_H);
    super::picture(frame.buffer_mut(), curve, params, ink, super::input_db(nav, index));
    let boxes_y = curve.bottom();

    let face = Face {
        name: &sat_row_name,
        short: &|control| short(params, control),
        // The switch's word alone in its box: the readout says what it does.
        value: &|row| if row == PARAM_AUTO { label(row, at(params, row)).unwrap_or("").to_string() } else { value(params, row) },
        live: &|_| true,
        alarm: &|_| false,
        bipolar: &|control| matches!(control, PARAM_TONE | PARAM_OUTPUT),
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    let insides = rack::draw_rack(frame, area, boxes_y, &SECTIONS, &face, Look { nav, slot: index, cursor, focused, ink }, hits);
    if let Some(inner) = insides.first() {
        let heat = slot.gr.as_ref().and_then(|m| m.input_db());
        rack::lights(frame.buffer_mut(), Rect { y: inner.y + 6, height: 1, ..*inner }, "heat ", &HEAT_DB, heat);
    }
    let hint = rack::hint(view.locked);
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y: boxes_y + rack::BOX_H, height: 1, ..area });
}

/// The unit's name, and the sound in large type between the arrows that
/// say `h`/`l` steps it.
fn title(buf: &mut Buffer, area: Rect, params: &[f32], (slot, here): (usize, bool), ink: Color, hits: &mut HitMap) {
    let x = put_str(buf, area.x, area.y, " SATURATOR ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row but the sound is in a box once, in index order — the
    /// order the keys walk.
    #[test]
    fn the_panel_reads_in_the_order_the_keys_walk() {
        let order: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(order, (1..PARAM_COUNT).collect::<Vec<_>>());
    }
}
