//! UI rendering: the piano roll — the overview strip, the column or bar
//! numbers, the note grid and the lane under it.
//!
//! Where the grid's columns fall is the roll's window (`RollWindow`,
//! from its zoom and its start): every part drawn here, the lane, the
//! sparks and the hit map all place by that one mapping, so what is
//! clicked is what is drawn at every zoom.

use phosphor_app::state::RollWindow;

use super::*;

/// The keys' column: a drum kit's sounds are named — `kick 3`, `BD` — in
/// a wider one than a note name needs.
pub(super) fn key_width(kit: bool) -> usize {
    if kit { 9 } else { 6 }
}

pub(super) fn render_piano_roll(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 { return; }

    let track = match nav.active_clip_track() {
        Some(t) => t,
        None => {
            frame.render_widget(Paragraph::new(Span::styled("  select a track", theme::dim())), area);
            return;
        }
    };
    let clip = nav.active_clip();
    let notes = clip.map(|c| c.notes.as_slice()).unwrap_or(&[]);
    // A looped clip's roll is one time round: edits there play in every
    // repeat.
    let clip_len = clip.map(|c| c.content_ticks().max(1)).unwrap_or(1);
    let pattern = clip.is_some_and(crate::state::Clip::is_pattern);
    let tc = theme::track_color(track.color_index);
    let glow = super::key_glow::KeyGlow::of(nav, track, clip, snap);
    // Where in the clip the playhead is, when sounding notes glow there.
    let sounding_at = super::motion::sparks::glow_at(nav, snap, clip);

    let pr = &nav.clip_view.piano_roll;
    let focused = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll;
    let in_row_mode = focused && pr.focus == PianoRollFocus::Row;
    let kit = track.drum_kit();
    let key_w = key_width(kit.is_some());
    let column_count = pr.column_count.max(1);
    // The grid's full width: the strip takes all of it, whatever the zoom
    // trims off the grid to keep its columns whole cells.
    let grid_w = w.saturating_sub(key_w + 1);
    let win = pr.time_window(grid_w);
    let note_w = win.cells;
    let (scroll_frac, visible_frac) = win.fracs(column_count);
    let grid_x = area.x + key_w as u16 + 1;

    let mut lines: Vec<Line> = Vec::new();

    // The whole clip, the window boxed on it.
    if super::roll_overview::rows(h) > 0 {
        let rect = Rect { height: 1, ..area };
        lines.push(super::roll_overview::line(nav, clip, &win, grid_w, key_w, rect, tc, hits));
    }

    // The lane — velocity or a controller — when open, takes a strip off
    // the bottom: one label row and a few bar rows. It shares the column
    // grid above it to the cell — see `roll_lane`.
    let lane_open = pr.automation_open && clip.is_some();
    let lane_h = roll_lane::lane_rows(h, lane_open);
    let rows_for_notes = roll_lane::roll_rows(h, focused, lane_open);

    if roll_lane::header_row(h, focused, lane_open) {
        // Its numbers are the columns' own: a click there is the column.
        let y = area.y + lines.len() as u16;
        let row = Rect::new(grid_x, y, (win.cells as u16).min(area.right().saturating_sub(grid_x)), 1);
        hits.add(row, Target::RollHeader { first: win.first as u16, cols: win.cols as u16 });
        lines.push(header_line(nav, clip, notes, &win, key_w, snap));
    }

    let clip_start = clip.map_or(0, |c| c.start_tick);
    let gridlines = gridlines(nav, clip_start, &win);

    // The chord track under the roll: for each cell, the chord in force
    // there — its tones and its scale as pitch-class masks, the song key's
    // scale where there is no chord — worked out once per frame, so a row
    // asks one bit per cell. Only on an instrument whose notes are pitches:
    // a drum kit's rows are sounds. A wingman on the track tints by what
    // its source sounds instead — the chord tones only, as heard and as
    // the keys to press — so the player sees where its chords change.
    let cell_tick = |x: usize| {
        let frac = scroll_frac + (x as f64 + 0.5) / note_w as f64 * visible_frac;
        clip_start + (frac * clip_len as f64) as i64
    };
    let harmony: Vec<(u16, u16)> = if clip.is_some() && nav.wingman.view().lit {
        (0..note_w).map(|x| (nav.wingman.tones_at(nav, cell_tick(x)), 0)).collect()
    } else if clip.is_some() && !nav.chord_map.nothing_to_follow() && track.follow_refusal().is_none() {
        (0..note_w)
            .map(|x| {
                let tick = cell_tick(x);
                (nav.chord_map.at(tick).map_or(0, |c| c.tones), nav.chord_map.scale_at(tick))
            })
            .collect()
    } else {
        Vec::new()
    };

    // The notes in the window, found once by the shared start-order search
    // rather than walked whole on every pitch row: a 64-bar clip zoomed to
    // a bar reads the bar's notes.
    let in_view: Vec<usize> = match clip {
        Some(c) => {
            let from = (win.first as i128 * clip_len as i128 / column_count as i128) as i64;
            let to = ((win.first + win.cols) as i128 * clip_len as i128 / column_count as i128) as i64;
            phosphor_app::state::note_order::with_order(nav, c, |order| order.sounding_in(notes, from, to.max(from + 1)).collect())
        }
        None => Vec::new(),
    };
    // The notes the highlight holds, marked once a frame and drawn as a
    // selection is — so a highlight a tool narrowed ("select by") shows
    // which of the notes inside it are its own.
    let held: Vec<bool> = match clip {
        Some(c) if !pr.edit_mode && pr.has_highlights() => {
            let mut marks = vec![false; notes.len()];
            for i in pr.highlighted_notes(c) {
                marks[i] = true;
            }
            marks
        }
        _ => Vec::new(),
    };

    // The rows the window holds, lowest first: every pitch, or folded, the
    // key's and the clip's own. Short at the top of the range, where the
    // rows above are drawn blank.
    let window: Vec<u8> = pr.window(rows_for_notes).collect();
    let (shown_lo, shown_hi) = (window.first().copied().unwrap_or(0), window.last().copied().unwrap_or(127));
    let (beyond_below, beyond_above) = glow.beyond(shown_lo, shown_hi);
    // Folded, a row outside the key holds a note — named in the warning
    // colour, so the out-of-key note is seen rather than hidden.
    let key_mask = nav.chords.key().filter(|_| pr.rows != phosphor_app::state::ALL_ROWS).map_or(0x0FFF, |k| k.mask());
    // Each pitch's row, for the sparks drawn over the roll afterwards.
    let first_row_y = area.y + lines.len() as u16;
    let mut row_of = [u16::MAX; 128];
    let cursor_cells = win.span(pr.column).filter(|_| focused);
    // The cells a note is drawn in, mapped from the clip to the window —
    // one rule for the notes, their handles and the ghosts behind them.
    let note_cells = |n: &phosphor_core::clip::NoteSnapshot| {
        let rel_start = (n.start_frac(clip_len) - scroll_frac) / visible_frac;
        let rel_end = ((n.end_tick() as f64 / clip_len as f64) - scroll_frac) / visible_frac;
        if rel_end <= 0.0 || rel_start >= 1.0 {
            return None;
        }
        let sx = ((rel_start.max(0.0) * note_w as f64) as usize).min(note_w.saturating_sub(1));
        let ex = ((rel_end * note_w as f64) as usize).max(sx + 1).min(note_w);
        let place = (rel_start * note_w as f64, rel_end * note_w as f64);
        Some(NoteCells { sx, ex, start_shown: rel_start >= 0.0, end_shown: rel_end <= 1.0, place })
    };
    // Where the playhead is across the grid, in cells, while it is on it:
    // round the loop with the repeats, on a looped clip.
    let playhead = clip.filter(|_| snap.playing).and_then(|clip| {
        let pos = clip.content_position(snap.position_ticks)?;
        let rel = (pos as f64 / clip.content_ticks() as f64 - scroll_frac) / visible_frac;
        (0.0..1.0).contains(&rel).then_some(rel * note_w as f64)
    });
    // The highlighted columns (Shift+h/l), as far as they are on screen.
    let highlight = pr.highlight_range().map(|(s, e)| {
        let x0 = win.x_of(s).clamp(0, note_w as i64) as usize;
        let x1 = win.x_of(e + 1).clamp(0, note_w as i64) as usize;
        let x1 = if e >= win.first && s < win.first + win.cols { x1.max(x0 + 1).min(note_w) } else { x1 };
        (x0, x1)
    });
    // The roll in full resolution, in a window: gathered as the rows are
    // drawn, from the very cells and styles they are drawn with.
    let mut picture = crate::pixels::on().then(|| super::roll_pixels::Roll::new(note_w));
    // Each row's cells a note is drawn in, and the short notes whose handle
    // is the cell after them, for the handles laid once the row is drawn —
    // made once a frame, cleared a row.
    let mut noted = vec![false; note_w];
    let mut short_ends: Vec<(usize, usize)> = Vec::new();
    for row in 0..rows_for_notes {
        let Some(&note) = window.get(rows_for_notes - 1 - row) else {
            lines.push(Line::from(Span::styled(" ".repeat(w), theme::bg())));
            continue;
        };
        row_of[usize::from(note & 0x7F)] = row as u16;
        // Where a click finds the row's key, its cells and its notes.
        let y = area.y + lines.len() as u16;
        hits.add(Rect::new(area.x, y, key_w as u16, 1), Target::PianoKey(KeyRoom::Roll, note));
        hits.add(
            Rect::new(grid_x, y, note_w as u16, 1),
            Target::RollRow { pitch: note, first: win.first as u16, cols: win.cols as u16 },
        );
        let is_cur = focused && note == pr.cursor_note;
        let black = is_black_key(note);

        let row_highlighted = pr.is_row_highlighted(note);

        let row_bg = if row_highlighted && is_cur {
            theme::selection_cursor_bg()
        } else if row_highlighted {
            theme::selection_bg()
        } else if is_cur {
            theme::piano_cursor_bg()
        } else if black {
            theme::piano_black_bg()
        } else {
            theme::piano_white_bg()
        };
        let key_fg = if key_mask & (1 << (note % 12)) == 0 {
            theme::rec_active_val()
        } else if is_cur {
            theme::amber_bright_val()
        } else if note % 12 == 0 || row_highlighted {
            // On a selected row the label is written on the amber tint,
            // where only normal text keeps AA.
            theme::normal_val()
        } else {
            theme::dim_val()
        };

        // A key whose note sounds lights up, over whatever it was.
        let (key_bg, key_fg) = glow.colours(note, tc).unwrap_or((row_bg, key_fg));
        let mut spans: Vec<Span> = Vec::new();
        let label = match kit {
            Some(kit) => super::sequencer_labels::key_label(note, kit, key_w - 1),
            None => phosphor_app::format::note_name(note),
        };
        let mut key_text = format!("{label:>kw$} ", kw = key_w - 1);
        // A note played on a key the wingman's track is sounding, or on one
        // of its notes an octave away: in tune, marked in the key's first
        // cell, which a note name leaves blank (see `KeyGlow::mark`).
        // Wingman keys lit off the rows shown: an arrow on the edge row
        // points to them, rather than them going unseen.
        let edge = if note == shown_hi && beyond_above {
            Some("\u{25B2}")
        } else if note == shown_lo && beyond_below {
            Some("\u{25BC}")
        } else {
            None
        };
        if let Some(mark) = glow.mark(note).or(edge).filter(|_| key_text.starts_with(' ')) {
            key_text.replace_range(..1, mark);
        }
        spans.push(Span::styled(key_text, Style::default().fg(key_fg).bg(key_bg)));
        spans.push(Span::styled("\u{2502}",
            if note % 12 == 0 { Style::default().fg(theme::grid_major()).bg(theme::bg_val()) }
            else { theme::border_style() }));
        let mut gr = vec![(' ', Style::default().fg(theme::dim_color_val()).bg(row_bg)); note_w];

        for &(x, ch, fg) in &gridlines {
            gr[x] = (ch, Style::default().fg(fg).bg(row_bg));
        }
        if !is_cur && !row_highlighted {
            let class = 1u16 << (note % 12);
            for (cell, &(tones, scale)) in gr.iter_mut().zip(&harmony) {
                if tones & class != 0 {
                    cell.1 = cell.1.bg(theme::chord_tone_bg());
                } else if scale & class != 0 {
                    cell.1 = cell.1.bg(theme::scale_tone_bg());
                }
            }
        }

        if let Some((x0, x1)) = highlight {
            for cell in gr.iter_mut().take(x1).skip(x0) {
                let fg = cell.1.fg.unwrap_or(theme::dim_val());
                cell.1 = Style::default().fg(fg).bg(theme::selection_bg());
            }
        }

        // The column cursor.
        if let Some((x0, x1)) = cursor_cells {
            let col_bg = if in_row_mode && is_cur {
                theme::col_row_bg()
            } else if pr.is_highlighted(pr.column) {
                theme::selection_cursor_bg()
            } else {
                theme::col_highlight_bg()
            };
            for cell in gr.iter_mut().take(x1).skip(x0) {
                let fg = cell.1.fg.unwrap_or(theme::dim_val());
                cell.1 = Style::default().fg(fg).bg(col_bg);
            }
        }

        // The notes, mapped from the clip to the window.
        let base_note_style = Style::default().fg(tc).bg(
            if is_cur { theme::piano_cursor_bg() } else { row_bg }
        ).add_modifier(Modifier::BOLD);
        let in_edit = pr.edit_mode;
        if let Some(p) = picture.as_mut() {
            p.grounds(row, &gr);
        }
        // Ghosts first, so real notes paint over them: what the MIDI rack
        // will actually play, faint, behind what was played. A shaded block
        // rather than the full one, so a ghost can never be mistaken for a
        // note the cursor could land on.
        for g in nav.ghost_notes.iter().filter(|g| g.note == note) {
            let Some(NoteCells { sx, ex, place, .. }) = note_cells(g) else { continue };
            // At 20%, fainter than a muted note's 30%, so the two never
            // share a colour.
            let ghost_style = base_note_style.fg(theme::dim_color(tc, 20));
            if let Some(p) = picture.as_mut() {
                p.ghost(row, place, theme::dim_color(tc, 20));
            }
            for cell in gr.iter_mut().take(ex).skip(sx) {
                *cell = ('\u{2592}', ghost_style);
            }
        }
        noted.fill(false);
        short_ends.clear();
        for &ni in in_view.iter().filter(|&&ni| notes[ni].note == note) {
            let n = &notes[ni];
            let sounding = sounding_at.is_some_and(|at| (n.start_tick..n.end_tick()).contains(&at));
            let note_style = if in_edit && ni == pr.edit_cursor {
                // Edit cursor — bright highlight
                Style::default().fg(theme::glow().cursor_note).bg(theme::amber_val()).add_modifier(Modifier::BOLD)
            } else if (in_edit && pr.edit_selected.contains(&ni)) || held.get(ni).copied().unwrap_or(false) {
                // Selected note — tinted highlight
                let g = theme::glow();
                Style::default().fg(g.selected_note).bg(g.selected_note_bg).add_modifier(Modifier::BOLD)
            } else if n.muted {
                // A muted note is still on the page but out of the mix:
                // darker than the softest sounding note can ever be, so
                // the eye separates "quiet" from "silenced". At 30% it
                // still reads as a mark (3:1), struck through.
                base_note_style.fg(theme::dim_color(tc, 30)).add_modifier(Modifier::CROSSED_OUT)
            } else if sounding {
                // Sounding now: in the glow, whatever its velocity.
                base_note_style.fg(super::motion::sparks::glow_colour())
            } else {
                // Velocity is the note's brightness: a ghost note reads
                // faint, an accent reads hot, and a clip's dynamics are
                // visible at a glance instead of hiding in a byte. The
                // floor keeps the quietest note findable on screen.
                // A pattern clip's notes are greyed — read, not edited here —
                // at one even level, above a muted note's 30%.
                let brightness = if pattern { 50 } else { 45 + (n.velocity as u16 * 55) / 127 };
                base_note_style.fg(theme::dim_color(tc, brightness))
            };
            let Some(NoteCells { sx, ex, start_shown, end_shown, place }) = note_cells(n) else { continue };
            let note_len = ex - sx;
            hits.add(Rect::new(grid_x + sx as u16, y, note_len as u16, 1), Target::Note(ni));
            // Its edges, where they are on screen: the handles a drag
            // resizes it by, over the middle that moves it.
            let (start_cells, end_cells) = note_handles(note_len);
            if start_cells > 0 && start_shown {
                hits.add(Rect::new(grid_x + sx as u16, y, start_cells as u16, 1), Target::NoteStart(ni));
            }
            if end_cells > 0 && end_shown {
                hits.add(Rect::new(grid_x + (ex - end_cells) as u16, y, end_cells as u16, 1), Target::NoteEnd(ni));
            }
            // A note too short to spare a handle is stretched from the
            // cell just after it — once the row is drawn, and only where
            // no note was drawn in that cell.
            if note_len <= SHORT_NOTE_CELLS && end_shown && ex < note_w {
                short_ends.push((ni, ex));
            }
            noted[sx..ex].fill(true);
            // A note left to chance is drawn in a light shade, still at
            // its velocity's brightness: there, but not for certain. A
            // muted note keeps its solid, darkened, struck-through body.
            let body = if n.chance < phosphor_core::chance::ALWAYS && !n.muted { '\u{2591}' } else { '\u{2588}' };
            if let Some(p) = picture.as_mut() {
                let emphasis = (note_style.bg != base_note_style.bg).then_some(note_style.bg).flatten();
                p.note(row, place, note_style, emphasis, body != '\u{2588}', sounding && !n.muted);
            }
            for (j, cell) in gr.iter_mut().take(ex).skip(sx).enumerate() {
                if j == 0 || (note_len > 2 && j == note_len - 1) {
                    *cell = ('\u{2502}', Style::default().fg(row_bg).bg(note_style.fg.unwrap_or(tc)));
                } else {
                    *cell = (body, note_style);
                }
            }
        }
        for &(ni, x) in short_ends.iter().filter(|&&(_, x)| !noted[x]) {
            hits.add(Rect::new(grid_x + x as u16, y, 1, 1), Target::NoteEnd(ni));
        }

        // Playhead — vertical line showing current transport position
        if let Some(x) = playhead.map(|at| at as usize).filter(|&x| x < note_w) {
            let (ch, _) = gr[x];
            gr[x] = (ch, Style::default().fg(theme::playhead_fg()).bg(theme::playhead_bg()));
        }

        // Merge grid cells into spans
        let mut text = String::new();
        let mut cur_s = Style::default().fg(theme::dim_val()).bg(row_bg);
        for (ch, s) in gr {
            if s == cur_s { text.push(ch); }
            else {
                if !text.is_empty() { spans.push(Span::styled(std::mem::take(&mut text), cur_s)); }
                cur_s = s; text.push(ch);
            }
        }
        if !text.is_empty() { spans.push(Span::styled(text, cur_s)); }

        lines.push(Line::from(spans));
    }

    let lane_picture = clip.filter(|_| lane_open).and_then(|clip| {
        let grid = roll_lane::Grid { key_w, win, x: grid_x, y: area.y + lines.len() as u16 };
        roll_lane::append_lane(&mut lines, clip, pr, &grid, lane_h, focused, snap, hits)
    });

    frame.render_widget(Paragraph::new(lines), area);

    // The sparks, over the grid the roll just drew.
    let grid = Rect::new(grid_x, first_row_y, note_w as u16, rows_for_notes as u16).intersection(area);
    let map = super::motion::sparks::RollMap { grid, row_of, clip_len, scroll_frac, visible_frac };
    let mut sparks = Vec::new();
    super::motion::sparks::draw_roll(frame.buffer_mut(), &map, nav, picture.is_some().then_some(&mut sparks));

    // In a window, the roll's picture, made once the sparks are on it so
    // they are drawn over the notes rather than as cells.
    if let Some(roll) = picture {
        let buf = frame.buffer_mut();
        let glow = sounding_at.is_some();
        let light = super::motion::beam::Lighting::of(nav, snap);
        let ms_per_col = super::roll_pixels::ms_per_column(nav, snap, clip_len, visible_frac, note_w);
        let at = super::roll_pixels::Marks { gridlines: &gridlines, playhead, highlight, sparks: &sparks, glow, light, ms_per_col };
        super::roll_pixels::add(buf, grid, &roll, &at);
        if let Some(lane) = lane_picture {
            super::roll_pixels::lane(buf, &lane, playhead);
        }
        if super::roll_overview::rows(h) > 0 {
            let strip = Rect { x: grid_x, width: grid_w as u16, height: 1, ..area };
            super::roll_overview::picture(buf, nav, clip, &win, strip, tc);
        }
    }

    // The wingman's chord over the top row's right end, on the overview
    // strip or the column numbers — never over a row of notes.
    if super::roll_overview::rows(h) > 0 || roll_lane::header_row(h, focused, lane_open) {
        super::wingman_panel::readout(frame, Rect { x: grid_x, width: note_w as u16, height: 1, ..area }, nav);
    }
}

/// Where a note is drawn on its row: its first cell, one past its last,
/// and whether its start and its end are inside the window (a note running
/// off either side is drawn to the edge, where it has no handle).
struct NoteCells {
    sx: usize,
    ex: usize,
    start_shown: bool,
    end_shown: bool,
    /// Its start and end across the grid in cells, between cells as well,
    /// for a window's picture of it.
    place: (f64, f64),
}

/// A note this many cells wide or narrower has no cell of its own to
/// spare for its end: the empty cell after it is its handle instead.
const SHORT_NOTE_CELLS: usize = 2;

/// How many of a note's `cells` resize it — from its start and from its
/// end — the rest moving it, as in every DAW: the last quarter, one cell
/// to three, stretches its end, and a note of five cells or more trims
/// its start from its first, keeping two or more to carry it by. A note
/// of one cell moves from it; its end is the cell after (see
/// [`SHORT_NOTE_CELLS`]).
pub(crate) fn note_handles(cells: usize) -> (usize, usize) {
    match cells {
        0 | 1 => (0, 0),
        2..=4 => (0, 1),
        _ => (1, cells.div_ceil(4).min(3)),
    }
}

/// The line over the grid: the record light or the cursor note's velocity
/// in the keys' column, then a number at every column while columns are
/// wide enough to carry one — the digits jump to them — and the song's bar
/// numbers once they are not.
fn header_line(nav: &NavState, clip: Option<&Clip>, notes: &[phosphor_core::clip::NoteSnapshot], win: &RollWindow, key_w: usize, snap: &TransportSnapshot) -> Line<'static> {
    let pr = &nav.clip_view.piano_roll;
    let mut spans: Vec<Span> = Vec::new();
    // Show recording indicator — or, in edit mode, the cursor note's
    // velocity, which is otherwise a byte with no face. A note left to
    // chance shows its chance instead: the rarer and stranger fact, and
    // the gutter holds one (the velocity is still its brightness).
    let kw = key_w - 1;
    if snap.recording {
        spans.push(Span::styled(format!("{:>kw$}", "\u{25CF}REC"), Style::default().fg(theme::rec_active_val()).add_modifier(Modifier::BOLD)));
        spans.push(Span::styled(" ", theme::bg()));
    } else if pr.edit_mode {
        let label = match notes.get(pr.edit_cursor) {
            Some(n) if n.chance < phosphor_core::chance::ALWAYS => format!("{:>4}%", n.chance),
            Some(n) => format!("v{:>4}", n.velocity),
            None => String::new(),
        };
        spans.push(Span::styled(format!("{label:>kw$}"), theme::amber()));
        spans.push(Span::styled(" ", theme::bg()));
    } else {
        spans.push(Span::styled(" ".repeat(key_w), theme::bg()));
    }
    spans.push(Span::styled("\u{2502}", theme::border_style()));
    let bright = theme::amber_bright().add_modifier(Modifier::BOLD);
    if let Some(col_w) = win.col_w().filter(|_| win.numbers_columns()) {
        // A number every column, or — once they would run together, past
        // column 99 — every second or fourth; the cursor's column always.
        let every = win.number_every();
        let mut row = String::new();
        let mut lit: Option<(usize, usize)> = None;
        for abs_col in win.first..win.first + win.cols {
            let x = (abs_col - win.first) * col_w;
            let label = (abs_col + 1).to_string();
            let numbered = abs_col % every == 0 || abs_col == pr.column;
            // Not over a number already written, nor past the grid's end.
            // The row is digits and spaces, so its length is its width.
            if numbered && row.len() <= x && x + label.len() <= win.cells {
                row.extend(std::iter::repeat_n(' ', x - row.len()));
                if abs_col == pr.column {
                    lit = Some((x, x + label.len()));
                }
                row.push_str(&label);
            }
        }
        match lit {
            Some((a, b)) => {
                spans.push(Span::styled(row[..a].to_string(), theme::dim()));
                spans.push(Span::styled(row[a..b].to_string(), bright));
                spans.push(Span::styled(row[b..].to_string(), theme::dim()));
            }
            None => spans.push(Span::styled(row, theme::dim())),
        }
        return Line::from(spans);
    }
    // Bar numbers where each bar starts, as many as fit without running
    // into the next; the cursor's bar bright.
    let Some(clip) = clip else { return Line::from(spans) };
    let bars = phosphor_app::state::ClipBars::new(&nav.tempo, clip.start_tick, clip.content_ticks(), pr.column_count);
    let (first_bar, last_bar) = (bars.bar_of(win.first), bars.bar_of(win.first + win.cols - 1));
    let cursor_bar = bars.bar_of(pr.column);
    let mut row: Vec<(char, bool)> = vec![(' ', false); win.cells];
    let mut free_from = 0usize;
    for bar in first_bar..=last_bar {
        let col = bars.column_of_bar(bar).max(win.first);
        let x = win.x_of(col).max(0) as usize;
        let label = bar.to_string();
        if x < free_from || x + label.len() > win.cells {
            continue;
        }
        for (i, ch) in label.chars().enumerate() {
            row[x + i] = (ch, bar == cursor_bar);
        }
        free_from = x + label.len() + 1;
    }
    let mut text = String::new();
    let mut lit = false;
    for (ch, on) in row {
        if on != lit && !text.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut text), if lit { bright } else { theme::dim() }));
        }
        lit = on;
        text.push(ch);
    }
    if !text.is_empty() {
        spans.push(Span::styled(text, if lit { bright } else { theme::dim() }));
    }
    Line::from(spans)
}

/// The gridlines over the window's columns, worked out once for every
/// row: the subdivisions of the grid, the song's beats over them and its
/// bar lines heavier still — asked of the tempo map at the clip's own place
/// in the song, so a clip in 3/4 or 7/8 shows its bars where they are.
/// Zoomed out, the finer lines give way to the coarser ones as they crowd
/// together, and the bar lines thin to every second or fourth bar.
fn gridlines(nav: &NavState, clip_start: i64, win: &RollWindow) -> Vec<(usize, char, Color)> {
    let pr = &nav.clip_view.piano_roll;
    let ppq = phosphor_core::transport::Transport::PPQ;
    let subs_per_beat = pr.grid.subdivisions_per_beat();
    let per_col = win.cells as f64 / win.cols.max(1) as f64;
    let per_beat = per_col * subs_per_beat;
    let per_bar = if pr.bar_columns > 0.0 { per_col * pr.bar_columns } else { per_beat * 4.0 };
    let bar_every = [1i64, 2, 4, 8, 16, 32, 64].into_iter().find(|k| per_bar * *k as f64 >= 3.0).unwrap_or(128);
    (win.first + 1..win.first + win.cols)
        .filter_map(|c| {
            // Drawn 1 cell before the column boundary so the thin stroke
            // visually aligns with the left edge of notes at this position.
            let x = (win.x_of(c).max(0) as usize).saturating_sub(1);
            if x >= win.cells {
                return None;
            }
            let tick = clip_start + (c as f64 * ppq as f64 / subs_per_beat).round() as i64;
            let at = nav.tempo.position(tick);
            if at.tick_in_beat == 0 && at.beat == 0 {
                (at.bar.rem_euclid(bar_every) == 0).then(|| (x, '\u{2502}', theme::grid_major()))
            } else if at.tick_in_beat == 0 {
                (per_beat >= 2.0).then(|| (x, '\u{2506}', theme::grid_minor()))
            } else {
                (per_col >= 2.0).then(|| (x, '\u{00B7}', theme::grid_dot()))
            }
        })
        .collect()
}
