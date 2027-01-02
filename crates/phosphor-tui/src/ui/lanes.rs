//! UI rendering: the track lanes — clips on a window of the song.
//!
//! A clip is a tinted capsule two rows tall: a bright edge where it starts,
//! its number, and a miniature of its notes in braille, eight dots of pitch
//! by two of time per cell, so a bass line reads as a bass line and a drum
//! part as a drum part before anything is opened. An audio clip's miniature
//! is its waveform, in the same dots; one whose recording is missing is
//! drawn red and says so. The row under it is the lane's floor: the track's
//! name and the line between tracks.
//!
//! Everything is placed through the [`LaneWindow`] the ruler also uses, so
//! the lanes, the ruler, the playhead and the loop brace can never disagree
//! about where a tick is.

use super::*;
use super::fade_marks::Fades;
use super::kit::plot::{braille_bit, braille_char};
use phosphor_app::state::audio_fade;

/// The narrowest a clip is drawn, in cells, with drag handles at its ends:
/// two ends and at least two cells of body between them to move it by.
const MIN_HANDLED_CELLS: usize = 4;

/// The window the lanes and the ruler draw: the player's view, turned to the
/// playhead's page while playing past its edge, laid onto the song's bars.
pub(super) fn lane_view(nav: &NavState, snap: &TransportSnapshot) -> LaneWindow {
    nav.timeline.following(snap.position_ticks, snap.playing, &nav.tempo)
}

/// The columns `start..end` covers across `width`, at least one wide so the
/// smallest thing still shows, clipped to the screen. `None` when it is off
/// screen entirely.
pub(crate) fn span_columns(view: &LaneWindow, start: i64, end: i64, width: usize) -> Option<(usize, usize)> {
    if width == 0 || !view.shows(start, end) {
        return None;
    }
    let a = view.column(start, width).clamp(0, width as i64 - 1);
    let b = view.column(end, width).max(a + 1).min(width as i64);
    Some((a as usize, b as usize))
}

/// The column the playhead stands in across `width`: `None` when stopped or
/// off screen. One placing for the ruler's marker and every lane's line, so
/// they always stand in the same column.
pub(super) fn playhead_column(view: &LaneWindow, snap: &TransportSnapshot, width: usize) -> Option<usize> {
    let px = view.column(snap.position_ticks, width);
    (snap.playing && (0..width as i64).contains(&px)).then_some(px as usize)
}

/// Whether the brace is something to show: while it is being edited, while
/// the song is looping on it, or while it is the punch.
pub(crate) fn brace_shown(nav: &NavState) -> bool {
    nav.loop_editor.active || nav.loop_editor.enabled || nav.punch.is_on()
}

pub(super) fn render_clips(frame: &mut Frame, area: Rect, ctx: &TrackCtx, snap: &TransportSnapshot, hits: &mut HitMap) {
    let TrackCtx { track, index, is_selected: sel, is_dimmed: dim, nav, links, held_link, .. } = *ctx;
    let tc = theme::track_color(track.color_index);
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let view = lane_view(nav, snap);
    let mut grid: Vec<Vec<(char, Style)>> = vec![vec![(' ', theme::bg()); w]; h];

    draw_gridlines(&mut grid, &view, &nav.tempo, w);
    if let Some(step) = nav.lane_grid.filter(|_| nav.clip_snap) {
        draw_chosen_grid(&mut grid, &view, &nav.tempo, step, w);
    }

    // The brace, while it is being edited: a band down the lane, so what a
    // `y` will lift is visible on every track at once, however small.
    if nav.loop_editor.active {
        if let Some((a, b)) = span_columns(&view, nav.loop_editor.start, nav.loop_editor.end, w) {
            for row in &mut grid {
                for cell in &mut row[a..b] {
                    cell.1 = cell.1.bg(theme::loop_band());
                }
            }
        }
    }

    let body_rows = h.saturating_sub(1).max(1);
    // The clip under the playhead — its columns on screen — and whether it
    // struck a note a moment ago (full motion's flash).
    let mut lit: Option<(usize, usize)> = None;
    let mut flash = false;
    // The fades of the audio clips drawn, for their curves, laid over every
    // clip once all are down: a crossfade's reach runs into its neighbour.
    let mut faded: Vec<Fades> = Vec::new();
    // The clips drawn, for a window's pixels of them; nothing is kept in
    // a terminal.
    let mut pictured: Vec<super::lane_pixels::Drawn> = Vec::new();
    // The comp whose take lanes are open on this track, found once.
    let comp = nav.take_comp(index);
    for (ci, clip) in track.clips.iter().enumerate() {
        // Clips selected beside the cursor's look as it does: what y, d
        // and a drag will take is in sight. A handful of marks, checked
        // once a clip a frame.
        let focused = (sel && matches!(nav.track_element, TrackElement::Clip(i) if i == ci)) || nav.is_marked(index, ci);
        // A recording that is not there is the red of a missing sound.
        let missing = clip.audio.as_ref().is_some_and(phosphor_app::state::AudioClip::is_missing);
        let colour = if missing { theme::rec_active_val() } else { tc };
        let mut look = ClipLook::new(colour, focused, dim, clip.has_content);
        look.link = links.live(clip);
        look.held_copy = !focused && look.link.is_some() && look.link == held_link;
        look.take = comp.filter(|c| c.pieces().contains(&ci)).and(clip.audio.as_ref()).map(|a| a.active);
        let playing = super::motion::sparks::clip_lit(nav, snap, index, clip);
        flash |= playing && super::motion::sparks::lane_flash(nav, snap, clip);
        // Where it was drawn is where a click finds it: its body and the
        // underline on the floor under it, every cell of them.
        let fades: Fades = if clip.audio.is_some() { audio_fade::drawn(&track.clips, ci, &nav.tempo) } else { (None, None) };
        let ink = look.ink;
        if let Some((a, b)) = draw_clip(&mut grid, &view, clip, look, body_rows, &nav.tempo, &fades) {
            if crate::pixels::on() {
                pictured.push((ci, ink, fades, (a, b)));
            }
            if playing {
                lit = Some((a, b));
            }
            let rect = Rect::new(area.x + a as u16, area.y, (b - a) as u16, h as u16);
            hits.add(rect, Target::Track(index, TrackElement::Clip(ci)));
            if focused {
                crate::pixels::light(rect, crate::pixels::FOCUS);
            }
            // Its ends, where they are on screen, as the first and last
            // cell of the body's bottom row — the handles sit low, as a
            // region's do in Logic, so the start edge and the number on
            // the top row, where the eye takes hold of a clip, move it. A
            // clip too narrow to spare its ends moves wherever it is
            // pressed; the keys still stretch and trim it.
            if b - a >= MIN_HANDLED_CELLS {
                let low = area.y + body_rows as u16 - 1;
                let edge = |x: usize| Rect::new(area.x + x as u16, low, 1, 1);
                if view.column(clip.start_tick, w) >= 0 {
                    hits.add(edge(a), Target::ClipEdge(index, ci, Edge::Left));
                }
                if view.column(clip.start_tick + clip.length_ticks, w) <= w as i64 {
                    hits.add(edge(b - 1), Target::ClipEdge(index, ci, Edge::Right));
                }
                // An audio clip's fade handles, on the top row as Live's
                // are. The mouse only adds: a clip moves by every cell of
                // its body as it always did, so a handle is there only
                // where a fade of the clip's own is — at its knee, the
                // seam's cell for a crossfade — or, on the clip held for
                // editing, at the top corners too, where a fade starts
                // from nothing. The fade-in's in the left half, the
                // fade-out's in the right; a crossfade is the clip
                // after's alone.
                let held =
                    nav.track_cursor == index && nav.track_selected && nav.element_locked && nav.track_element == TrackElement::Clip(ci);
                if let Some(own) = clip.audio.as_ref().map(|a| a.fades) {
                    let top = |x: usize| Rect::new(area.x + x as u16, area.y, 1, 1);
                    let mid = a + (b - a) / 2;
                    let crossing_in = audio_fade::crossing_in(&track.clips, ci);
                    let crossing_out = audio_fade::butting_after(&track.clips, ci).is_some_and(|n| audio_fade::crossing_in(&track.clips, n));
                    let knee = |tick: i64| view.column(tick, w).clamp(a as i64, b as i64 - 1) as usize;
                    let at_in = if crossing_in {
                        a
                    } else if own.fade_in.is_on() {
                        knee(clip.start_tick + own.fade_in.ticks).min(mid.saturating_sub(1).max(a))
                    } else {
                        a
                    };
                    // Each end's handle only while that end is on screen.
                    if (held || crossing_in || own.fade_in.is_on()) && view.column(clip.start_tick, w) >= 0 {
                        hits.add(top(at_in), Target::FadeHandle(index, ci, Edge::Left));
                    }
                    if (held || own.fade_out.is_on()) && !crossing_out && view.column(clip.end_tick(), w) <= w as i64 {
                        let at_out = if own.fade_out.is_on() { knee(clip.end_tick() - own.fade_out.ticks).max(mid) } else { b - 1 };
                        hits.add(top(at_out), Target::FadeHandle(index, ci, Edge::Right));
                    }
                }
                if let Some(audio) = clip.audio.as_ref() {
                    super::clip_gain::tag(&mut grid, hits, area, (index, ci), audio, (a, b), held);
                }
            }
            // Narrower than that, the curve would be noise: the taper says it.
            if b - a >= MIN_HANDLED_CELLS && (fades.0.is_some() || fades.1.is_some()) {
                faded.push(fades);
            }
        } else if fades.0.is_some_and(|r| r.lo < clip.start_tick) || fades.1.is_some_and(|f| f.hi > clip.end_tick()) {
            // Off screen itself, its crossfade's reach may not be.
            faded.push(fades);
        }
    }
    // The curves, in the theme's bright accent — the one colour every
    // theme keeps apart from a track's: one over the taper, and a
    // crossfade's two crossing at its seam.
    for fades in &faded {
        let dots = super::fade_marks::curve_dots(&view, fades, w, body_rows);
        super::fade_marks::overlay(&mut grid, &dots, theme::glow().playhead);
    }

    draw_razor(&mut grid, &view, nav, index, body_rows);

    let label_end = if h > 1 { draw_floor(&mut grid, &view, track, &lane_name(ctx), tc, dim, w) } else { 0 };

    // The clip playing glows just behind the playhead, a beat's trail
    // fading back from it: its notes in the accent, the ground warmed, so
    // the light travels with the music and the clip keeps its colours.
    // In a window the trail is drawn smooth instead, on the grounds the
    // cells had before it warmed them.
    let mut trail = None;
    if let (Some((a, b)), Some(px)) = (lit, playhead_column(&view, snap, w)) {
        let from = usize::try_from(view.column(snap.position_ticks - super::motion::sparks::TRAIL_TICKS, w).max(0)).unwrap_or(0);
        let accent = super::motion::sparks::glow_colour();
        let mut trail_of = crate::pixels::on().then(|| super::lane_pixels::Trail::new(&view, snap, (a, b), w));
        for (r, row) in grid.iter_mut().take(body_rows).enumerate() {
            for (c, cell) in row.iter_mut().enumerate().take(b.min(px + 1)).skip(a.max(from)) {
                let pct = super::motion::sparks::trail_strength(c, from, px);
                let bg = cell.1.bg.unwrap_or(theme::bg_val());
                if let Some(t) = trail_of.as_mut() {
                    t.grounds.push((area.x + c as u16, area.y + r as u16, bg));
                }
                cell.1 = cell.1.bg(theme::blend(bg, accent, pct * 3 / 10));
                if super::kit::plot::is_braille(cell.0) {
                    let fg = cell.1.fg.unwrap_or(accent);
                    cell.1 = cell.1.fg(theme::blend(fg, accent, pct)).add_modifier(Modifier::BOLD);
                }
            }
        }
        trail = trail_of;
    }

    // The playhead runs down the lane but stops short of the lane's name on
    // its floor: in a narrow lane the line would otherwise put itself in
    // the middle of a word ("sy│th").
    if let Some(px) = playhead_column(&view, snap, w) {
        crate::pixels::light(Rect::new(area.x + px as u16, area.y, 1, h as u16), crate::pixels::MOVING);
        let floor = h - 1;
        for (r, row) in grid.iter_mut().enumerate() {
            if r == floor && px < label_end {
                continue;
            }
            let cell = &mut row[px];
            let bg = cell.1.bg.unwrap_or(theme::bg_val());
            *cell = ('\u{2502}', Style::default().fg(theme::amber_val()).bg(bg));
            // A note struck a moment ago: the line through the clip burns
            // heavier, in the glow.
            if flash && r < body_rows {
                *cell = ('\u{2503}', Style::default().fg(super::motion::sparks::glow_colour()).bg(bg).add_modifier(Modifier::BOLD));
            }
        }
    }

    frame.render_widget(Paragraph::new(grid_to_lines(grid)), area);
    if crate::pixels::on() {
        let body = Rect { height: body_rows.min(h) as u16, ..area };
        super::lane_pixels::add(frame.buffer_mut(), body, &view, track, &pictured, &faded, &nav.tempo, trail.as_ref());
    }
}

/// Razor mode's lines down this lane: where a click would cut, under the
/// pointer, and — on the track under the cursor — the cut line the keys
/// walk, which `Enter` cuts at. Each in the cell its tick starts.
fn draw_razor(grid: &mut [Vec<(char, Style)>], view: &LaneWindow, nav: &NavState, index: usize, rows: usize) {
    if !nav.razor.on {
        return;
    }
    let w = grid.first().map_or(0, Vec::len);
    let mut line = |tick: i64, ch: char, fg: Color| {
        let x = view.column(tick, w);
        if !(0..w as i64).contains(&x) {
            return;
        }
        for row in grid.iter_mut().take(rows) {
            let cell = &mut row[x as usize];
            let bg = cell.1.bg.unwrap_or(theme::bg_val());
            *cell = (ch, Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD));
        }
    };
    if let Some((_, tick)) = nav.razor.hover.filter(|&(track, _)| track == index) {
        line(tick, '\u{250A}', theme::amber_val());
    }
    if nav.track_cursor == index {
        line(nav.razor.tick, '\u{2503}', theme::rec_active_val());
    }
}

/// Bar lines, a heavier one every four bars, and beat lines once the lanes
/// are zoomed in far enough for beats to be worth telling apart. Bars and
/// beats are the song's — a bar of 7/8 has seven eighth-note beats.
pub(super) fn draw_gridlines(grid: &mut [Vec<(char, Style)>], view: &LaneWindow, map: &TempoMap, w: usize) {
    let quarter = phosphor_core::transport::Transport::PPQ;
    let show_beats = w as i64 * quarter / view.ticks() >= 4;
    for_each_line(view, map, show_beats, |tick, bar| {
        let x = view.column(tick, w);
        if x > 0 && (x as usize) < w {
            let (ch, fg) = match bar {
                Some(bar) if bar % 4 == 0 => ('\u{2502}', theme::grid_major()),
                Some(_) => ('\u{2506}', theme::grid_minor()),
                None => ('\u{250A}', theme::grid_minor()),
            };
            for row in grid.iter_mut() {
                row[x as usize] = (ch, Style::default().fg(fg).bg(theme::bg_val()));
            }
        }
    });
}

/// A grid chosen for the lanes — a triplet, say, which no bar or beat line
/// shows — dotted in where its lines fall between the others, once its
/// lines are two columns apart or more. Counted from each bar line, as
/// clips snap to it. One walk of the lines on screen.
pub(super) fn draw_chosen_grid(grid: &mut [Vec<(char, Style)>], view: &LaneWindow, map: &TempoMap, step: LoopStep, w: usize) {
    let fits = step.step_at(map, view.first_tick()).is_some_and(|ticks| ticks * w as i64 >= 2 * view.ticks());
    if !fits {
        return;
    }
    let mut tick = step.after(map, view.first_tick() - 1);
    while tick < view.end_tick() {
        let x = view.column(tick, w);
        if x > 0 && (x as usize) < w && grid.first().is_some_and(|row| row[x as usize].0 == ' ') {
            for row in grid.iter_mut() {
                row[x as usize] = ('\u{00b7}', Style::default().fg(theme::grid_dot()).bg(theme::bg_val()));
            }
        }
        tick = step.after(map, tick);
    }
}

/// Every bar line on screen, with its bar number from zero, and — with
/// `beats` — every beat line between them, with `None`. One walk for the
/// lanes' grid and the ruler's numbers, so they cannot disagree. The work
/// is the lines drawn: one lookup per bar, never one per cell.
pub(super) fn for_each_line(view: &LaneWindow, map: &TempoMap, beats: bool, mut line: impl FnMut(i64, Option<i64>)) {
    for bar in view.first_bar..view.first_bar + view.bars {
        let start = map.bar_start(bar);
        line(start, Some(bar));
        if beats {
            let end = map.bar_start(bar + 1);
            let step = map.signature_at(start).beat_ticks();
            let mut tick = start + step;
            while tick < end {
                line(tick, None);
                tick += step;
            }
        }
    }
}

/// The colours a clip is drawn in, worked out once per clip.
struct ClipLook {
    /// The capsule's fill.
    fill: Color,
    /// The edge where the clip starts.
    edge: Color,
    /// The clip's number.
    label: Style,
    /// The notes in the miniature.
    ink: Color,
    /// The group a linked clip is in: it is labelled `≡A`, not numbered.
    link: Option<u32>,
    /// A copy of the clip the cursor holds: its top edge is drawn in the
    /// cursor's colour, so every place an edit will land is in sight.
    held_copy: bool,
    /// A piece of the comp whose take lanes are open: labelled by the take
    /// it plays (`t2`), so the comp reads take by take above its rows.
    take: Option<usize>,
}

impl ClipLook {
    fn new(tc: Color, focused: bool, dim: bool, has_notes: bool) -> Self {
        let fill_pct = match (focused, has_notes) {
            (true, _) => 26,
            (false, true) => 13,
            (false, false) => 6,
        };
        let fill = theme::clip_tint(tc, if dim { fill_pct / 2 } else { fill_pct });
        let edge = if dim {
            theme::dim_color(tc, 30)
        } else if focused {
            tc
        } else {
            theme::dim_color(tc, 75)
        };
        let label = if focused {
            Style::default().fg(theme::amber_bright_val()).bg(fill).add_modifier(Modifier::BOLD)
        } else {
            // The track's own colour: it is written on the clip's fill, a
            // step lighter than the ground, and every track colour is
            // chosen to read at AA there. A muted track's label is faded to
            // 40%, which still reads at 3:1 on its paler fill.
            Style::default().fg(if dim { theme::dim_color(tc, 40) } else { tc }).bg(fill)
        };
        let ink = if dim {
            theme::dim_color(tc, 40)
        } else if focused {
            tc
        } else {
            theme::dim_color(tc, 90)
        };
        Self { fill, edge, label, ink, link: None, held_copy: false, take: None }
    }
}

fn draw_clip(
    grid: &mut [Vec<(char, Style)>],
    view: &LaneWindow,
    clip: &Clip,
    look: ClipLook,
    rows: usize,
    map: &phosphor_core::tempo_map::TempoMap,
    fades: &Fades,
) -> Option<(usize, usize)> {
    let w = grid.first().map_or(0, Vec::len);
    let end = clip.start_tick + clip.length_ticks;
    let (a, b) = span_columns(view, clip.start_tick, end, w)?;
    let starts_on_screen = view.column(clip.start_tick, w) >= 0;

    let fill = Style::default().fg(look.ink).bg(look.fill);
    for row in grid.iter_mut().take(rows) {
        for cell in &mut row[a..b] {
            *cell = (' ', fill);
        }
    }

    let dots = match &clip.audio {
        Some(audio) => wave_dots(view, clip, audio, w, rows, map, fades),
        None => note_dots(view, clip, w, rows),
    };
    // A looped clip's repeats are drawn dimmer than its first time round,
    // with a dotted line where each one starts: the music is there, but it
    // is edited in the first.
    let repeats_from = clip.loop_ticks.map(|period| view.column(clip.start_tick + period, w));
    let echo = Style::default().fg(theme::dim_color(look.ink, 55)).bg(look.fill);
    for (r, row) in grid.iter_mut().take(rows).enumerate() {
        for (x, cell) in row.iter_mut().enumerate().take(b).skip(a) {
            let bits = dots[r][x];
            if bits != 0 {
                let ink = if repeats_from.is_some_and(|from| x as i64 >= from) { echo } else { fill };
                *cell = (braille_char(bits), ink);
            }
        }
    }
    if let Some(period) = clip.loop_ticks.filter(|&p| p > 0) {
        let seam = Style::default().fg(look.edge).bg(look.fill);
        let mut tick = clip.start_tick + period;
        while tick < end {
            let x = view.column(tick, w);
            if x >= a as i64 && x < b as i64 {
                for row in grid.iter_mut().take(rows) {
                    if row[x as usize].0 == ' ' {
                        row[x as usize] = ('\u{250A}', seam);
                    }
                }
            }
            tick += period;
        }
    }

    // The start edge and the number go on last, over the miniature: they are
    // what tells one clip from the next when two sit end to end.
    if starts_on_screen {
        for row in grid.iter_mut().take(rows) {
            row[a] = ('\u{258E}', Style::default().fg(look.edge).bg(look.fill));
        }
        let missing = clip.audio.as_ref().is_some_and(phosphor_app::state::AudioClip::is_missing);
        // A synced recording whose render for this tempo is still being
        // made says so where its number is: it plays as it did until then.
        let number = if let Some(take) = look.take.filter(|_| !missing) {
            format!("t{}", take + 1)
        } else if missing {
            format!("{} missing", clip.number)
        } else if phosphor_app::stretch::follow::clip_is_pending(clip, map)
            || clip.audio.as_ref().is_some_and(phosphor_app::stretch::follow::pitch_is_pending)
        {
            format!("{} \u{2026}", clip.number)
        } else if clip.audio.as_ref().is_some_and(phosphor_app::state::AudioClip::is_tuned) {
            // Its take's notes moved in the take editor: the wavy mark a
            // pitch-edited take wears, after the number 1-9 still find.
            format!("{}\u{2248}", clip.number)
        } else if let Some(id) = look.link {
            // The number first, so 1-9 still finds it, when there is room;
            // the group's letters alone when there is not.
            let group = format!("\u{2261}{}", phosphor_app::state::clip_link::letters(id));
            let whole = format!("{}{group}", clip.number);
            if b - a > whole.chars().count() + 1 { whole } else { group }
        } else {
            clip.number.to_string()
        };
        let label = if look.held_copy { look.label.fg(theme::amber_bright_val()) } else { look.label };
        if b - a > number.chars().count() + 1 {
            // A pattern clip opens its text with a quote after the number,
            // as far as the clip is wide: it reads as a pattern at a glance.
            let shown = match clip.pattern_text() {
                Some(text) => format!("{number} \"{text}"),
                None => number,
            };
            for (i, ch) in shown.chars().take(b - a - 1).enumerate() {
                grid[0][a + 1 + i] = (ch, label);
            }
        }
    }
    if look.held_copy {
        let edge = Style::default().fg(theme::amber_bright_val()).bg(look.fill);
        for cell in &mut grid[0][a..b] {
            if cell.0 == ' ' {
                *cell = ('\u{2594}', edge);
            }
        }
    }
    Some((a, b))
}

/// The braille dots of an audio clip's waveform: for each half cell of
/// time, the loudest sample of the playing take under it, drawn up and
/// down from the clip's middle the way a recording looks in any DAW. Read
/// from the take's peak pyramid, so a column costs the same at any zoom.
/// Scaled by the take's own loudest sample: a quiet recording still fills
/// the lane, and a quiet passage in a loud one still looks quiet — and by
/// the clip's `fades`, so a fade tapers the waveform as it tapers the sound.
pub(super) fn wave_dots(
    view: &LaneWindow,
    clip: &Clip,
    audio: &phosphor_app::state::AudioClip,
    w: usize,
    rows: usize,
    map: &phosphor_core::tempo_map::TempoMap,
    fades: &Fades,
) -> Vec<Vec<u8>> {
    let mut dots = vec![vec![0u8; w]; rows];
    let levels = rows * 4;
    let middle = levels as f32 / 2.0;
    wave_reach(view, clip, audio, map, fades, w * 2, 0..w * 2, |half, loudest, taper| {
        // Until its pyramid is made a take is a thread through the middle.
        let reach = loudest.map_or(f32::MIN_POSITIVE, |l| l * middle) * taper;
        if reach <= 0.0 {
            return;
        }
        // At least the middle pair of dots for anything audible, so a quiet
        // stretch is a thread rather than a gap.
        let top = (middle - reach.max(1.0)).floor().max(0.0) as usize;
        let bottom = ((middle + reach.max(1.0)).ceil() as usize).min(levels);
        let (cell, right) = (half / 2, half % 2 == 1);
        for dot_row in top..bottom {
            dots[dot_row / 4][cell] |= braille_bit(dot_row % 4, right);
        }
    });
    dots
}

/// An audio clip's waveform across `columns` columns of the lanes, for the
/// columns `cols`: `each(column, loudest, taper)` for every one the clip
/// covers, the loudest of the playing take under it as a fraction of the
/// take's own loudest (`None` while its pyramid is being made — off this
/// thread, see `peaks`), and the fades' gain there. The one reading of a
/// clip's sound the dots and a window's pixels both draw.
#[allow(clippy::too_many_arguments)] // one clip's sound, where and how finely
pub(super) fn wave_reach(
    view: &LaneWindow,
    clip: &Clip,
    audio: &phosphor_app::state::AudioClip,
    map: &phosphor_core::tempo_map::TempoMap,
    fades: &Fades,
    columns: usize,
    cols: std::ops::Range<usize>,
    mut each: impl FnMut(usize, Option<f32>, f32),
) {
    // What plays, not what was recorded: a clip following the tempo is
    // drawn from its render, where its hits now are.
    let Some(heard) = audio.engine() else { return };
    let pcm = &heard.pcm;
    let peaks = phosphor_app::audio_track::peaks::of(pcm);
    let scale = peaks.as_ref().map_or(0.0, |p| 1.0 / p.peak.max(1e-4));
    // The frame of the take heard at a tick: the recording keeps its own
    // clock, so this is time, not beats.
    let at = |tick: i64| heard.source_start + phosphor_app::state::frames_between(map, clip.start_tick, tick, pcm.sample_rate);
    let end = clip.start_tick + clip.length_ticks;
    for column in cols {
        let t0 = view.tick_at(column, columns).max(clip.start_tick);
        let t1 = view.tick_at(column + 1, columns).min(end);
        if t1 <= t0 {
            continue;
        }
        let taper = super::fade_marks::gain(fades, t0 + (t1 - t0) / 2);
        each(column, peaks.as_ref().map(|p| (p.peak(at(t0), at(t1)) * scale).min(1.0)), taper);
    }
}

/// The braille dots of a clip's notes: for each body row and screen column,
/// the eight-dot pattern to draw there. Pitch runs up the rows — the clip's
/// own lowest note at the bottom, its highest at the top — and time across,
/// two dots to a cell.
pub(super) fn note_dots(view: &LaneWindow, clip: &Clip, w: usize, rows: usize) -> Vec<Vec<u8>> {
    let mut dots = vec![vec![0u8; w]; rows];
    // Each note's place is rounded from the cell the clip starts in, not
    // from the song's start: rounded against the song, the same notes in
    // two copies of a clip fell on different halves of a cell and drew two
    // different pictures. Measured from the clip's first cell, every copy
    // is the same picture, only moved.
    let origin = view.column(clip.start_tick, w) * 2;
    let at = |offset: i64| origin + view.column(view.first_tick() + offset, w * 2);
    miniature(clip, rows, |start, stop, dot_row| {
        // Half-cell time resolution; a gap before the next note so repeated
        // hits read as separate dots, not one line.
        let x0 = at(start);
        let x1 = (at(stop) - 1).max(x0 + 1);
        for half in x0..x1 {
            if !(0..(w * 2) as i64).contains(&half) {
                continue;
            }
            let (cell, right) = ((half / 2) as usize, half % 2 == 1);
            let (r, sub) = (dot_row / 4, dot_row % 4);
            dots[r][cell] |= braille_bit(sub, right);
        }
    });
    dots
}

/// A clip's notes as its miniature places them, `rows` cells tall:
/// `each(start, stop, dot_row)` for every note it shows, its start and
/// stop in ticks from the clip's start and its row of the `rows * 4` dot
/// rows. Pitch runs up the rows — the clip's own lowest note at the
/// bottom, its highest at the top. The one placing the dots and a
/// window's pixels both draw.
pub(super) fn miniature(clip: &Clip, rows: usize, mut each: impl FnMut(i64, i64, usize)) {
    // What plays, repeats and all, from the one tiling everything else
    // reads.
    let visible = || clip.tiled_notes().filter(|n| n.start_tick < clip.length_ticks);
    let (Some(low), Some(high)) = (visible().map(|n| n.note).min(), visible().map(|n| n.note).max()) else {
        return;
    };
    let levels = rows * 4;
    let span = usize::from(high - low);
    // A clip that uses fewer pitches than there are dot rows is centred
    // rather than stretched, so a one-note drum part sits on one line.
    let pad = levels.saturating_sub(span + 1) / 2;
    for note in visible() {
        let from = usize::from(note.note - low);
        let level = if span < levels { pad + from } else { from * (levels - 1) / span.max(1) };
        let dot_row = levels - 1 - level.min(levels - 1);
        let stop = (note.start_tick + note.duration_ticks).min(clip.length_ticks);
        each(note.start_tick, stop, dot_row);
    }
}

/// What a lane's floor is labelled: a send bus by what is in it — `rvb`
/// reads as the thing the player is sending to, where `snd a` reads as a
/// routing matrix (see `phosphor_app::fx::bus_label`) — a group by its
/// name, its fold and how many tracks it holds, and a track by its name.
fn lane_name(ctx: &TrackCtx) -> String {
    let track = ctx.track;
    match track.return_slot() {
        Some(_) => ctx.nav.strip_name(ctx.index),
        None if track.is_master() => ctx.nav.strip_name(ctx.index),
        None if track.is_group() => {
            let held = ctx.nav.group_members(ctx.index).len();
            let fold = if track.folded { '\u{25B8}' } else { '\u{25BE}' };
            format!("{fold} {} \u{00b7} {held} track{}", track.name.to_lowercase(), if held == 1 { "" } else { "s" })
        }
        None => match track.frozen.as_ref().map(|f| f.audio_for(&ctx.nav.tempo, &ctx.nav.chord_map)) {
            Some(Ok(_)) => format!("{} \u{00b7} frozen", track.name.to_lowercase()),
            Some(Err(live)) => format!("{} \u{00b7} {}", track.name.to_lowercase(), live.sentence()),
            None => track.name.to_lowercase(),
        },
    }
}

/// The lane's last row: the line between tracks, a soft lip under every
/// clip, and the track's name at the left. Returns the first column past
/// the name and the blank either side of it.
fn draw_floor(grid: &mut [Vec<(char, Style)>], view: &LaneWindow, track: &TrackState, name: &str, tc: Color, dim: bool, w: usize) -> usize {
    let last = grid.len() - 1;
    let line = theme::border_style();
    grid[last].fill(('\u{2500}', line));
    for clip in &track.clips {
        if let Some((a, b)) = span_columns(view, clip.start_tick, clip.start_tick + clip.length_ticks, w) {
            let lip = theme::clip_tint(tc, if dim { 6 } else { 13 });
            for cell in &mut grid[last][a..b] {
                *cell = ('\u{2594}', Style::default().fg(lip).bg(theme::bg_val()));
            }
        }
    }

    // A track whose plugin cannot be played wears its name in red — the
    // lane is silent, and this is where the eye is when it wonders why.
    let missing = track.instrument_type.and_then(InstrumentType::plugin).is_some()
        && phosphor_app::plugins::slot_is_silent(track.plugin.as_ref());
    let name_s = if missing {
        super::missing_style().bg(theme::bg_val())
    } else {
        Style::default()
            .fg(if dim { theme::dim_color(tc, 30) } else { theme::dim_color(tc, 65) })
            .bg(theme::bg_val())
    };
    grid[last][0] = (' ', theme::bg());
    for (i, ch) in name.chars().enumerate().take(w.saturating_sub(2)) {
        grid[last][i + 1] = (ch, name_s);
    }
    let after = name.chars().count() + 1;
    if let Some(cell) = grid[last].get_mut(after) {
        *cell = (' ', theme::bg());
    }
    after + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    const TICKS_PER_BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

    fn plain() -> phosphor_core::tempo_map::TempoMap {
        phosphor_core::tempo_map::TempoMap::default()
    }

    fn clip_of(notes: &[(u8, i64, i64)], length: i64) -> Clip {
        let notes = notes
            .iter()
            .map(|&(note, start_tick, duration_ticks)| {
                phosphor_core::clip::NoteSnapshot::new(note, 100, start_tick, duration_ticks)
            })
            .collect();
        Clip::of_notes(0, length, notes)
    }

    /// A rising line of notes draws as dots that rise: the lowest note on the
    /// bottom dot row, the highest on the top one.
    #[test]
    fn the_miniature_puts_low_notes_low_and_high_notes_high() {
        let view = TimelineView { first_bar: 0, bars: 1 }.window(&plain());
        let beat = phosphor_core::transport::Transport::PPQ;
        let clip = clip_of(&[(40, 0, beat / 2), (80, 3 * beat, beat / 2)], TICKS_PER_BAR);
        let dots = note_dots(&view, &clip, 16, 2);
        // First beat, bottom row's bottom dots; last beat, top row's top dots.
        assert!(dots[1][0] & 0x40 != 0, "the low note is not on the bottom: {:?}", dots);
        assert!(dots[0][12] & 0x01 != 0, "the high note is not on the top: {:?}", dots);
        assert_eq!(dots[0][0], 0);
        assert_eq!(dots[1][12], 0);
    }

    /// One pitch played four times is four separate marks on one line, not
    /// a single bar — a drum part has to read as hits.
    #[test]
    fn repeated_hits_stay_separate() {
        let view = TimelineView { first_bar: 0, bars: 1 }.window(&plain());
        let beat = phosphor_core::transport::Transport::PPQ;
        let hits: Vec<(u8, i64, i64)> = (0..4).map(|i| (36, i * beat, beat)).collect();
        let clip = clip_of(&hits, TICKS_PER_BAR);
        let dots = note_dots(&view, &clip, 8, 2);
        // Each beat is two cells; the hit lights the first and the left half
        // of the second, and leaves the right half dark before the next.
        const RIGHT: u8 = 0x08 | 0x10 | 0x20 | 0x80;
        for beat in 0..4 {
            assert!(dots[0][2 * beat] | dots[1][2 * beat] != 0, "hit {beat} is missing");
            assert_eq!((dots[0][2 * beat + 1] | dots[1][2 * beat + 1]) & RIGHT, 0, "hit {beat} ran into the next");
        }
    }

    /// Copies of one clip draw one picture: the same notes at two places in
    /// the song, on a screen whose cells do not divide the bars evenly.
    #[test]
    fn copies_of_a_clip_draw_the_same_picture() {
        let view = TimelineView { first_bar: 0, bars: 16 }.window(&plain());
        let w = 46;
        let beat = phosphor_core::transport::Transport::PPQ;
        let notes = [(60, 0, beat / 2), (63, 3 * beat + 37, beat), (67, 5 * beat + 11, beat / 3), (60, 7 * beat, beat / 2)];
        let picture = |bar: i64| {
            let mut clip = clip_of(&notes, 2 * TICKS_PER_BAR);
            clip.start_tick = bar * TICKS_PER_BAR;
            let first = view.column(clip.start_tick, w) as usize;
            let dots = note_dots(&view, &clip, w, 2);
            dots.iter().map(|row| row[first..first + 5].to_vec()).collect::<Vec<_>>()
        };
        let first = picture(0);
        assert!(first.iter().flatten().any(|&d| d != 0), "the clip drew nothing");
        for bar in [2, 4, 7] {
            assert_eq!(picture(bar), first, "the copy at bar {} drew a different picture", bar + 1);
        }
    }

    #[test]
    fn a_tiny_span_still_takes_a_column_and_off_screen_takes_none() {
        let view = TimelineView::default().window(&plain());
        assert_eq!(span_columns(&view, 0, 1, 160), Some((0, 1)));
        assert_eq!(span_columns(&view, 20 * TICKS_PER_BAR, 21 * TICKS_PER_BAR, 160), None);
        let scrolled = TimelineView { first_bar: 20, bars: 16 }.window(&plain());
        assert_eq!(span_columns(&scrolled, 20 * TICKS_PER_BAR, 21 * TICKS_PER_BAR, 160), Some((0, 10)));
    }
}
