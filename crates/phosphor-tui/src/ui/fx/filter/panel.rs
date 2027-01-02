//! The filter's front panel.
//!
//! ```text
//!  FILTER   ◂ WOBBLE 1/8 ▸   key: Kick                                slot 2
//!  readout: the control under the cursor, in full
//!  ┄┄┄┄┄┄┄┄┄ the response at the corner the LFO and envelope have now ┄┄┄┄┄┄┄┄┄
//!  ┌ FILTER ──────────────┐ ┌ LFO ─────────────────┐ ┌ ENVELOPE ────────────┐ ┌ OUTPUT ─────────┐
//!  │ (())  (())  (())     │ │ (())  (())  (())     │ │ (())  (())  (())     │ │ (())  (())      │
//!  │ cutoff res   drive   │ │ lfo   rate  phase    │ │ env   attack releas  │ │ mix   output    │
//!  │ type   lp 24         │ │ wave   sine          │ │ key    Kick          │ │                 │
//!  └──────────────────────┘ └ sync off · div 1/4 ──┘ └──────────────────────┘ └─────────────────┘
//! ```
//!
//! The boxes are the house's rack face (`fx::rack`); what is here is which
//! control goes where, the title, and the envelope's light in its box.

use super::super::rack::{self, Face, Look, Section};
use super::*;

use crate::ui::kit::put_str;

/// The boxes, left to right, each box's knobs then its switches.
pub(super) const SECTIONS: [Section; 4] = [
    Section { title: "FILTER", rings: &[PARAM_CUTOFF, PARAM_RESONANCE, PARAM_DRIVE], switches: &[PARAM_TYPE] },
    Section { title: "LFO", rings: &[PARAM_LFO_AMOUNT, PARAM_RATE, PARAM_PHASE], switches: &[PARAM_WAVE, PARAM_SYNC, PARAM_DIVISION] },
    Section { title: "ENVELOPE", rings: &[PARAM_ENV_AMOUNT, PARAM_ATTACK, PARAM_RELEASE], switches: &[FILTER_ROW_KEY] },
    Section { title: "OUTPUT", rings: &[PARAM_MIX, PARAM_OUTPUT], switches: &[] },
];

/// The fewest rows the curve is drawn in.
const PICTURE_H: u16 = 5;
/// The title, the readout, the curve, the boxes and the hint.
const PANEL_H: u16 = 2 + PICTURE_H + rack::BOX_H + 1;

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect) -> bool {
    area.width >= rack::boxes_width(&SECTIONS) && area.height >= PANEL_H
}

/// A control's name under its ring or before its switch: the box says
/// which, so the amounts need not.
fn short_name(control: usize) -> &'static str {
    match control {
        PARAM_LFO_AMOUNT | PARAM_ENV_AMOUNT => "amount",
        other => filter_row_name(other),
    }
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(FILTER_ROWS - 1);
    let focused = panel_focused(nav);

    title(frame.buffer_mut(), Rect { height: 1, ..area }, nav, params, (index, cursor == PARAM_SOUND && focused), ink, hits);
    let readout_line = fit_line(readout(nav, params, cursor, index, false), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });

    // The curve as wide as the boxes, kept together with them from the top.
    let width = rack::boxes_width(&SECTIONS).min(area.width);
    let curve = Rect::new(area.x + (area.width - width) / 2, area.y + 2, width, PICTURE_H);
    super::picture_held(frame.buffer_mut(), curve, slot, nav.sample_rate, ink, super::super::signal::behind(nav, index), hits);
    let boxes_y = curve.bottom();

    let face = Face {
        name: &short_name,
        short: &|control| short(params, control),
        // The key row short in its box: the readout says how to pick one.
        value: &|row| if row == FILTER_ROW_KEY && slot.key.source.is_none() { "own track".into() } else { value(nav, params, row) },
        live: &|row| filter_row_live(nav, params, row),
        alarm: &|control| alarming(params, control),
        bipolar: &|control| matches!(control, PARAM_ENV_AMOUNT | PARAM_OUTPUT),
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    let insides = rack::draw_rack(frame, area, boxes_y, &SECTIONS, &face, Look { nav, slot: index, cursor, focused, ink }, hits);
    if let Some(inner) = insides.get(2) {
        envelope_light(frame.buffer_mut(), Rect { y: inner.y + 5, height: 1, ..*inner }, slot);
    }
    let hint = rack::hint(view.locked);
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y: boxes_y + rack::BOX_H, height: 1, ..area });
}

/// The unit's name, the sound in large type between the arrows that say
/// `h`/`l` steps it, and what the envelope follows.
fn title(buf: &mut Buffer, area: Rect, nav: &NavState, params: &[f32], (slot, here): (usize, bool), ink: Color, hits: &mut HitMap) {
    let x = put_str(buf, area.x, area.y, " FILTER ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
    let name = label(PARAM_SOUND, at(params, PARAM_SOUND)).unwrap_or("").to_uppercase();
    let style = if here { theme::amber_bright() } else { theme::bright() }.add_modifier(Modifier::BOLD);
    let start = x + 2;
    let mut end = put_str(buf, start, area.y, &format!("\u{25C2} {name} \u{25B8}"), style);
    hits.add(Rect::new(start, area.y, end - start, 1).intersection(area), Target::Control(Control::Fx(PARAM_SOUND)));
    if !matches_sound(params) {
        end = put_str(buf, end + 1, area.y, "\u{00b7}edited", theme::dim());
    }
    let tag = format!("slot {} ", slot + 1);
    let tag_x = area.right().saturating_sub(tag.len() as u16);
    put_str(buf, tag_x, area.y, &tag, theme::dim());
    let words = format!("key: {}", key_words(nav));
    if (words.chars().count() as u16) < tag_x.saturating_sub(end + 3) {
        put_str(buf, end + 3, area.y, &words, theme::muted());
    }
}

/// How open the follower has the envelope, as a bar of eight in the
/// envelope's box: what a player sets the amount against.
fn envelope_light(buf: &mut Buffer, area: Rect, slot: &FxInstance) {
    let level = slot.gr.as_ref().and_then(|m| m.input_db()).map_or(0.0, |db| (1.0 + db / 48.0).clamp(0.0, 1.0));
    let x = put_str(buf, area.x + 1, area.y, "level ", theme::dim());
    let lit = (level * 8.0).round() as u16;
    for i in 0..8u16 {
        let (ch, style) = if i < lit { ('\u{2588}', Style::default().fg(theme::glow().meter_lo)) } else { ('\u{00b7}', theme::dim()) };
        crate::ui::kit::put_char(buf, x + i, area.y, ch, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row but the sound is in a box once, in the order the keys
    /// walk: each box's knobs, then its switches.
    #[test]
    fn the_panel_reads_in_the_order_the_keys_walk() {
        let boxes: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(boxes, FILTER_ORDER[1..]);
        assert!(rack::boxes_width(&SECTIONS) <= 112, "the boxes need {} columns", rack::boxes_width(&SECTIONS));
    }
}
