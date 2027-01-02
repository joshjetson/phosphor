//! UI rendering: the take editor, `-- PITCH --` — a recorded take's notes
//! as blobs on the piano roll's key grid, the pitch they were sung at drawn
//! faintly through them and the pitch they sing at now bright over it.
//!
//! The grid is the roll's: the same key column and names, the same black
//! and white rows, the chord track's tones and scale tinting the rows where
//! they are in force — so a note off its chord is seen to be off it. Time
//! runs across as the take does, a fifth of a second a column at most,
//! round the note under the cursor. In a window the two pitches are smooth
//! lines, the one sung now glowing.

use phosphor_app::retune::TakeNotes;
use phosphor_app::state::pitch_view::{PitchOpen, ROW_APPLY};

use super::*;

mod curve;

/// The longest stretch of a take one column shows, seconds.
const MOST_PER_COLUMN_S: f64 = 0.2;

/// Where everything in the grid is drawn.
pub(super) struct Plot {
    /// The grid's cells, right of the key column.
    pub rect: Rect,
    /// The note of the top row, and how many rows there are.
    pub top: i32,
    pub rows: usize,
    /// The first frame of the take shown, and how many across.
    pub start: f64,
    pub span: f64,
}

impl Plot {
    /// The column frame `frame` falls in, off either edge as it may be.
    fn col_of(&self, frame: u64) -> i64 {
        ((frame as f64 - self.start) / self.span * f64::from(self.rect.width)).floor() as i64
    }

    /// The frame at `x` cells across the grid.
    fn frame_at(&self, x: f64) -> f64 {
        self.start + x / f64::from(self.rect.width.max(1)) * self.span
    }

    /// How far down the grid a pitch is, in rows from the top edge.
    fn depth(&self, midi: f64) -> f64 {
        f64::from(self.top) - midi + 0.5
    }
}

pub(super) fn render_pitch_view(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    let (Some(open), Some((clip, audio))) = (nav.pitch.open.as_ref(), nav.pitch_clip()) else { return };
    if area.width < 20 || area.height < 3 {
        return;
    }
    let Some(track) = nav.tracks.get(open.track) else { return };
    let tc = theme::track_color(track.color_index);
    let heard = nav.pitch_heard();
    let notes = nav.pitch_notes();
    let mut lines = vec![header(nav, clip.number, audio, notes.as_ref(), usize::from(area.width))];
    let keys_row = area.height >= 8;
    let grid_rows = usize::from(area.height) - 1 - usize::from(keys_row);
    let (Some(heard), Some(notes)) = (heard, notes) else {
        lines.push(Line::from(Span::styled(" listening to the take \u{b7} esc stops", theme::dim())));
        frame.render_widget(Paragraph::new(lines), area);
        return;
    };
    if notes.chords || notes.notes.is_empty() {
        let words = match notes.notes.first() {
            Some(n) if notes.chords => format!(" this take plays chords \u{b7} its notes can't be pulled apart \u{b7} j/k moves it whole \u{b7} now {:+.0}c", n.cents),
            _ => " nothing sung in this take \u{b7} esc goes back".to_string(),
        };
        lines.push(Line::from(Span::styled(words, theme::normal())));
        frame.render_widget(Paragraph::new(lines), area);
        return;
    }
    let key_w = super::piano_roll::key_width(false);
    let rect = Rect::new(area.x + key_w as u16 + 1, area.y + 1, area.width - key_w as u16 - 1, grid_rows as u16);
    let plot = plot_for(open, &notes, rect, audio);
    lines.extend(rows(nav, open, &notes, &plot, tc, key_w, hits));
    if keys_row {
        lines.push(keys_line(area, hits));
    }
    frame.render_widget(Paragraph::new(lines), area);
    curve::draw(frame.buffer_mut(), &plot, &notes, &heard, tc);
    marks(frame.buffer_mut(), &plot, nav, snap, open);
    if let Some(card) = &open.card {
        let rows = nav.pitch.correction.rows(card.whole, open.picked().len());
        let on = if card.whole { format!("every note \u{b7} {}", notes.notes.len()) } else { format!("{} notes picked", open.picked().len()) };
        let foot: &[(&'static str, &'static str)] = &[("hl", " change  "), ("enter", " keep  "), ("esc", " back")];
        super::note_card::render_card(frame, "correct", &on, &rows, card.row.min(ROW_APPLY), foot, hits);
    }
}

/// The view's first line: the clip, its notes, the key the take sounds
/// in, and a "…" while the clip's sound is being made.
fn header(nav: &NavState, number: usize, audio: &phosphor_app::state::AudioClip, notes: Option<&TakeNotes>, width: usize) -> Line<'static> {
    let count = notes.map_or(0, |n| n.notes.len());
    let moved = notes.map_or(0, |n| n.notes.iter().filter(|m| m.is_moved()).count());
    let mut words = format!("\u{b7} take {} of {} \u{b7} {count} notes", audio.active + 1, audio.takes.len());
    if moved > 0 {
        words += &format!(" \u{b7} {moved} moved");
    }
    let key = notes.filter(|n| !n.chords).and_then(|n| phosphor_app::retune::key::of_notes(&n.notes));
    match key {
        Some(k) if nav.chords.key() == Some(k) => words += &format!(" \u{b7} {}, as the song", k.name()),
        Some(k) => words += &format!(" \u{b7} sounds in {} \u{b7} r sets the song key", k.name()),
        None => {}
    }
    if phosphor_app::stretch::follow::pitch_is_pending(audio) {
        words += " \u{b7} \u{2026}";
    }
    let name = format!(" PITCH clip {number} ");
    let room = width.saturating_sub(name.chars().count());
    Line::from(vec![
        Span::styled(name, theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(phosphor_app::state::elide_right(&words, room), theme::normal()),
    ])
}

/// Where the grid is: the rows round the notes — all of them when they
/// fit, else round the one under the cursor — and the stretch of the take
/// round that note.
fn plot_for(open: &PitchOpen, notes: &TakeNotes, rect: Rect, audio: &phosphor_app::state::AudioClip) -> Plot {
    let rows = usize::from(rect.height).max(1);
    let pitch = |n: &phosphor_app::retune::PitchNote| [n.pitch().round() as i32, n.centre.round() as i32];
    let lo = notes.notes.iter().flat_map(pitch).min().unwrap_or(60);
    let hi = notes.notes.iter().flat_map(pitch).max().unwrap_or(60);
    let cursor = notes.notes.get(open.cursor).or(notes.notes.first());
    let here = cursor.map_or(60, |n| n.pitch().round() as i32);
    let top = if (hi - lo + 1) as usize <= rows {
        hi + (rows as i32 - (hi - lo + 1)) / 2
    } else {
        (here + rows as i32 / 2).min(hi + 1).max(lo - 1 + rows as i32)
    };
    let rate = f64::from(audio.rate());
    let frames = audio.active_take().and_then(|t| t.pcm.as_ref()).map_or(1, |p| p.frames()) as f64;
    let span = frames.min(f64::from(rect.width) * MOST_PER_COLUMN_S * rate).max(1.0);
    let middle = cursor.map_or(0.0, |n| (n.start + n.end) as f64 / 2.0);
    let start = (middle - span / 2.0).clamp(0.0, (frames - span).max(0.0));
    Plot { rect, top, rows, start, span }
}

/// The grid's rows: each a key's name and its cells — the key's ground, the
/// song's tones tinting it, and the notes standing on it.
fn rows(nav: &NavState, open: &PitchOpen, notes: &TakeNotes, plot: &Plot, tc: Color, key_w: usize, hits: &mut HitMap) -> Vec<Line<'static>> {
    let w = usize::from(plot.rect.width);
    let place = nav.pitch_place();
    // The clip's own stretch of the take, and the song's notes over it, a
    // column each.
    let heard_range = place.map(|p| (p.first_frame, p.first_frame + p.frames));
    let harmony: Vec<Option<(u16, u16)>> = (0..w)
        .map(|x| {
            let frame = plot.frame_at(x as f64 + 0.5);
            let (a, b) = heard_range?;
            if frame < a as f64 || frame >= b as f64 {
                return None;
            }
            let tick = place?.tick_of(&nav.tempo, frame as u64);
            Some((nav.chord_map.at(tick).map_or(0, |c| c.tones), nav.chord_map.scale_at(tick)))
        })
        .collect();
    let picked = open.picked();
    // The notes the note under the cursor may land on — the chord in force
    // where it starts — lit in the key column in the Wingman's colour, as
    // Tune's strip lights them: where j/k and the card will take it.
    let aim = notes.notes.get(open.cursor).map_or(0, |n| {
        let lit = nav.pitch_notes_at(nav.pitch.correction.aim, n.start);
        match (lit.chord, lit.allowed) {
            // Every note: nothing to single out.
            (0, 0x0FFF) => 0,
            (0, scale) => scale,
            (chord, _) => chord,
        }
    });
    let mut lines = Vec::with_capacity(plot.rows);
    for row in 0..plot.rows {
        let note = plot.top - row as i32;
        let y = plot.rect.y + row as u16;
        let black = note.rem_euclid(12).try_into().is_ok_and(is_black_key);
        let ground = if black { theme::piano_black_bg() } else { theme::piano_white_bg() };
        let class = 1u16 << note.rem_euclid(12);
        let mut cells: Vec<Color> = harmony
            .iter()
            .map(|h| match h {
                Some((tones, _)) if tones & class != 0 => theme::chord_tone_bg(),
                Some((_, scale)) if scale & class != 0 => theme::scale_tone_bg(),
                Some(_) => ground,
                // Outside what the clip plays of the take: dimmer.
                None => theme::bg_val(),
            })
            .collect();
        for (i, n) in notes.notes.iter().enumerate().filter(|(_, n)| n.pitch().round() as i32 == note) {
            let (a, b) = (plot.col_of(n.start).max(0), plot.col_of(n.end).max(plot.col_of(n.start) + 1).min(w as i64));
            if b <= 0 || a >= w as i64 {
                continue;
            }
            let colour = if i == open.cursor {
                theme::amber_val()
            } else if picked.contains(&i) {
                theme::glow().selected_note_bg
            } else {
                theme::dim_color(tc, if n.is_moved() { 55 } else { 40 })
            };
            for c in &mut cells[a as usize..b as usize] {
                *c = colour;
            }
            hits.add(Rect::new(plot.rect.x + a as u16, y, (b - a) as u16, 1), Target::PitchNote(i));
        }
        let label = phosphor_app::format::note_name(note.clamp(0, 127) as u8);
        let key_style = if aim & class != 0 {
            Style::default().fg(theme::wingman_key()).bg(ground).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(if note.rem_euclid(12) == 0 { theme::normal_val() } else { theme::dim_val() }).bg(ground)
        };
        let mut spans = vec![
            Span::styled(format!("{label:>kw$} ", kw = key_w - 1), key_style),
            Span::styled("\u{2502}", theme::border_style()),
        ];
        spans.extend(cells.into_iter().map(|bg| Span::styled(" ", Style::default().bg(bg))));
        lines.push(Line::from(spans));
    }
    lines
}

/// The keys the view answers, at its foot: each a button for its key.
fn keys_line(area: Rect, hits: &mut HitMap) -> Line<'static> {
    const KEYS: [(&str, &str); 7] = [("h/l", "note"), ("j/k", "move"), ("Q", "correct"), ("~", "drift"), ("t", "cut"), ("g", "join"), ("esc", "back")];
    let y = area.bottom() - 1;
    let mut text = String::from(" ");
    for (i, (keys, words)) in KEYS.iter().enumerate() {
        if i > 0 {
            text += " \u{b7} ";
        }
        // Each single letter of a key a button for itself; "esc" is the
        // hint bar's.
        if keys.len() <= 3 && *keys != "esc" {
            for (at, key) in keys.chars().enumerate().filter(|(_, c)| *c != '/') {
                let x = area.x + (text.chars().count() + at) as u16;
                hits.add(Rect::new(x, y, 1, 1).intersection(area), Target::TabKey(ClipTab::PianoRoll, key));
            }
        }
        text += &format!("{keys} {words}");
    }
    Line::from(Span::styled(text, theme::muted()))
}

/// The playhead and a cut being placed, down the grid, over what is there.
fn marks(buf: &mut ratatui::buffer::Buffer, plot: &Plot, nav: &NavState, snap: &TransportSnapshot, open: &PitchOpen) {
    let mut line = |frame: f64, colour: Color| {
        let x = plot.col_of(frame.max(0.0) as u64);
        let Ok(x) = u16::try_from(x) else { return };
        if x >= plot.rect.width {
            return;
        }
        for row in 0..plot.rows as u16 {
            if let Some(cell) = buf.cell_mut((plot.rect.x + x, plot.rect.y + row)) {
                if cell.symbol() == " " {
                    cell.set_char('\u{2502}');
                }
                cell.set_fg(colour);
            }
        }
    };
    if let Some(at) = open.cut {
        line(at as f64, theme::amber_val());
    }
    if let Some(place) = nav.pitch_place().filter(|_| snap.playing) {
        // The playhead's frame of the take, while it is inside the clip.
        let seconds = nav.tempo.seconds_at(snap.position_ticks) - nav.tempo.seconds_at(place.start_tick);
        let frame = place.first_frame as f64 + seconds * f64::from(place.rate);
        if seconds >= 0.0 && frame < (place.first_frame + place.frames) as f64 {
            line(frame, theme::playhead_fg());
        }
    }
}
