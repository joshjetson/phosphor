//! The limiter's front panel.
//!
//! ```text
//!  LIMITER   ◂ CLEAN ▸                                     slot 6 · 6.4 ms delay
//!  readout: the control under the cursor, in full
//!  -14.2 LUFS-S · -13.8 LUFS-I · -1.0 dBTP · turned down by Spotify 0.2 …  (the master)
//!  GR ▕████▌······▏ -3.1 dB · max -5.4                          last 10 s
//!  ⣀⣀⣤⣤⣶⣿⣿⣶⣤⣀⣀⣀⣤⣶⣶⣤⣀  the reduction over the last seconds, deeper is lower
//!  ┌ LIMIT ───────────────┐ ┌ CLIP ───┐
//!  │ (()) (()) (())       │ │ (())    │
//!  │ gain ceil release    │ │ clip    │
//!  └──────────────────────┘ └─────────┘
//! ```
//!
//! The style is the switch in the title, between the arrows that say
//! `h`/`l` steps it; the delay sits at the right, in the words the bottom
//! bar and a plugin use. The boxes are the house's rack face (`fx::rack`).

use std::cell::RefCell;
use std::time::{Duration, Instant};

use super::super::rack::{self, Face, Look, Section};
use super::*;

use phosphor_app::fx::trail::GrTrail;

use crate::ui::kit::pictures::fx::gr_history;
use crate::ui::kit::put_str;

/// The boxes, left to right: the knobs, then the listen switch, last as
/// on the list.
pub(super) const SECTIONS: [Section; 3] = [
    Section { title: "LIMIT", rings: &[PARAM_GAIN, PARAM_CEILING, PARAM_RELEASE], switches: &[] },
    Section { title: "CLIP", rings: &[PARAM_CLIP], switches: &[] },
    Section { title: "LISTEN", rings: &[], switches: &[LIMITER_ROW_LISTEN] },
];

/// Rows the reduction's history is drawn in.
const HISTORY_H: u16 = 4;
/// The deepest reduction the history draws, in dB: a limiter's working
/// range, so 3 dB of it fills a quarter of the picture rather than a sliver.
const HISTORY_SPAN_DB: f32 = 12.0;
/// How often the history takes a reading: a hundred columns of braille
/// are about ten seconds of it.
const HISTORY_STEP: Duration = Duration::from_millis(50);
/// The narrowest title that keeps the name, the style and the delay.
const TITLE_W: u16 = 64;

thread_local! {
    /// The open limiter's history, kept on the drawing thread.
    static HISTORY: RefCell<GrTrail> = const { RefCell::new(GrTrail::new(HISTORY_STEP)) };
}

/// The rows the panel takes: the title, the readout, the master's
/// loudness line where there is one, the meter and its history, the boxes
/// and the hint.
fn panel_height(master: bool) -> u16 {
    2 + u16::from(master) + 1 + HISTORY_H + rack::BOX_H + 1
}

/// Whether the front panel fits; the column of knobs takes over where not.
pub(super) fn fits(area: Rect, master: bool) -> bool {
    area.width >= rack::boxes_width(&SECTIONS).max(TITLE_W) && area.height >= panel_height(master)
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let view = &nav.clip_view.fx;
    let cursor = view.band.min(LIMITER_ROWS - 1);
    let focused = panel_focused(nav);

    title(frame.buffer_mut(), Rect { height: 1, ..area }, nav, params, (index, cursor == PARAM_STYLE && focused), ink, hits);
    let readout_line = fit_line(readout(nav, slot, cursor, index, false), usize::from(area.width));
    frame.render_widget(Paragraph::new(readout_line), Rect { y: area.y + 1, height: 1, ..area });
    let mut y = area.y + 2;
    if let Some(line) = super::loudness_line(nav, usize::from(area.width)) {
        frame.render_widget(Paragraph::new(line), Rect { y, height: 1, ..area });
        y += 1;
    }

    // The reduction now, and the last seconds of it under.
    frame.render_widget(Paragraph::new(meter_line(slot, area.width)), Rect { y, height: 1, ..area });
    super::meter_picture(frame.buffer_mut(), area, y, slot);
    let history = Rect::new(area.x + 2, y + 1, area.width.saturating_sub(4), HISTORY_H);
    if let Some(meter) = slot.gr.as_ref() {
        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            h.read(meter, Instant::now());
            gr_history(frame.buffer_mut(), history, h.iter(), HISTORY_SPAN_DB);
            let shown = (usize::from(history.width) * 2).min(phosphor_app::fx::trail::TRAIL_LEN);
            let seconds = shown as f64 * h.step().as_secs_f64();
            let tag = format!("last {seconds:.0} s ");
            put_str(frame.buffer_mut(), area.right().saturating_sub(tag.len() as u16), y, &tag, theme::dim());
        });
    }
    let boxes_y = history.bottom();

    let face = Face {
        name: &row_name,
        short: &|control| short(params, control),
        value: &|row| row_value(slot, row),
        live: &|_| true,
        alarm: &|row| super::alarming(nav, params, row) || (row == LIMITER_ROW_LISTEN && listening(slot) != Listen::Off),
        bipolar: &|_| false,
        travel: &|control| natural_param(control).map(|p| (p.min, p.max, at(params, control))),
    };
    rack::draw_rack(frame, area, boxes_y, &SECTIONS, &face, Look { nav, slot: index, cursor, focused, ink }, hits);
    // A warning about the line outranks the reminder of the keys.
    let last = match super::warning(nav, params) {
        Some(words) => Span::styled(format!("  {words}"), alarm_style()),
        None => Span::styled(rack::hint(view.locked), theme::dim()),
    };
    frame.render_widget(Paragraph::new(last), Rect { y: boxes_y + rack::BOX_H, height: 1, ..area });
}

/// The unit's name, the style between the arrows that say `h`/`l` steps
/// it, and the slot and the delay.
fn title(buf: &mut Buffer, area: Rect, nav: &NavState, params: &[f32], (slot, here): (usize, bool), ink: Color, hits: &mut HitMap) {
    let x = put_str(buf, area.x, area.y, " LIMITER ", Style::default().fg(ink).add_modifier(Modifier::BOLD));
    let name = label(PARAM_STYLE, at(params, PARAM_STYLE)).unwrap_or("").to_uppercase();
    let style = if here { theme::amber_bright() } else { theme::bright() }.add_modifier(Modifier::BOLD);
    let start = x + 2;
    let end = put_str(buf, start, area.y, &format!("\u{25C2} {name} \u{25B8}"), style);
    hits.add(Rect::new(start, area.y, end - start, 1).intersection(area), Target::Control(Control::Fx(PARAM_STYLE)));
    if !matches_style(params) {
        put_str(buf, end + 1, area.y, "\u{00b7}edited", theme::dim());
    }
    let tag = format!("slot {} \u{00b7} {} ", slot + 1, delay_words(nav));
    put_str(buf, area.right().saturating_sub(tag.chars().count() as u16), area.y, &tag, theme::dim());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row but the style is in a box once, in the reading order the
    /// keys walk, the listen switch last.
    #[test]
    fn the_panel_reads_in_the_order_the_keys_walk() {
        let order: Vec<usize> = SECTIONS.iter().flat_map(|s| s.rings.iter().chain(s.switches).copied()).collect();
        assert_eq!(order, (PARAM_GAIN..LIMITER_ROWS).collect::<Vec<_>>());
        assert!(rack::boxes_width(&SECTIONS) <= TITLE_W);
    }
}
