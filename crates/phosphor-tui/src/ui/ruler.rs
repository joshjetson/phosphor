//! UI rendering: the ruler — bar numbers and section names over the lanes,
//! and the strip of sections, tempo, signature and chord rows above them
//! while Space+T has it open.
//!
//! Everything is placed through the same [`LaneWindow`] the lanes draw
//! with, so a tempo change is drawn over the bar it happens in.

use super::*;
use phosphor_app::state::ruler::{self as ruler_edits, point_at, RulerRow};
use phosphor_app::state::elide_right;
use phosphor_core::tempo_map::bpm_words;

/// Rows the strip takes: one per ruler row when the terminal has room for
/// them, else one line with every kind of point on it.
pub(super) fn strip_height(nav: &NavState, screen_height: u16) -> u16 {
    match (nav.ruler.open, screen_height >= 24) {
        (false, _) => 0,
        (true, true) => RulerRow::ALL.len() as u16,
        (true, false) => 1,
    }
}

/// Rows the ruler takes under the strip: the bar numbers, and above them
/// the sections on a row of their own on a screen of [`SECTION_ROW_FROM`]
/// rows or more — unless the strip is open, whose own sections row says
/// the same.
pub(super) fn ruler_rows(nav: &NavState, screen_height: u16) -> u16 {
    if !nav.ruler.open && screen_height >= SECTION_ROW_FROM { 2 } else { 1 }
}

/// The screen height from which the sections get a row of their own. Lower,
/// that row is worth more to the clip view under the tracks — a step grid's
/// coaching line, a piano roll's octave — and the names sit on the bar
/// numbers instead.
const SECTION_ROW_FROM: u16 = 36;

// ── Bar numbers ──

/// The razor's ✂ in the header beside the bar numbers, ending before
/// column `until` (where `+ add` starts), lit while razor mode is on: a
/// click there is `t` on the lanes. Clear of the `²trk` at the left.
fn render_razor_button(frame: &mut Frame, header: Rect, until: u16, nav: &NavState, hits: &mut HitMap) {
    if until < header.x + 6 {
        return;
    }
    let rect = Rect { x: until - 2, width: 2, ..header };
    let style = if nav.razor.on { theme::amber_bright().add_modifier(Modifier::REVERSED) } else { theme::dim() };
    frame.render_widget(Paragraph::new(Span::styled("\u{2702} ", style)), rect);
    hits.add(rect, Target::Razor);
}

pub(super) fn render_ruler(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    // The sections' own row, when there is one; the names then stay off
    // the bar numbers, so each is said in one place.
    let named_above = area.height >= 2;
    if named_above {
        render_section_row(frame, Rect { height: 1, ..area }, nav, snap, hits);
    }
    let area = Rect { y: area.bottom().saturating_sub(1), height: area.height.min(1), ..area };
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(header_width(area.width)), Constraint::Length(1), Constraint::Min(4)])
        .split(area);

    let buf2_style = if nav.focused_pane == Pane::Tracks { theme::amber() } else { theme::dim() };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("\u{00B2}", buf2_style), // superscript 2
            Span::styled("trk", theme::dim()),
        ])),
        cols[0],
    );
    // A track is added from over the track headers, where a GUI puts its
    // plus: Space+A, as a button.
    let add = "+ add";
    let add_w = add.chars().count() as u16;
    let mut free_until = cols[0].right().saturating_sub(1);
    if cols[0].width >= add_w + 6 {
        let at = Rect { x: cols[0].right() - add_w - 1, width: add_w, ..cols[0] };
        frame.render_widget(Paragraph::new(Span::styled(add, theme::key_hint())), at);
        hits.add(at, Target::Action(SpaceAction::AddInstrument));
        free_until = at.x;
    }
    frame.render_widget(Paragraph::new(Span::styled("\u{2502}", theme::border_style())), cols[1]);
    render_razor_button(frame, cols[0], free_until, nav, hits);

    let w = cols[2].width as usize;
    if w == 0 {
        return;
    }
    let view = lane_view(nav, snap);
    let map = &nav.tempo;
    let mut cells: Vec<(char, Style)> = vec![(' ', theme::dim()); w];
    hits.add(cols[2], Target::Ruler);
    let at = |a: usize, b: usize| Rect { x: cols[2].x + a as u16, width: (b - a) as u16, ..cols[2] };

    // Bar numbers, as many as fit: every bar when there is room, every
    // second or fourth (and so on) when the lanes are zoomed out, and the
    // beats too when zoomed far enough in to aim at one. Bars are the
    // song's, so they renumber after a signature change.
    let cells_per_bar = (w as i64 / view.bars.max(1)).max(1);
    // The labels' spacing is worked from the bar's true width, a fraction
    // of a cell when zoomed out: rounded up to a whole cell it said four
    // bars had room for `105 ` where they had three and a half, and the
    // numbers ran into each other — `105109`.
    let bar_cells = w as f64 / view.bars.max(1) as f64;
    let widest = format!("{}", view.first_bar + view.bars).len() as f64 + 1.0;
    let every = [1i64, 2, 4, 8, 16, 32, 64, 128]
        .into_iter()
        .find(|&n| n as f64 * bar_cells >= widest)
        .unwrap_or(128);
    let show_beats = cells_per_bar >= 16;
    // Snap off, or a grid chosen for the lanes, is said where the eye is
    // while placing clips, for as long as it holds — a setting kept with
    // the song is never a hidden mode. A click on "snap off" snaps again,
    // as `#` does; one on the grid opens the list of grids. Auto, the
    // grid every song starts with, follows the zoom and says nothing.
    // On a narrow screen the short form — "#off", "1/8T" — so the bars
    // under it stay readable; the playhead's ▼ and the brace's edges show
    // through it wherever they fall.
    let narrow = w < 70;
    let tag = match (nav.clip_snap, nav.lane_grid) {
        (false, _) => Some((if narrow { "#off".to_string() } else { " snap off ".to_string() }, SpaceAction::ToggleSnap, theme::rec_active_val())),
        (true, Some(grid)) if narrow => Some((grid.label().to_string(), SpaceAction::LaneGrid, theme::amber_val())),
        (true, Some(grid)) => Some((format!(" grid {} ", grid.label()), SpaceAction::LaneGrid, theme::amber_val())),
        (true, None) => None,
    }
    .filter(|(words, ..)| w > words.chars().count());
    // A bar number the tag would cover is left out rather than cut in two:
    // `12` under the tag's edge read as a `1`, or as part of the tag.
    let numbers_end = w - tag.as_ref().map_or(0, |(words, ..)| words.chars().count());
    let mut beat = 0;
    for_each_line(&view, map, show_beats, |tick, bar| {
        let label = match bar {
            Some(bar) => {
                beat = 1;
                (bar % every == 0).then(|| ((bar + 1).to_string(), if bar % 4 == 0 { theme::normal() } else { theme::dim() }))
            }
            None => {
                beat += 1;
                Some((beat.to_string(), theme::dim()))
            }
        };
        let x = view.column(tick, w);
        if let (Some((text, style)), true) = (label, (0..w as i64).contains(&x)) {
            if x as usize + text.chars().count() <= numbers_end {
                put(&mut cells, x as usize, &text, style);
            }
        }
    });

    // The brace, exactly where it is: a band across the ruler with its two
    // edges marked, a column wide at the least, so a thirty-second shows.
    // Drawn over the numbers, which stay readable on it.
    let loop_focused = nav.loop_editor.active;
    let mut brace_at = None;
    if brace_shown(nav) {
        let (start, end) = (nav.loop_editor.start, nav.loop_editor.end);
        if let Some((a, b)) = span_columns(&view, start, end, w) {
            brace_at = Some((a, b));
            for cell in &mut cells[a..b] {
                cell.1 = Style::default().fg(theme::normal_val()).bg(theme::loop_band());
            }
            // The span drags the whole brace and each end drags itself.
            hits.add(at(a, b), Target::Brace(BracePart::Body));
            if view.column(start, w) >= 0 {
                hits.add(at(a, a + 1), Target::Brace(BracePart::Start));
            }
            if view.column(end, w) <= w as i64 {
                hits.add(at(b - 1, b), Target::Brace(BracePart::End));
            }
            // Its edges: the glow's while it is edited, record's red while
            // it is the punch — where a take starts and stops.
            let edges = if loop_focused {
                Some((theme::glow().brace, theme::glow().brace_end))
            } else {
                nav.punch.is_on().then(|| (theme::rec_active_val(), theme::rec_active_val()))
            };
            if let Some((open, close)) = edges {
                let edge = |c: Color| Style::default().fg(c).bg(theme::loop_band()).add_modifier(Modifier::BOLD);
                if view.column(start, w) >= 0 {
                    cells[a] = ('\u{258F}', edge(open));
                }
                if view.column(end, w) <= w as i64 {
                    cells[b - 1] = ('\u{2595}', edge(close));
                }
            }
            // While it is edited off the bar lines, where it is, in
            // positions: inside the band when it fits, else beside it.
            if loop_focused && !(nav.tempo.is_bar_line(start) && nav.tempo.is_bar_line(end)) {
                let words = nav.loop_editor.display(&nav.tempo);
                let n = words.chars().count();
                let x = if b - a >= n + 2 { Some(a + 1) } else if b + 1 + n <= w { Some(b + 1) } else { a.checked_sub(n + 1) };
                if let Some(x) = x {
                    put(&mut cells, x, &words, theme::amber_bright().add_modifier(Modifier::BOLD));
                    // A bar or beat number the words cut into goes whole,
                    // either side: "3.2" and a "5" after it read "3.25".
                    let mut after = x + n;
                    while after < w && cells[after].0.is_ascii_digit() {
                        cells[after].0 = ' ';
                        after += 1;
                    }
                    let mut before = x;
                    while before > 0 && cells[before - 1].0.is_ascii_digit() {
                        cells[before - 1].0 = ' ';
                        before -= 1;
                    }
                }
            }
        }
    }

    // The song's sections, named where they start, in their colours — and
    // the one the window opens in, at its left edge.
    if !named_above {
        for (i, p) in sections_shown(&view, map) {
            let x = view.column(p.tick, w).max(0) as usize;
            let style = Style::default().fg(theme::section_color(&p.name)).add_modifier(Modifier::BOLD);
            put(&mut cells, x, &p.name, style);
            if i < 10 {
                hits.add(at(x.min(w), (x + p.name.chars().count()).min(w)), Target::Section(i));
            }
        }
    }

    shade_cursor_column(&mut cells, &view, nav);
    if let Some(px) = playhead_column(&view, snap, w) {
        let cell = &mut cells[px];
        *cell = (if cell.0 == ' ' { '\u{25BC}' } else { cell.0 }, theme::amber());
    }

    if let Some((words, action, ground)) = tag {
        let n = words.chars().count();
        let style = Style::default().fg(theme::bg_val()).bg(ground).add_modifier(Modifier::BOLD);
        let playhead = playhead_column(&view, snap, w);
        for (x, ch) in (w - n..w).zip(words.chars()) {
            let mark = Some(x) == playhead || matches!(cells[x].0, '\u{258F}' | '\u{2595}');
            if !mark {
                cells[x] = (ch, style);
            }
        }
        hits.add(at(w - n, w), Target::Action(action));
    }

    frame.render_widget(Paragraph::new(Line::from(spans_of(cells))), cols[2]);
    if let Some((a, b)) = brace_at {
        brace_picture(frame.buffer_mut(), at(a, b), (cols[2].x, w), &view, nav);
    }
}

/// The brace in a window: its band from the very pixel its start falls on
/// to the one its end does, and its edges there, rather than a whole cell
/// either side — a sixteenth at a far zoom is a sliver, not a cell. The
/// cells it lies over stand on the ruler's own ground; the numbers and the
/// label stay words, drawn over it.
fn brace_picture(buf: &mut ratatui::buffer::Buffer, cells: Rect, (left, w): (u16, usize), view: &LaneWindow, nav: &NavState) {
    use crate::pixels::{self, Ink, Shape, Takes};
    let (start, end) = (nav.loop_editor.start, nav.loop_editor.end);
    let left = f32::from(left);
    let (x0, x1) = (left + view.place(start, w).max(0.0) as f32, left + (view.place(end, w) as f32).min(w as f32));
    let (y0, y1) = (f32::from(cells.y), f32::from(cells.y) + 1.0);
    let edges = if nav.loop_editor.active {
        Some((theme::glow().brace, theme::glow().brace_end))
    } else {
        nav.punch.is_on().then(|| (theme::rec_active_val(), theme::rec_active_val()))
    };
    pixels::add(buf, cells, Takes::Marks(&['\u{258F}', '\u{2595}']), |pen| {
        for x in cells.left()..cells.right() {
            pen.ground(x, cells.y, theme::bg_val());
        }
        let band = Ink::solid(theme::loop_band());
        pen.shape(Shape::Box { at: [x0, y0, x1.max(x0 + 0.05), y1], inset: 0.0, round: 0.0, hollow: 0.0, ink: band });
        if let Some((open, close)) = edges {
            if view.place(start, w) >= 0.0 {
                pen.shape(Shape::Line { at: [x0, y0, x0, y1], width: 2.0, ink: Ink::solid(open) });
            }
            if view.place(end, w) <= w as f64 {
                pen.shape(Shape::Line { at: [x1, y0, x1, y1], width: 2.0, ink: Ink::solid(close) });
            }
        }
    });
}

/// The sections over the bars: each name where its section starts, in its
/// colour, and a line in that colour under the rest of its bars, so where
/// a chorus ends reads without counting. The one the playhead is in is
/// lit. A song with no sections says how to add one.
fn render_section_row(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(header_width(area.width)), Constraint::Length(1), Constraint::Min(4)])
        .split(area);
    let tracks = nav.tracks.iter().filter(|t| t.is_live()).count();
    let head = elide_right(&format!(" TRACKS {tracks}"), usize::from(cols[0].width));
    frame.render_widget(Paragraph::new(Span::styled(head, theme::muted().add_modifier(Modifier::BOLD))), cols[0]);
    frame.render_widget(Paragraph::new(Span::styled("\u{2502}", theme::border_style())), cols[1]);
    // The row is the bar numbers' too, for their right-click menu; the
    // sections' names lie on top.
    hits.add(cols[2], Target::Ruler);

    let w = usize::from(cols[2].width);
    if w == 0 {
        return;
    }
    let view = lane_view(nav, snap);
    let map = &nav.tempo;
    if map.sections().is_empty() {
        let say = elide_right("no sections \u{00b7} space t adds them", w);
        frame.render_widget(Paragraph::new(Span::styled(say, theme::dim())), cols[2]);
        return;
    }
    let here = map.section_at(snap.position_ticks);
    let mut cells: Vec<(char, Style)> = vec![(' ', theme::dim()); w];
    for (i, p) in sections_shown(&view, map) {
        let colour = theme::section_color(&p.name);
        let a = view.column(p.tick, w).clamp(0, w as i64) as usize;
        let stop = map.section_stop(i).unwrap_or_else(|| view.end_tick());
        let b = view.column(stop, w).clamp(0, w as i64) as usize;
        let line = Style::default().fg(theme::clip_tint(colour, 55));
        for cell in cells.iter_mut().take(b).skip(a) {
            *cell = ('\u{2581}', line);
        }
        let lit = here == Some(i);
        let name = Style::default()
            .fg(if lit { colour } else { theme::dim_color(colour, 80) })
            .add_modifier(Modifier::BOLD);
        if a < w {
            cells[a] = ('\u{2595}', Style::default().fg(colour));
        }
        put(&mut cells, a + 1, &p.name, name);
        // The whole of its bars, name and line, is where a click jumps —
        // on the ten sections `'` and a digit reach.
        if i < 10 {
            let end = b.max(a + 1 + p.name.chars().count()).min(w);
            hits.add(Rect { x: cols[2].x + a as u16, width: end.saturating_sub(a) as u16, ..cols[2] }, Target::Section(i));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans_of(cells))), cols[2]);
}

// ── The strip ──

/// The strip's rows, one line each — or, in `area` one line high, all on
/// one line with their glyphs telling them apart. A row with nothing of
/// the player's on it says what it is for; the cursor's row names the
/// cursor's bar, and the cursor's column is lit through every row so
/// where `a` will land reads at a glance. Each row takes a click.
pub(super) fn render_ruler_strip(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    if area.height == 0 {
        return;
    }
    let ruler = &nav.ruler;
    let map = &nav.tempo;
    let rows: Vec<Vec<RulerRow>> = if area.height as usize >= RulerRow::ALL.len() {
        RulerRow::ALL.iter().map(|&r| vec![r]).collect()
    } else {
        vec![RulerRow::ALL.to_vec()]
    };
    for (i, drawn) in rows.iter().enumerate() {
        let line = Rect { y: area.y + i as u16, height: 1, ..area };
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(header_width(line.width)), Constraint::Length(1), Constraint::Min(4)])
            .split(line);
        // The header names the row the cursor is on when the rows share
        // a line, and its own row otherwise.
        let here = drawn.contains(&ruler.row);
        let name = if drawn.len() == 1 { drawn[0] } else { ruler.row };
        let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::dim() };
        let marker = if here { "\u{25B8}" } else { " " };
        let head = format!("{marker}{}", name.label());
        let mut spans = vec![Span::styled(head.clone(), style)];
        // The cursor's bar beside its row's name, where it fits.
        let bar = ruler_edits::at_words(map, ruler.cursor);
        let room = usize::from(cols[0].width).saturating_sub(head.chars().count() + 1);
        if here && room > bar.chars().count() {
            spans.push(Span::raw(" ".repeat(room - bar.chars().count())));
            spans.push(Span::styled(bar, theme::amber_bright()));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), cols[0]);
        frame.render_widget(Paragraph::new(Span::styled("\u{2502}", theme::border_style())), cols[1]);
        // The row's name picks the row, as its cells do.
        hits.add(cols[0], Target::Strip(name));

        let w = cols[2].width as usize;
        if w == 0 {
            continue;
        }
        hits.add(cols[2], Target::Strip(name));
        let view = lane_view(nav, snap);
        let mut cells: Vec<(char, Style)> = vec![(' ', theme::dim()); w];
        let mut labels = Vec::new();
        for &row in drawn {
            labels.extend(draw_row(&mut cells, &view, nav, row));
        }
        // Left to right, each label where its point is or just after the
        // one before it: two changes a column apart, or a tempo and a
        // signature on one bar of the folded line, both stay readable.
        labels.sort_by_key(|l| l.0);
        let mut free = 0;
        for (x, text, style) in labels {
            let at = x.max(free);
            put(&mut cells, at, &text, style);
            free = at + text.chars().count() + 1;
        }
        // A row with nothing of the player's on it says what it is for,
        // after whatever it shows; on the folded line, the cursor's row.
        if ruler_edits::row_is_bare(map, &nav.chords, name) && free < w {
            let help = elide_right(ruler_edits::row_help(name), w - free);
            put(&mut cells, free, &help, theme::dim());
        }
        draw_cursor(&mut cells, &view, nav, here);
        frame.render_widget(Paragraph::new(Line::from(spans_of(cells))), cols[2]);
    }
}

/// A label to write: the column its point is on, the text, its style.
type Label = (usize, String, Style);

/// The faint line a held tempo or signature draws on to the next change.
const HOLD: char = '\u{2508}';

/// `ch` from column `x` to the next point at `next` — or the window's edge
/// when there is none: a value read across the song, not only where it
/// starts. The labels are written over it after.
fn run_to_next(cells: &mut [(char, Style)], view: &LaneWindow, x: usize, next: Option<i64>, ch: char) {
    let w = cells.len();
    let to = next.map_or(w, |tick| view.column(tick, w).clamp(0, w as i64) as usize);
    for cell in cells.iter_mut().take(to).skip(x) {
        *cell = (ch, theme::dim());
    }
}

/// One row's points across the window: a section's name over a band of its
/// colour, `♩128` for a tempo, `7/8` for a signature, as labels for the
/// caller to lay out; a ramp's stretch is drawn straight into the cells, a
/// rising or falling line to the point it ramps to. What is in force at the
/// window's left edge is shown there, dimmed, so the row never reads blank
/// in the middle of a song.
fn draw_row(cells: &mut [(char, Style)], view: &LaneWindow, nav: &NavState, row: RulerRow) -> Vec<Label> {
    let w = cells.len();
    let map = &nav.tempo;
    let first = view.first_tick();
    let held = nav.ruler.held && nav.ruler.row == row;
    let point_style = |tick: i64| {
        if held && tick == nav.ruler.cursor {
            Style::default().fg(theme::rec_active_val()).add_modifier(Modifier::BOLD)
        } else {
            theme::amber()
        }
    };
    let mut labels = Vec::new();
    match row {
        RulerRow::Section => {
            for (i, p) in sections_shown(view, map) {
                let colour = theme::section_color(&p.name);
                let x = view.column(p.tick, w).max(0) as usize;
                let stop = map.section_stop(i).map_or(w, |s| view.column(s, w).clamp(0, w as i64) as usize);
                for cell in cells.iter_mut().take(stop).skip(x) {
                    *cell = ('\u{2581}', Style::default().fg(colour).bg(theme::bg_val()));
                }
                let style = if p.tick < first { theme::dim() } else { Style::default().fg(colour).add_modifier(Modifier::BOLD) };
                labels.push((x, p.name.to_string(), style));
            }
            if let Some(end) = map.end().filter(|&e| view.shows(e, e + 1)) {
                let x = view.column(end, w).max(0) as usize;
                labels.push((x, "end".to_string(), Style::default().fg(theme::rec_active_val()).add_modifier(Modifier::BOLD)));
            }
        }
        RulerRow::Tempo => {
            let points = map.tempos();
            let in_force = map.tempo_point_at(first);
            for (i, p) in points.iter().enumerate().skip(in_force) {
                if p.tick >= view.end_tick() {
                    break;
                }
                let x = view.column(p.tick, w).max(0) as usize;
                // A ramp's line and its arrow point the way it goes.
                let falls = points.get(i + 1).is_some_and(|next| next.centibpm < p.centibpm);
                // A ramp's slope, or a held tempo's level line, to the next
                // change: the value reads across the song, not only where
                // it starts.
                // A ramp with nothing after it to ramp to plays level.
                let ch = match (p.ramp && points.get(i + 1).is_some(), falls) {
                    (false, _) => HOLD,
                    (true, true) => '\u{2572}',
                    (true, false) => '\u{2571}',
                };
                run_to_next(cells, view, x, points.get(i + 1).map(|n| n.tick), ch);
                let ramp = match (p.ramp, falls) {
                    (false, _) => "",
                    (true, false) => "\u{2197}",
                    (true, true) => "\u{2198}",
                };
                let text = format!("\u{2669}{}{ramp}", bpm_words(p.centibpm));
                let style = if p.tick < first { theme::dim() } else { point_style(p.tick) };
                labels.push((x, text, style));
            }
        }
        RulerRow::Signature => {
            let in_force = map.meter_point_at(first);
            let meters = map.meters();
            for (i, p) in meters.iter().enumerate().skip(in_force) {
                if p.tick >= view.end_tick() {
                    break;
                }
                let x = view.column(p.tick, w).max(0) as usize;
                run_to_next(cells, view, x, meters.get(i + 1).map(|n| n.tick), HOLD);
                let style = if p.tick < first { theme::dim() } else { point_style(p.tick) };
                labels.push((x, p.sig.to_string(), style));
            }
        }
        RulerRow::Chords => {
            // While a progression is being picked, the row shows the song
            // as Enter would leave it, the stamped stretch lit.
            let stamped = nav.ruler.stamp.as_ref().map(|pick| {
                ruler_edits::stamp(&nav.chords, map, &pick.chords(), nav.ruler.cursor)
            });
            let (track, span) = match &stamped {
                Some((track, end, _)) => (track, Some((nav.ruler.cursor, *end))),
                None => (&nav.chords, None),
            };
            let points = track.points();
            let in_force = points.partition_point(|p| p.tick <= first).saturating_sub(1);
            for p in points.iter().skip(in_force) {
                if p.tick >= view.end_tick() {
                    break;
                }
                let x = view.column(p.tick, w).max(0) as usize;
                let style = if span.is_some_and(|(a, b)| p.tick >= a && p.tick < b) {
                    theme::amber_bright().add_modifier(Modifier::ITALIC)
                } else if p.tick < first || p.chord.is_none() {
                    theme::dim()
                } else {
                    point_style(p.tick)
                };
                labels.push((x, p.name(), style));
            }
        }
    }
    labels
}

/// The sections the window shows, with their indices: the one it opens
/// in, and every one that starts inside it. A song has a handful, so the
/// walk is over a handful.
fn sections_shown<'a>(
    view: &LaneWindow,
    map: &'a phosphor_core::tempo_map::TempoMap,
) -> impl Iterator<Item = (usize, &'a phosphor_core::tempo_map::SectionPoint)> {
    let (first, end) = (view.first_tick(), view.end_tick());
    let in_force = map.section_at(first);
    map.sections()
        .iter()
        .enumerate()
        .filter(move |(i, p)| p.tick >= first || Some(*i) == in_force)
        .take_while(move |(_, p)| p.tick < end)
}

/// The cursor: a lit cell on its row, over whatever is there. A point
/// under it is lit whole, so `d` and Enter show what they will take. On
/// the other rows its column is shaded, so the bar it is on reads through
/// them all.
fn draw_cursor(cells: &mut [(char, Style)], view: &LaneWindow, nav: &NavState, on_this_line: bool) {
    let ruler = &nav.ruler;
    if !on_this_line {
        return shade_cursor_column(cells, view, nav);
    }
    if !view.shows(ruler.cursor, ruler.cursor + 1) {
        return;
    }
    let x = view.column(ruler.cursor, cells.len()).max(0) as usize;
    let lit = Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD);
    let on_point = match ruler.row {
        RulerRow::Chords => ruler_edits::chord_index_at(&nav.chords, ruler.cursor).is_some(),
        row => point_at(&nav.tempo, row, ruler.cursor).is_some(),
    };
    let width = if on_point {
        // The label, not the ramp's line or the section's band that runs
        // on from it.
        let label = |c: &&(char, Style)| !matches!(c.0, ' ' | '\u{2571}' | '\u{2572}' | '\u{2581}' | HOLD);
        cells[x..].iter().take_while(label).count().max(1)
    } else {
        1
    };
    for cell in cells.iter_mut().skip(x).take(width) {
        cell.1 = lit;
    }
}

/// The ruler's cursor column shaded, while the strip is up: on its other
/// rows and on the bar numbers, so the bar `a` will land on is one lit
/// line from the tempo down to the numbers.
fn shade_cursor_column(cells: &mut [(char, Style)], view: &LaneWindow, nav: &NavState) {
    let cursor = nav.ruler.cursor;
    if !nav.ruler.open || !view.shows(cursor, cursor + 1) {
        return;
    }
    let x = view.column(cursor, cells.len()).max(0) as usize;
    if let Some(cell) = cells.get_mut(x) {
        cell.1 = cell.1.bg(theme::col_highlight_bg());
    }
}

/// Write `text` into the cells from `x`, clipped at the edge.
fn put(cells: &mut [(char, Style)], x: usize, text: &str, style: Style) {
    for (i, ch) in text.chars().enumerate() {
        if let Some(cell) = cells.get_mut(x + i) {
            *cell = (ch, cell.1.patch(style).bg(cell.1.bg.unwrap_or(theme::bg_val())));
        }
    }
}

fn spans_of(cells: Vec<(char, Style)>) -> Vec<Span<'static>> {
    cells.into_iter().map(|(ch, st)| Span::styled(ch.to_string(), st)).collect()
}

// ── The progression list `P` opens ──

/// The progressions `P` can stamp, as a list over the screen: each one's
/// name and its chords in the key on offer, the one Enter would stamp
/// marked. It scrolls to keep that one in view and fits the smallest
/// terminal.
pub(super) fn render_stamp_list(frame: &mut Frame, pick: &phosphor_app::state::ruler::StampPick) {
    let area = frame.area();
    let width = 58u16.min(area.width.saturating_sub(2)).max(20);
    // A row per progression, the borders, and the line of keys.
    let wanted = pick.list.len() as u16 + 3;
    let height = wanted.min(area.height.saturating_sub(2)).max(4);
    let x = (area.width.saturating_sub(width)) / 2;
    let y = (area.height.saturating_sub(height)) / 2;
    let boxed = Rect::new(x, y, width, height);
    clear(frame, boxed);
    let title = format!(" pick a progression \u{00b7} key {} ", phosphor_app::chords::key_name(pick.key));
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD))),
        boxed,
    );
    let inner = Rect::new(x + 1, y + 1, width.saturating_sub(2), height.saturating_sub(2));
    let rows = usize::from(inner.height.saturating_sub(1)).max(1);
    let first = pick.index.saturating_sub(rows - 1).min(pick.list.len().saturating_sub(rows));
    let text_w = usize::from(inner.width);
    let name_w = pick.list.iter().map(|p| p.name.chars().count()).max().unwrap_or(0).min(12);
    let mut lines: Vec<Line> = (first..pick.list.len().min(first + rows))
        .map(|i| {
            let here = i == pick.index;
            let marker = if here { "\u{25B6} " } else { "  " };
            let name = elide_right(&pick.list[i].name, name_w);
            let text = elide_right(&format!("{marker}{name:<name_w$}  {}", pick.line_of(i)), text_w);
            let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
            Line::from(Span::styled(text, style))
        })
        .collect();
    lines.push(Line::from(Span::styled(
        elide_right("j/k pick \u{00b7} h/l key \u{00b7} enter stamps \u{00b7} esc", text_w),
        theme::dim(),
    )));
    frame.render_widget(Paragraph::new(lines), inner);
}
