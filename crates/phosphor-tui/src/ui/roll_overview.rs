//! The overview strip across the top of the piano roll: the whole clip in
//! braille, drawn as the lanes draw a clip, with the stretch the roll is
//! showing lit as a box — the clip overview of Ableton's editor, the
//! scroll bar with handles of FL Studio's.
//!
//! A click centres the roll there, a drag carries the box, a drag on its
//! first or last cell moves that edge (a zoom), the wheel zooms and a
//! right-click opens the roll's menu. What the mouse does with it is `app::roll_nav`;
//! this draws it and says where it is.

use phosphor_app::state::{LaneWindow, RollWindow};

use super::*;

/// The roll's height, at least, for the strip to take a row of it: below
/// this the grid needs every row, and the header line still says where
/// the roll is.
const MIN_ROLL_ROWS: usize = 12;

/// The rows the strip takes off a roll `h` rows tall.
pub(super) fn rows(h: usize) -> usize {
    usize::from(h >= MIN_ROLL_ROWS)
}

/// The cells the box covers on a strip `w` cells wide, over a clip of
/// `count` columns: at least one, so a long clip zoomed close still shows
/// where it is.
pub(crate) fn box_cells(win: &RollWindow, count: usize, w: usize) -> (usize, usize) {
    let count = count.max(1);
    let x0 = win.first * w / count;
    let x1 = ((win.first + win.cols) * w).div_ceil(count).clamp(x0 + 1, w.max(1));
    (x0.min(w.saturating_sub(1)), x1)
}

/// The strip's line, `w` cells of clip after a label in the keys' column.
/// One pass over the clip's notes a frame — it is a picture of the whole
/// clip, the same pass the lanes make for every clip they show.
#[allow(clippy::too_many_arguments)]
pub(super) fn line(nav: &NavState, clip: Option<&Clip>, win: &RollWindow, w: usize, key_w: usize, rect: Rect, tc: Color, hits: &mut HitMap) -> Line<'static> {
    let count = nav.clip_view.piano_roll.column_count.max(1);
    let label = if win.cols >= count { "all" } else { "view" };
    let mut spans = vec![
        Span::styled(format!("{label:>kw$} ", kw = key_w - 1), theme::dim()),
        Span::styled("\u{2502}", theme::border_style()),
    ];
    let Some(clip) = clip else {
        spans.push(Span::styled(" ".repeat(w), theme::bg()));
        return Line::from(spans);
    };
    hits.add(Rect::new(rect.x + key_w as u16 + 1, rect.y, w as u16, 1), Target::Overview);
    let view = LaneWindow::over_ticks(&nav.tempo, clip.start_tick, clip.start_tick + clip.content_ticks());
    let dots = super::lanes::note_dots(&view, clip, w, 1);
    let (b0, b1) = box_cells(win, count, w);
    let outside = Style::default().fg(theme::dim_color(tc, 55)).bg(theme::bg_val());
    let inside = Style::default().fg(tc).bg(theme::selection_bg()).add_modifier(Modifier::BOLD);
    let mut text = String::new();
    let mut cur = outside;
    for (x, &bits) in dots[0].iter().enumerate() {
        let style = if (b0..b1).contains(&x) { inside } else { outside };
        if style != cur && !text.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut text), cur));
        }
        cur = style;
        // An empty stretch inside the box still shows the box.
        text.push(if bits == 0 { ' ' } else { char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' ') });
    }
    if !text.is_empty() {
        spans.push(Span::styled(text, cur));
    }
    Line::from(spans)
}
