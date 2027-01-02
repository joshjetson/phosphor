//! The gate's front panel.
//!
//! ```text
//!  GATE   ◂ DRUMS ▸   key: Kick                                       slot 2
//!  readout: the control under the cursor, in full
//!  open  ████████████████│·····┆·······  the level against its two lines
//!  gain  ▀▀▀▀▀▀                          how far it is taking the sound down
//!  ┌ GATE ────────────────┐ ┌ TIME ────────────────┐ ┌ KEY ────────────┐
//!  │ (())  (())  (())     │ │ (())  (())  (())     │ │ (())  (())      │
//!  │ thresh return range  │ │ attack hold  releas  │ │ hp    lp        │
//!  │ flip   gate          │ │ ahead  off           │ │ key    Kick     │
//!  │                      │ │                      │ │ listen off      │
//!  └──────────────────────┘ └──────────────────────┘ └─────────────────┘
//! ```

use super::super::rack::{self, Face, Look, Section};
use super::*;

use crate::ui::kit::put_str;

/// The boxes, left to right, each box's knobs then its switches.
pub(super) const SECTIONS: [Section; 3] = [
    Section { title: "GATE", rings: &[PARAM_THRESHOLD, PARAM_RETURN, PARAM_RANGE], switches: &[PARAM_FLIP] },
    Section { title: "TIME", rings: &[PARAM_ATTACK, PARAM_HOLD, PARAM_RELEASE], switches: &[PARAM_LOOKAHEAD] },
    Section { title: "KEY", rings: &[PARAM_HIGH_PASS, PARAM_LOW_PASS], switches: &[GATE_ROW_KEY, GATE_ROW_LISTEN] },
];

/// The meter's rows.
const PICTURE_H: u16 = 2;
/// The title, the readout, the meter and a gap, the boxes and the hint.
const PANEL_H: u16 = 2 + PICTURE_H + 1 + rack::BOX_H + 1;

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect) -> bool {
    area.width >= rack::boxes_width(&SECTIONS) && area.height >= PANEL_H
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(GATE_ROWS - 1);
    let focused = panel_focused(nav);

    title(frame.buffer_mut(), Rect { height: 1, ..area }, nav, params, (index, cursor == PARAM_SOUND && focused), ink, hits);
    let readout_line = fit_line(readout(nav, slot, cursor, index, false), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });

    let width = rack::boxes_width(&SECTIONS).min(area.width);
    let meter = Rect::new(area.x + (area.width - width) / 2, area.y + 2, width, PICTURE_H);
    super::picture_held(frame.buffer_mut(), meter, slot, ink, hits);
    let boxes_y = meter.bottom() + 1;

    let face = Face {
        name: &gate_row_name,
        short: &|control| short(params, control),
        value: &|row| match row {
            // Short in its narrow box: the readout says how to pick one.
            GATE_ROW_KEY if slot.key.source.is_none() => "own track".into(),
            GATE_ROW_LISTEN if gate_listening(slot) => "on".into(),
            // The switches' words alone in their boxes: the readout says
            // what each means.
            PARAM_FLIP | PARAM_LOOKAHEAD => label(row, at(params, row)).unwrap_or("").to_string(),
            _ => value(nav, slot, params, row),
        },
        live: &|row| gate_row_live(nav, row),
        alarm: &|row| row == GATE_ROW_LISTEN && gate_listening(slot),
        bipolar: &|_| false,
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    rack::draw_rack(frame, area, boxes_y, &SECTIONS, &face, Look { nav, slot: index, cursor, focused, ink }, hits);
    let hint = rack::hint(view.locked);
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y: boxes_y + rack::BOX_H, height: 1, ..area });
}

/// The unit's name, the sound between the arrows that say `h`/`l` steps
/// it, and what the gate hears.
fn title(buf: &mut Buffer, area: Rect, nav: &NavState, params: &[f32], (slot, here): (usize, bool), ink: Color, hits: &mut HitMap) {
    let x = put_str(buf, area.x, area.y, " GATE ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
    let name = label(PARAM_SOUND, at(params, PARAM_SOUND)).unwrap_or("").to_uppercase();
    let style = if here { theme::amber_bright() } else { theme::bright() }.add_modifier(Modifier::BOLD);
    let start = x + 2;
    let mut end = put_str(buf, start, area.y, &format!("\u{25C2} {name} \u{25B8}"), style);
    hits.add(Rect::new(start, area.y, end - start, 1).intersection(area), Target::Control(Control::Fx(PARAM_SOUND)));
    if !matches_sound(params) {
        end = put_str(buf, end + 1, area.y, "\u{00b7}edited", theme::dim());
    }
    let delay = phosphor_dsp::fx::gate::lookahead_ms(params);
    let tag = if delay > 0.0 { format!("slot {} \u{00b7} {delay:.0} ms ahead ", slot + 1) } else { format!("slot {} ", slot + 1) };
    let tag_x = area.right().saturating_sub(tag.chars().count() as u16);
    put_str(buf, tag_x, area.y, &tag, theme::dim());
    let words = format!("key: {}", key_words(nav));
    if (words.chars().count() as u16) < tag_x.saturating_sub(end + 3) {
        put_str(buf, end + 3, area.y, &words, theme::muted());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row but the sound is in a box once, in index order — the
    /// order the keys walk — the key and listen last.
    #[test]
    fn the_panel_reads_in_the_order_the_keys_walk() {
        let order: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(order, (1..GATE_ROWS).collect::<Vec<_>>());
    }
}
