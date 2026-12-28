//! The pitch shifter's front panel.
//!
//! ```text
//!  PITCH SHIFTER 1   ◂ PLAIN ▸   ◂ TAPE ▸   +3 st · C major → Eb major   slot 1 · 39.3 ms delay
//!  readout: the control under the cursor, in full
//!  ┄┄ the pitch strip: the note in, where it is going, where the glide is ┄┄
//!  ┌ PITCH ────────────────┐ ┌ HARMONIZER ───────────┐ ┌ OUTPUT ─────────┐
//!  │ (()) (()) (())        │ │ (()) (()) (())        │ │ (())            │
//!  │ semi cents glide      │ │ feedbk delay detune   │ │ mix             │
//!  │ formnt follow         │ │                       │ │                 │
//!  └───────────────────────┘ └───────────────────────┘ └─────────────────┘
//! ```
//!
//! The sound and the mode are the two switches in the title, each between
//! the arrows that say `h`/`l` steps it; the delay the mode adds sits at the
//! right, in the words the bottom bar and a plugin use. The boxes are the
//! house's rack face (`fx::rack`).

use super::super::rack::{self, Face, Look, Section};
use super::*;

use phosphor_dsp::fx::pitch::PARAM_MODE;

use crate::ui::kit::put_str;

/// The boxes, left to right.
pub(super) const SECTIONS: [Section; 3] = [
    Section { title: "PITCH", rings: &[PARAM_SEMI, PARAM_CENTS, PARAM_GLIDE], switches: &[PARAM_FORMANT] },
    Section { title: "HARMONIZER", rings: &[PARAM_FEEDBACK, PARAM_DELAY, PARAM_DETUNE], switches: &[] },
    Section { title: "OUTPUT", rings: &[PARAM_MIX], switches: &[] },
];

/// Rows the strip is drawn in.
const STRIP_H: u16 = 3;
/// The title, the readout, the strip, the boxes and the hint.
const PANEL_H: u16 = 2 + STRIP_H + rack::BOX_H + 1;

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect) -> bool {
    area.width >= rack::boxes_width(&SECTIONS).max(TITLE_W) && area.height >= PANEL_H
}

/// The narrowest title that keeps the name, both switches and the delay.
const TITLE_W: u16 = 72;

/// A control's name under its ring or before its switch.
fn short_name(control: usize) -> &'static str {
    natural_param(control).map_or("", |p| p.name)
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(PARAM_COUNT - 1);
    let focused = panel_focused(nav);

    title(frame.buffer_mut(), Rect { height: 1, ..area }, nav, params, (index, cursor, focused), ink, hits);
    let readout_line = fit_line(readout(nav, params, cursor, index, false), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });

    // The strip over the boxes, a whole number of columns a semitone so
    // the ruler's marks fall evenly.
    let per = (rack::boxes_width(&SECTIONS) - 1) / 26;
    let width = 26 * per + 1;
    let strip = Rect::new(area.x + (area.width - width) / 2, area.y + 2, width, STRIP_H);
    picture(frame.buffer_mut(), strip, slot, ink);
    let boxes_y = strip.bottom();

    let face = Face {
        name: &short_name,
        short: &|control| short(params, control),
        value: &|control| value(params, control),
        live: &|control| uses(params, control),
        alarm: &|_| false,
        bipolar: &|control| control == PARAM_SEMI || control == PARAM_CENTS,
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    rack::draw_rack(frame, area, boxes_y, &SECTIONS, &face, Look { nav, slot: index, cursor, focused, ink }, hits);
    let hint = rack::hint(view.locked);
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y: boxes_y + rack::BOX_H, height: 1, ..area });
}

/// The unit's name, the sound and the mode between the arrows that say
/// `h`/`l` steps them, what the shift does, and the slot and the delay.
fn title(buf: &mut Buffer, area: Rect, nav: &NavState, params: &[f32], (slot, cursor, focused): (usize, usize, bool), ink: Color, hits: &mut HitMap) {
    let mut x = put_str(buf, area.x, area.y, " PITCH SHIFTER 1 ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
    for control in [PARAM_SOUND, PARAM_MODE] {
        let name = label(control, at(params, control)).unwrap_or("").to_uppercase();
        let here = cursor == control && focused;
        let style = if here { theme::amber_bright() } else { theme::bright() }.add_modifier(Modifier::BOLD);
        let start = x + 2;
        let end = put_str(buf, start, area.y, &format!("\u{25C2} {name} \u{25B8}"), style);
        hits.add(Rect::new(start, area.y, end - start, 1).intersection(area), Target::Control(Control::Fx(control)));
        x = end;
        if control == PARAM_SOUND && !matches_sound(params) {
            x = put_str(buf, x + 1, area.y, "\u{00b7}edited", theme::dim());
        }
    }
    let tag = format!("slot {} \u{00b7} {} ", slot + 1, delay_words(nav, params));
    let tag_x = area.right().saturating_sub(tag.chars().count() as u16);
    put_str(buf, tag_x, area.y, &tag, theme::dim());
    // What the shift does, where it fits between the switches and the tag.
    let words = format!("{} \u{00b7} {}", shift_words(params), landing(nav, params));
    let room = tag_x.saturating_sub(x + 3);
    if words.chars().count() as u16 <= room {
        put_str(buf, x + 3, area.y, &words, theme::muted());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every control but the sound and the mode is in a box once, in the
    /// reading order the keys walk: each box's knobs, then its switches.
    #[test]
    fn the_panel_reads_in_the_order_the_keys_walk() {
        let order: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(order, (PARAM_SEMI..PARAM_COUNT).collect::<Vec<_>>());
        assert!(rack::boxes_width(&SECTIONS) <= TITLE_W);
    }
}
