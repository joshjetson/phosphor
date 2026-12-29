//! The vocoder's front panel.
//!
//! ```text
//!  VOCODER 1   ◂ CHOIR ▸   ◂ TRACK ▸   voice: Vocal 1 ▸ carrier: this track   slot 2 · no delay
//!  readout: the row under the cursor, in full
//!  ┄┄ the bands: a bar each, the consonants at the right ┄┄
//!  ┌ VOICE ──────────────┐ ┌ BANDS ───────────────────┐ ┌ TONE ────────────────────┐ ┌ OUTPUT ─────────────┐
//!  │ gate attack releas  │ │ low  high width formnt   │ │ even noise hiss sibil    │ │ voicdb mix  out     │
//!  │ hold   off          │ │ bands  20                │ │ note   C3                │ │ spread 50%          │
//!  │ sings  the key      │ │                          │ │ sgate  on                │ │ chorus off          │
//!  │ voice  Vocal 1      │ │                          │ │                          │ │                     │
//!  └─────────────────────┘ └──────────────────────────┘ └──────────────────────────┘ └─────────────────────┘
//! ```
//!
//! The sound and the carrier are the two switches in the title, each
//! between the arrows that say `h`/`l` steps it; where the voice and the
//! carrier come from follows them, in words. Four boxes in a row where the
//! pane is wide; two rows of two where it is not. The boxes are the house's
//! rack face (`fx::rack`).

use super::super::rack::{self, Face, Look, Section};
use super::*;

use crate::ui::kit::put_str;

/// The boxes, left to right: each box's knobs, then its switches.
const VOICE: Section = Section {
    title: "VOICE",
    rings: &[PARAM_GATE_DB, PARAM_ATTACK_MS, PARAM_RELEASE_MS],
    switches: &[PARAM_HOLD, PARAM_VOICE, VOC_ROW_KEY],
};
const BANDS: Section =
    Section { title: "BANDS", rings: &[PARAM_LOW_HZ, PARAM_HIGH_HZ, PARAM_WIDTH, PARAM_FORMANT], switches: &[PARAM_BANDS] };
const TONE: Section = Section {
    title: "TONE",
    rings: &[PARAM_EVEN, PARAM_NOISE, PARAM_HISS, PARAM_SIBILANCE],
    switches: &[PARAM_NOTE, PARAM_SIB_GATE],
};
const OUTPUT: Section =
    Section { title: "OUTPUT", rings: &[PARAM_VOICE_DB, PARAM_MIX, PARAM_OUT_DB], switches: &[PARAM_SPREAD, PARAM_CHORUS] };

pub(super) const SECTIONS: [Section; 4] = [VOICE, BANDS, TONE, OUTPUT];
/// The two rows a narrower pane folds them into.
const TOP: [Section; 2] = [VOICE, BANDS];
const BOTTOM: [Section; 2] = [TONE, OUTPUT];

/// The fewest rows the bands are drawn in.
const BANDS_MIN_H: u16 = 4;
/// The most: past this a taller bar reads no better.
const BANDS_MAX_H: u16 = 12;
/// The title, the readout and the hint.
const LINES: u16 = 3;

/// The narrowest title that keeps the name, both switches and the tag.
const TITLE_W: u16 = 70;

/// How the boxes are laid out: one row of four, or two of two.
fn rows_of(area: Rect) -> Option<[&'static [Section]; 2]> {
    if area.width >= rack::boxes_width(&SECTIONS).max(TITLE_W) && area.height >= LINES + rack::BOX_H + BANDS_MIN_H {
        return Some([&SECTIONS, &[]]);
    }
    let width = rack::boxes_width(&TOP).max(rack::boxes_width(&BOTTOM)).max(TITLE_W);
    (area.width >= width && area.height >= LINES + 2 * rack::BOX_H + BANDS_MIN_H).then_some([&TOP, &BOTTOM])
}

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect) -> bool {
    rows_of(area).is_some()
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let Some(rows) = rows_of(area) else { return };
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(VOC_ROWS - 1);
    let focused = panel_focused(nav);

    title(frame.buffer_mut(), Rect { height: 1, ..area }, nav, params, (index, cursor, focused), ink, hits);
    let readout_line = fit_line(readout(nav, params, cursor, index, false), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });

    // The bands over the boxes, as wide as the boxes, as tall as there is
    // room for.
    let box_rows = rows.iter().filter(|r| !r.is_empty()).count() as u16;
    let width = rows.iter().map(|r| rack::boxes_width(r)).max().unwrap_or(0).min(area.width);
    let tall = area.height.saturating_sub(LINES + box_rows * rack::BOX_H).clamp(BANDS_MIN_H, BANDS_MAX_H);
    let bands = Rect::new(area.x + (area.width - width) / 2, area.y + 2, width, tall);
    picture(frame.buffer_mut(), bands, slot, ink);

    let face = Face {
        name: &|row| voc_row_name(params, row),
        short: &|control| short(params, control),
        // The key row short in its box: the bands above say how to pick one.
        value: &|row| if row == VOC_ROW_KEY && slot.key.source.is_none() { "none".into() } else { value(nav, params, row) },
        live: &|row| voc_row_live(nav, params, row),
        alarm: &|_| false,
        bipolar: &|control| control == PARAM_FORMANT || control == PARAM_OUT_DB,
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    let look = Look { nav, slot: index, cursor, focused, ink };
    let mut y = bands.bottom();
    for row in rows.iter().filter(|r| !r.is_empty()) {
        rack::draw_rack(frame, area, y, row, &face, look, hits);
        y += rack::BOX_H;
    }
    let hint = rack::hint(view.locked);
    frame.render_widget(Paragraph::new(Span::styled(hint, theme::dim())), Rect { y, height: 1, ..area });
}

/// The unit's name, the sound and the carrier between the arrows that say
/// `h`/`l` steps them, where the voice and the carrier come from, and the
/// slot and its delay — none: a filter bank answers at once.
fn title(buf: &mut Buffer, area: Rect, nav: &NavState, params: &[f32], (slot, cursor, focused): (usize, usize, bool), ink: Color, hits: &mut HitMap) {
    let mut x = put_str(buf, area.x, area.y, " VOCODER ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
    for control in [PARAM_SOUND, PARAM_CARRIER] {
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
    let tag = format!("slot {} \u{00b7} no delay ", slot + 1);
    let tag_x = area.right().saturating_sub(tag.chars().count() as u16);
    put_str(buf, tag_x, area.y, &tag, theme::dim());
    let words = signal_words(nav, params);
    let room = tag_x.saturating_sub(x + 3);
    if words.chars().count() as u16 <= room {
        put_str(buf, x + 3, area.y, &words, theme::muted());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row but the two in the title is in a box once, in the order
    /// the keys walk: each box's knobs, then its switches.
    #[test]
    fn the_panel_reads_in_the_order_the_keys_walk() {
        let boxes: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(boxes, VOC_ORDER[2..]);
    }

    /// The panel takes one row of boxes where it is wide, two where it is
    /// not, and gives way to the list where neither fits.
    #[test]
    fn the_boxes_fold_to_fit() {
        let wide = Rect::new(0, 0, 140, 20);
        assert_eq!(rows_of(wide).map(|r| r[1].len()), Some(0));
        // The effect pane of a 140-column terminal.
        let pane = Rect::new(0, 0, 115, 20);
        assert_eq!(rows_of(pane).map(|r| r[1].len()), Some(0), "one row of boxes does not fit {}", rack::boxes_width(&SECTIONS));
        let narrow = Rect::new(0, 0, 80, 30);
        assert_eq!(rows_of(narrow).map(|r| r[1].len()), Some(2));
        assert!(!fits(Rect::new(0, 0, 80, 16)));
        assert!(!fits(Rect::new(0, 0, 60, 40)));
    }
}
