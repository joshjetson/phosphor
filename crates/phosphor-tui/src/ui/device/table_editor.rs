//! The table editor `e` opens over an oscillator's page (`-- TABLE --`):
//! a strip of the frames around the cursor's, the cursor's frame large
//! below it, a ruler under that lighting the column a held frame is drawn
//! at, and a line of words saying where the cursor is.
//!
//! The frames are drawn as the player drew them (an own table's points,
//! before the build levels them), so a column lands where it was put. The
//! large frame is drawn by `pictures::wave`, at the height the curve
//! editor's `PlotMap` reads a click back from, so the mouse
//! (`app::mouse_table`) lands on the place and level drawn there.

use phosphor_app::wavetable::table_edit::{Editing, Frames, TableEdit};
use phosphor_plugin::wavetable::FRAME;
use ratatui::buffer::Buffer;

use super::*;
use crate::ui::kit::pictures as pic;
use crate::ui::kit::{put_char, put_str};

/// Rows the editor's box takes, at most.
const ROWS: u16 = 18;

/// A thumbnail's width in the strip, and the gap after it.
const THUMB: u16 = 8;
const THUMB_GAP: u16 = 1;

/// Rows the strip takes.
const STRIP_ROWS: u16 = 2;

/// Frame `i` of `table` as a level at place `t` (0..1).
fn level_of(table: &Editing, i: usize) -> impl Fn(f64) -> f64 + '_ {
    let frame = table.frame(i);
    move |t| f64::from(frame[((t * FRAME as f64) as usize).min(FRAME - 1)])
}

/// The editor, while `e` has it open on an oscillator.
pub(crate) fn render_editor(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let Some(edit) = nav.table_edit() else { return };
    let Some(table) = nav.table_here(edit.osc) else { return };
    let own = nav.user_table_reading(edit.osc).is_some();
    let snap = if edit.snap { "snap 1/8" } else { "snap off" };
    let title = format!(
        " osc {} \u{00b7} {}{} \u{00b7} {} frames \u{00b7} {} columns \u{00b7} {snap} ",
        char::from(b'a' + edit.osc as u8),
        if own { "USER:" } else { "" },
        table.table.name(),
        table.frames(),
        edit.columns()
    );
    let Some(at) = super::editor_box(frame, title, ROWS, hits) else { return };
    let inner = Rect::new(at.x + 2, at.y + 1, at.width.saturating_sub(4), at.height.saturating_sub(2));
    // Strip, a row's gap, the plot, its ruler, the words.
    let plot_rows = inner.height.saturating_sub(STRIP_ROWS + 3);
    if plot_rows < 2 {
        return;
    }
    let plot = Rect::new(inner.x, inner.y + STRIP_ROWS + 1, inner.width, plot_rows);
    hits.add(plot, Target::TablePlot);
    let buf = frame.buffer_mut();
    strip(buf, Rect::new(inner.x, inner.y, inner.width, STRIP_ROWS), &table, edit.frame);
    let ink = if edit.held { theme::amber_bright_val() } else { theme::glow().accent };
    pic::wave(buf, plot, &level_of(&table, edit.frame), ink, None);
    ruler(buf, Rect::new(plot.x, plot.bottom(), plot.width, 1), &edit);
    let level = Frames::level_in(table.frame(edit.frame),edit.column, edit.columns());
    let words = if edit.asking {
        format!("delete frame {}? y deletes \u{00b7} n keeps", edit.frame + 1)
    } else {
        format!(
            "frame {} of {} \u{00b7} column {} of {} \u{00b7} level {level:+.2}{}",
            edit.frame + 1,
            table.frames(),
            edit.column + 1,
            edit.columns(),
            if edit.held { " \u{00b7} drawing" } else { "" }
        )
    };
    let style = if edit.asking { theme::amber_bright() } else { theme::muted() };
    put_str(buf, inner.x, at.bottom().saturating_sub(2), &phosphor_app::state::elide_right(&words, usize::from(inner.width)), style);
}

/// The frames around `cursor` as thumbnails, the cursor's lit.
fn strip(buf: &mut Buffer, area: Rect, table: &Editing, cursor: usize) {
    let fit = usize::from((area.width + THUMB_GAP) / (THUMB + THUMB_GAP)).max(1);
    let first = cursor.saturating_sub(fit / 2).min(table.frames().saturating_sub(fit));
    for (slot, i) in (first..table.frames()).take(fit).enumerate() {
        let x = area.x + slot as u16 * (THUMB + THUMB_GAP);
        let ink = if i == cursor { theme::amber_bright_val() } else { theme::blend(theme::bg_val(), theme::glow().accent, 45) };
        pic::wave(buf, Rect::new(x, area.y, THUMB, area.height), &level_of(table, i), ink, None);
    }
}

/// The ruler under the frame: a tick a column, the cursor's column lit —
/// bright while the frame is held and being drawn on.
fn ruler(buf: &mut Buffer, area: Rect, edit: &TableEdit) {
    let columns = edit.columns();
    let span = |c: usize| {
        let x0 = area.x + (c * usize::from(area.width) / columns) as u16;
        let x1 = area.x + ((c + 1) * usize::from(area.width) / columns) as u16;
        x0..x1.max(x0 + 1)
    };
    for x in area.left()..area.right() {
        put_char(buf, x, area.y, '\u{2500}', Style::default().fg(theme::grid_minor()));
    }
    let lit = if edit.held { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::bright() };
    for x in span(edit.column) {
        put_char(buf, x.min(area.right().saturating_sub(1)), area.y, '\u{2501}', lit);
    }
}
