//! UI rendering: a take's row in a comp's take lanes, under its track — a
//! header as wide as the track's, naming the take and what of the comp it
//! plays, beside its waveform across the comp on the song's window.
//!
//! The stretches the comp plays from this take are drawn as a clip is, in
//! the track's colour on its tint; the rest of the take is there, dim, to
//! choose from. The cursor is a column lit down the cursor's row, a running
//! swipe a band across it, and the brace the band every lane shows.

use phosphor_app::state::comp::Comp;

use super::kit::plot::braille_char;
use super::lanes::{brace_shown, lane_view, playhead_column, span_columns, wave_dots};
use super::*;

/// The row for take `take` of track `index`'s comp.
pub(super) fn render_take_row(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    index: usize,
    take: usize,
    snap: &TransportSnapshot,
    hits: &mut HitMap,
) {
    let Some(comp) = nav.take_comp(index) else { return };
    let (head, lane) = super::tracks::row_columns(frame, area);
    hits.add(head, Target::TakeHead(index, take));
    render_head(frame, head, nav, index, take, comp);
    hits.add(lane, Target::TakeLane(index, take));
    render_lane(frame, lane, nav, index, take, comp, snap);
}

/// The header: the take's name, what of the comp it plays, and its keys.
fn render_head(frame: &mut Frame, area: Rect, nav: &NavState, index: usize, take: usize, comp: Comp) {
    let Some(track) = nav.tracks.get(index) else { return };
    let w = usize::from(area.width);
    let tc = theme::track_color(track.color_index);
    let here = nav.focused_pane == Pane::Tracks && nav.take_lanes.row == take;
    let stretches = comp.stretches(&track.clips);
    let plays = stretches.iter().filter(|s| s.take == take).count();
    let heard = nav.take_lanes.hear == Some(take);
    let mark = if here { "\u{25B8}" } else { " " };
    let title = format!("{mark}take {}{}", take + 1, if heard { " \u{266A}" } else { "" });
    let title_style = if here { theme::btn_style(false, true, tc) } else { Style::default().fg(tc).bg(theme::bg_val()) };
    let missing = comp.takes(&track.clips).get(take).is_some_and(|t| t.pcm.is_none());
    let (said, ink) = if missing {
        (" missing", super::missing_style())
    } else if plays == stretches.len() {
        (" plays all", theme::normal())
    } else if plays == 0 {
        (" unused", theme::dim())
    } else if plays == 1 {
        (" plays 1 part", theme::normal())
    } else {
        (" plays parts", theme::normal())
    };
    let keys = if nav.take_lanes.swipe.is_some() && here {
        " \u{23CE} here \u{b7} esc"
    } else if w >= 20 {
        " \u{23CE} swipe \u{b7} s hear"
    } else {
        " \u{23CE} s"
    };
    let lines = vec![
        Line::from(Span::styled(title, title_style)),
        Line::from(Span::styled(said, ink)),
        Line::from(Span::styled(keys, theme::dim())),
    ];
    let lines: Vec<Line> = lines.into_iter().take(usize::from(area.height)).map(|l| fit_line(l, w)).collect();
    frame.render_widget(Paragraph::new(lines).style(theme::bg()), area);
}

/// The take's waveform across the comp, its stretches in the comp lit.
fn render_lane(frame: &mut Frame, area: Rect, nav: &NavState, index: usize, take: usize, comp: Comp, snap: &TransportSnapshot) {
    let Some(track) = nav.tracks.get(index) else { return };
    let (w, h) = (usize::from(area.width), usize::from(area.height));
    if w == 0 || h == 0 {
        return;
    }
    let view = lane_view(nav, snap);
    let mut grid: Vec<Vec<(char, Style)>> = vec![vec![(' ', theme::bg()); w]; h];
    super::lanes::draw_gridlines(&mut grid, &view, &nav.tempo, w);
    if let Some(step) = nav.lane_grid.filter(|_| nav.clip_snap) {
        super::lanes::draw_chosen_grid(&mut grid, &view, &nav.tempo, step, w);
    }
    if brace_shown(nav) {
        if let Some((a, b)) = span_columns(&view, nav.loop_editor.start, nav.loop_editor.end, w) {
            for row in &mut grid {
                for cell in &mut row[a..b] {
                    cell.1 = cell.1.bg(theme::loop_band());
                }
            }
        }
    }
    let tc = theme::track_color(track.color_index);
    let clips = &track.clips;
    // The stretches it plays, tinted as a clip is — and, a column each,
    // marked for the waveform's ink: one walk of the comp's pieces.
    let fill = theme::dim_color(tc, 30);
    let mut plays = vec![false; w];
    for s in comp.stretches(clips).iter().filter(|s| s.take == take) {
        if let Some((a, b)) = span_columns(&view, s.from, s.to, w) {
            plays[a..b].fill(true);
            for row in &mut grid {
                for cell in &mut row[a..b] {
                    cell.1 = cell.1.bg(fill);
                }
            }
        }
    }
    // The take as the comp would hear it end to end.
    let (start, end) = (comp.start(clips), comp.end(clips));
    if let Some(mut whole) = clips.get(comp.head).cloned() {
        whole.length_ticks = end - start;
        if let Some(a) = whole.audio.as_mut() {
            a.active = take;
            a.fades = phosphor_core::fade::ClipFades::NONE;
        }
        if let Some(audio) = whole.audio.as_ref() {
            let dots = wave_dots(&view, &whole, audio, w, h, &nav.tempo, &(None, None));
            let dim = theme::dim_color(tc, 45);
            for (r, row) in grid.iter_mut().enumerate() {
                for (x, cell) in row.iter_mut().enumerate() {
                    let bits = dots[r][x];
                    if bits != 0 {
                        let ink = if plays[x] { tc } else { dim };
                        *cell = (braille_char(bits), Style::default().fg(ink).bg(cell.1.bg.unwrap_or(theme::bg_val())));
                    }
                }
            }
        }
    }
    // The cursor's row: its column, and the swipe it is stretching.
    let here = nav.focused_pane == Pane::Tracks && nav.take_lanes.row == take && nav.track_cursor == index;
    if here {
        if let Some((from, to)) = nav.take_lanes.swiped() {
            if let Some((a, b)) = span_columns(&view, from, to.max(from + 1), w) {
                for row in &mut grid {
                    for cell in &mut row[a..b] {
                        cell.1 = cell.1.bg(theme::loop_band()).add_modifier(Modifier::BOLD);
                    }
                }
            }
        }
        let x = view.column(nav.take_lanes.cursor, w);
        if (0..w as i64).contains(&x) {
            for row in &mut grid {
                row[x as usize].1 = row[x as usize].1.bg(theme::col_row_bg());
            }
        }
    }
    if let Some(px) = playhead_column(&view, snap, w) {
        for row in &mut grid {
            let cell = &mut row[px];
            if super::kit::plot::is_braille(cell.0) {
                cell.1 = cell.1.fg(theme::amber_val());
            } else {
                *cell = ('\u{2502}', Style::default().fg(theme::amber_val()).bg(cell.1.bg.unwrap_or(theme::bg_val())));
            }
        }
    }
    frame.render_widget(Paragraph::new(super::cells::grid_to_lines(grid)), area);
}
