//! The lane under the piano roll's notes: the notes' velocities as stems,
//! or a controller stream as bars.
//!
//! The lane shares the note grid's columns to the cell, so a stem stands
//! under the note it belongs to and a point sits under the notes in its
//! column. Each of its bar rows is registered in the hit map with the
//! value a click on it sets (see `phosphor_app::state::lane_value`), and
//! both kinds draw a value so that its top lands on that row: what is
//! clicked is what is drawn.

use phosphor_app::state::{lane_value, LaneKind};

use super::*;

/// How many rows the lane takes at most: one label row and the bars.
const LANE_ROWS: usize = 6;

/// The pitch rows the lane always leaves the note grid, column numbers
/// included, so opening it in a small terminal never hides the notes.
const GRID_KEEPS: usize = 5;

/// The partial blocks a stem's top is drawn with, by eighths of a row.
const EIGHTHS: [char; 8] = [' ', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}'];

/// The rows the lane takes off a roll `h` rows tall: up to six, never
/// fewer than a label row and two bars while it is open, and never the
/// grid's last few rows when the roll is tall enough to spare them.
pub(super) fn lane_rows(h: usize, lane_open: bool) -> usize {
    if !lane_open {
        return 0;
    }
    LANE_ROWS.min(h.saturating_sub(GRID_KEEPS)).max(3).min(h.saturating_sub(2))
}

/// The pitch rows a roll `h` rows tall draws: less the lane, the overview
/// strip, and the column numbers a focused roll shows over them.
pub(super) fn roll_rows(h: usize, focused: bool, lane_open: bool) -> usize {
    let rows = h.saturating_sub(lane_rows(h, lane_open) + super::roll_overview::rows(h));
    if header_row(h, focused, lane_open) { rows - 1 } else { rows }
}

/// Whether a roll `h` rows tall shows its column (or bar) numbers: when
/// focused, and there is a row to spare for them.
pub(super) fn header_row(h: usize, focused: bool, lane_open: bool) -> bool {
    focused && h.saturating_sub(lane_rows(h, lane_open) + super::roll_overview::rows(h)) > 1
}

/// Where the note grid put its columns, for the lane to line up under.
pub(super) struct Grid {
    pub(super) key_w: usize,
    pub(super) win: phosphor_app::state::RollWindow,
    /// The screen column the grid's first cell is in, and the screen row
    /// the lane's label goes on.
    pub(super) x: u16,
    pub(super) y: u16,
}

/// The lane's bars as a window draws them in full resolution: the rows
/// they stand in, and what stands there.
pub(super) struct LanePicture {
    pub area: Rect,
    pub marks: LaneMarks,
}

pub(super) enum LaneMarks {
    /// Each note's stem: where it stands across the lane in cells (between
    /// cells as well), how loud it is, and whether it is drawn dim — not
    /// among highlighted notes while there are some.
    Stems(Vec<(f64, u8, bool)>),
    /// A controller's value a cell.
    Bars(Vec<Option<u8>>),
}

/// Draw the lane under the note grid: a label row naming what it shows,
/// then `lane_h - 1` bar rows. In a window, answers what its bars picture.
#[allow(clippy::too_many_arguments)]
pub(super) fn append_lane(
    lines: &mut Vec<Line<'static>>,
    clip: &Clip,
    pr: &PianoRollState,
    grid: &Grid,
    lane_h: usize,
    focused: bool,
    snap: &TransportSnapshot,
    hits: &mut HitMap,
) -> Option<LanePicture> {
    let lanes = clip.lanes();
    if lane_h < 2 {
        return None;
    }
    let index = pr.automation_lane.min(lanes.len() - 1);
    let kind = clip.lane_at(index, pr.cursor_note);
    let active = focused && pr.automation_focus;
    let bar_rows = lane_h - 1;

    // The label: what the lane shows, in the keys' column, and past the
    // grid's edge what it reads — the velocity under the cursor — which of
    // how many lanes it is and, with the keys, the keys.
    let kw = grid.key_w.saturating_sub(1);
    let (name, reading, keys) = match kind {
        LaneKind::Velocity => (
            "vel".to_string(),
            // A walk of the clip's notes once a frame, as each pitch row
            // of the grid above already makes.
            format!(" {}", clip.velocity_words(&pr.velocity_targets(clip))),
            " \u{00b7} kj set",
        ),
        LaneKind::Control(stream) => {
            let value = clip.control_value_at_column(stream, pr.column, pr.column_count.max(1));
            let value = value.map_or(" \u{2014}".to_string(), |v| format!(" {v}"));
            // The key-pressure lane names its key beside the reading: the
            // name column is too narrow to keep it.
            let key = if stream.kind == 0xA0 { format!(" {}", phosphor_midi::note::note_name(stream.cc)) } else { String::new() };
            (stream.label(), key + &value, " \u{00b7} kj draw \u{00b7} d clear")
        }
    };
    let name = phosphor_app::state::elide_right(&name, kw);
    let name_style = if active { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::dim() };
    let reading_style = if active { theme::amber() } else { theme::dim() };
    lines.push(Line::from(vec![
        Span::styled(format!("{name:>kw$} "), name_style),
        Span::styled("\u{2502}", theme::border_style()),
        Span::styled(reading, reading_style),
        Span::styled(if active { keys } else { "" }, theme::dim()),
        Span::styled(format!(" \u{00b7} [ ] {}/{}", index + 1, lanes.len()), theme::dim()),
    ]));

    let col_count = pr.column_count.max(1);
    let win = &grid.win;
    let cursor = win.span(pr.column);
    // The playhead's cells, for the same vertical line the note grid draws.
    let play = clip.content_position(snap.position_ticks).filter(|_| snap.playing).and_then(|pos| {
        win.span(((pos * col_count as i64) / clip.content_ticks()) as usize)
    });
    let window = crate::pixels::on();
    let (cells, marks) = match kind {
        LaneKind::Velocity => {
            let marks = window.then(|| {
                let mut stems = Vec::new();
                let marking = each_stem(clip, pr, grid, |at, velocity, held| stems.push((at, velocity, held)));
                stems.iter_mut().for_each(|s| s.2 = marking && !s.2);
                LaneMarks::Stems(stems)
            });
            (velocity_cells(clip, pr, grid, bar_rows), marks)
        }
        LaneKind::Control(stream) => {
            // A value a cell: the column the cell starts on.
            let values: Vec<Option<u8>> =
                (0..win.cells).map(|x| clip.control_value_at_column(stream, win.col_at(x), col_count)).collect();
            let cells = control_cells(&values, bar_rows);
            (cells, window.then_some(LaneMarks::Bars(values)))
        }
    };
    let picture = marks.map(|marks| LanePicture { area: Rect::new(grid.x, grid.y + 1, win.cells as u16, bar_rows as u16), marks });
    let within = |span: Option<(usize, usize)>, x: usize| span.is_some_and(|(a, b)| (a..b).contains(&x));

    for (r, row) in cells.into_iter().enumerate() {
        let y = grid.y + 1 + r as u16;
        hits.add(
            Rect::new(grid.x, y, win.cells as u16, 1),
            Target::LaneRow { first: win.first as u16, cols: win.cols as u16, value: lane_value(r, bar_rows) },
        );
        let mut spans: Vec<Span> = Vec::with_capacity(win.cells + 2);
        spans.push(Span::styled(" ".repeat(grid.key_w), theme::bg()));
        spans.push(Span::styled("\u{2502}", theme::border_style()));
        // Merge equal cells into runs.
        let mut text = String::new();
        let mut cur = Style::default().bg(theme::bg_val());
        for (x, (ch, fg)) in row.into_iter().enumerate() {
            let bg = if within(play, x) {
                theme::playhead_bg()
            } else if within(cursor, x) && active {
                theme::col_highlight_bg()
            } else {
                theme::bg_val()
            };
            let s = Style::default().fg(fg).bg(bg);
            if s != cur && !text.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut text), cur));
            }
            cur = s;
            text.push(ch);
        }
        if !text.is_empty() {
            spans.push(Span::styled(text, cur));
        }
        lines.push(Line::from(spans));
    }
    picture
}

/// Each note's stem in sight: `each(at, velocity, held)`, where it stands
/// across the lane in cells, how loud it is, and whether it is among the
/// highlighted notes. Answers whether notes are highlighted at all. The
/// one walk the stems' cells and a window's pixels both draw.
fn each_stem(clip: &Clip, pr: &PianoRollState, grid: &Grid, mut each: impl FnMut(f64, u8, bool)) -> bool {
    let (scroll, visible) = grid.win.fracs(pr.column_count);
    let note_w = grid.win.cells;
    let clip_len = clip.content_ticks().max(1);
    // The highlighted notes once a frame — the set it carries, or its
    // rectangle's — as a flag a note.
    let marking = pr.has_highlights();
    let mut held_notes = vec![false; clip.notes.len()];
    if marking {
        pr.highlighted_notes(clip).into_iter().for_each(|i| held_notes[i] = true);
    }
    for (n, &held) in clip.notes.iter().zip(&held_notes) {
        let at = (n.start_frac(clip_len) - scroll) / visible;
        if (0.0..1.0).contains(&at) {
            each(at * note_w as f64, n.velocity, held);
        }
    }
    marking
}

/// How many eighths of a row a velocity's stem stands in a lane `rows`
/// tall: never none, so the softest note still shows a stem — a blank
/// cell means no note, not a quiet one.
fn stem_eighths(velocity: u8, rows: usize) -> usize {
    let whole = rows * 8;
    ((usize::from(velocity) * whole + 63) / 127).clamp(1, whole)
}

/// The velocity lane's cells, top row first: a stem at the cell where each
/// note starts, as tall as it is loud — the loudest where notes start
/// together. Highlighted notes' stems are bright and the rest dim while
/// notes are highlighted, for those are what an edit reaches.
fn velocity_cells(clip: &Clip, pr: &PianoRollState, grid: &Grid, rows: usize) -> Vec<Vec<(char, Color)>> {
    let note_w = grid.win.cells;
    // Each cell's tallest stem, and whether a highlighted note is in it.
    let mut stems: Vec<Option<(usize, bool)>> = vec![None; note_w];
    let marking = each_stem(clip, pr, grid, |at, velocity, held| {
        let x = (at as usize).min(note_w.saturating_sub(1));
        let eighths = stem_eighths(velocity, rows);
        if let Some(cell) = stems.get_mut(x) {
            let (was, was_held) = cell.unwrap_or((0, false));
            *cell = Some((was.max(eighths), was_held || held));
        }
    });
    (0..rows)
        .map(|r| {
            let below = (rows - 1 - r) * 8;
            stems
                .iter()
                .map(|stem| match *stem {
                    Some((eighths, held)) if eighths > below => {
                        let top = eighths <= below + 8;
                        let ch = if top && eighths < below + 8 { EIGHTHS[eighths - below] } else { '\u{2588}' };
                        let fg = if marking && !held {
                            theme::dim_val()
                        } else if top {
                            theme::amber_bright_val()
                        } else {
                            theme::amber_val()
                        };
                        (ch, fg)
                    }
                    _ => (' ', theme::dim_val()),
                })
                .collect()
        })
        .collect()
}

/// A controller lane's cells, top row first, from a value a cell: each
/// filled up to its value, held from the last point — the same rule
/// playback and editing use, so the bars show what the instrument will
/// hear.
fn control_cells(values: &[Option<u8>], rows: usize) -> Vec<Vec<(char, Color)>> {
    (0..rows)
        .map(|r| {
            // Top row is the highest value band; bottom row the lowest.
            let band_hi = 127 - (r * 128 / rows) as u8;
            let band_lo = 127u8.saturating_sub(((r + 1) * 128 / rows) as u8);
            values
                .iter()
                .map(|value| match *value {
                    // The value's own band: a cap.
                    Some(v) if v >= band_lo && v <= band_hi => ('\u{2584}', theme::amber_bright_val()),
                    Some(v) if v >= band_lo => ('\u{2588}', theme::amber_val()),
                    _ => (' ', theme::dim_val()),
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click on a row sets a value whose stem tops out on that very row,
    /// at every height the lane can be drawn.
    #[test]
    fn a_clicked_row_is_where_the_stem_tops_out() {
        for rows in 1..=8 {
            for r in 0..rows {
                let eighths = stem_eighths(lane_value(r, rows), rows);
                let top_row = rows - 1 - (eighths - 1) / 8;
                assert_eq!(top_row, r, "{rows} rows: row {r} drew its top on row {top_row}");
            }
        }
    }

    /// The same for a controller's bars: a clicked row's value caps that
    /// row.
    #[test]
    fn a_clicked_row_is_where_the_bar_caps() {
        for rows in 1..=8 {
            for r in 0..rows {
                let v = lane_value(r, rows);
                let band_hi = 127 - (r * 128 / rows) as u8;
                let band_lo = 127u8.saturating_sub(((r + 1) * 128 / rows) as u8);
                assert!((band_lo..=band_hi).contains(&v), "{rows} rows: {v} is not row {r}'s");
            }
        }
    }

    /// The lane never takes the grid's last rows in a roll that can spare
    /// them, and never shrinks below a label and two bars.
    #[test]
    fn the_lane_leaves_the_grid_its_rows() {
        assert_eq!(lane_rows(20, true), 6);
        assert_eq!(lane_rows(9, true), 4);
        assert_eq!(lane_rows(7, true), 3);
        assert_eq!(lane_rows(20, false), 0);
        assert!(roll_rows(7, true, true) >= 1);
    }
}
