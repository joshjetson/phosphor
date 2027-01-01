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

/// Which clip, as it stands, and at what width, a strip's dots were drawn
/// for: the clip's place and its notes' buffer and count, the song's edit
/// id (which moves with every edit, undo and redo), the clip's span and
/// the strip's cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Drawn {
    clip: usize,
    notes: usize,
    len: usize,
    edit: u64,
    /// The history's clearings, for a new song's clip landing where an
    /// old one was with the edit id started again.
    cleared: u64,
    span: (i64, i64),
    w: usize,
}

thread_local! {
    /// The last strip drawn: a frame that changes nothing draws it from
    /// here rather than walking the whole clip again — the screen's thread
    /// is the only one that draws it.
    static STRIP: std::cell::RefCell<Option<(Drawn, Vec<u8>)>> = const { std::cell::RefCell::new(None) };
}

/// `f` with the strip's braille, a byte a cell: the lanes' picture of a
/// clip (`note_dots`), drawn once for each clip as it stands and each
/// width.
fn with_strip_dots<R>(nav: &NavState, clip: &Clip, w: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    let key = Drawn {
        clip: std::ptr::from_ref(clip) as usize,
        notes: clip.notes.as_ptr() as usize,
        len: clip.notes.len(),
        edit: nav.undo_stack.edit_id(),
        cleared: phosphor_app::state::note_order::history_cleared(),
        span: (clip.start_tick, clip.content_ticks()),
        w,
    };
    STRIP.with(|cell| {
        let mut kept = cell.borrow_mut();
        if kept.as_ref().is_none_or(|(drawn, _)| *drawn != key) {
            let view = LaneWindow::over_ticks(&nav.tempo, clip.start_tick, clip.start_tick + clip.content_ticks());
            *kept = Some((key, super::lanes::note_dots(&view, clip, w, 1).swap_remove(0)));
        }
        f(kept.as_ref().map_or(&[][..], |(_, dots)| dots.as_slice()))
    })
}

/// The strip in full resolution, for a window, over its cells `strip`: the
/// clip's notes as the lanes draw a clip's, where they really start and
/// stop, and the stretch the roll shows outlined.
pub(super) fn picture(buf: &ratatui::buffer::Buffer, nav: &NavState, clip: Option<&Clip>, win: &RollWindow, strip: Rect, tc: Color) {
    let Some(clip) = clip else { return };
    let w = usize::from(strip.width);
    let (b0, b1) = box_cells(win, nav.clip_view.piano_roll.column_count.max(1), w);
    let view = LaneWindow::over_ticks(&nav.tempo, clip.start_tick, clip.start_tick + clip.content_ticks());
    crate::pixels::add(buf, strip, crate::pixels::Takes::Braille, |pen| {
        let place = super::lane_pixels::Place { left: f32::from(strip.x), top: f32::from(strip.y), w, rows: 1 };
        let cells = (place.left, place.left + w as f32);
        super::lane_pixels::notes(pen, &place, &view, clip, (tc, tc), None, cells);
        let at = [place.left + b0 as f32, place.top, place.left + b1 as f32, place.top + 1.0];
        let outline = crate::pixels::Ink::faded(theme::amber_val(), 160);
        pen.shape(crate::pixels::Shape::Box { at, inset: 0.0, round: 1.0, hollow: 1.0, ink: outline });
    });
}

/// The strip's line, `w` cells of clip after a label in the keys' column;
/// its picture comes from the last frame's unless the clip or the width
/// changed.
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
    let (b0, b1) = box_cells(win, count, w);
    let outside = Style::default().fg(theme::dim_color(tc, 55)).bg(theme::bg_val());
    let inside = Style::default().fg(tc).bg(theme::selection_bg()).add_modifier(Modifier::BOLD);
    with_strip_dots(nav, clip, w, |dots| {
        let mut text = String::new();
        let mut cur = outside;
        for (x, &bits) in dots.iter().enumerate() {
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
    });
    Line::from(spans)
}
