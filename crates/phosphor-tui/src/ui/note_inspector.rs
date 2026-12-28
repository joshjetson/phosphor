//! The note inspector: on a wide screen, the columns right of the piano
//! roll say what the cursor is on — the note's name and place, its length,
//! its velocity as a bar and a number, the chord it sounds in and whether
//! it is in the song's key — and how the clip's velocities spread, which
//! shows a part played flat by a machine at a glance. With columns
//! highlighted it sums them up instead.
//!
//! While the song plays the same box shows the live lanes instead (see
//! [`super::note_lanes`]), with the cursor's note on its bottom row.
//!
//! It only reads: every key stays on the roll. It takes no room the roll
//! needs — below [`WIDE_FROM`] columns it is not drawn at all — and the
//! keys and the drawing ask [`inspector_width`] for the same answer.

use super::*;
use phosphor_core::clip::NoteSnapshot;

use super::kit::short::Short;

/// The screen width from which the inspector is drawn.
const WIDE_FROM: u16 = 150;

/// How wide it is, frame included.
const WIDTH: u16 = 28;

/// The columns the inspector takes on a screen `screen_w` wide.
pub(crate) fn inspector_width(screen_w: u16) -> u16 {
    if screen_w >= WIDE_FROM { WIDTH } else { 0 }
}

/// A note's length as the note value a musician names it by — `1/8`,
/// `3/16`, `2/1` — or, played freely to a length no value is, in beats.
fn length_words(ticks: i64) -> String {
    let mut out = String::new();
    write_length(&mut out, ticks);
    out
}

/// [`length_words`], written into `out`.
fn write_length(out: &mut impl std::fmt::Write, ticks: i64) {
    let beat = phosphor_core::transport::Transport::PPQ;
    let whole = 4 * beat;
    let ticks = ticks.max(1);
    let (mut a, mut b) = (ticks, whole);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let _ = match whole / a {
        d if d > 64 => write!(out, "{:.2} beats", ticks as f64 / beat as f64),
        d => write!(out, "{}/{d}", ticks / a),
    };
}

/// The note under the roll's cursor: the edit cursor's in edit mode, else
/// the note on the cursor's row in its column.
fn under_cursor<'a>(nav: &NavState, clip: &'a Clip) -> Option<&'a NoteSnapshot> {
    let pr = &nav.clip_view.piano_roll;
    let index = if pr.edit_mode { Some(pr.edit_cursor) } else { pr.note_under_cursor(clip) };
    clip.notes.get(index?)
}

/// The note under the cursor in one line — `C4 1.2.3 1/8 v96` — for the
/// live lanes' bottom row, so what the cursor is on is still said while
/// the song plays.
/// Written into `out`, a line on the stack — drawn every frame while the
/// song plays, it allocates nothing. Answers whether there was a note.
fn cursor_line(nav: &NavState, clip: &Clip, out: &mut Short<40>) -> bool {
    use std::fmt::Write;
    let Some(n) = under_cursor(nav, clip) else { return false };
    let _ = write!(out, "{}{} ", phosphor_midi::note::pitch_class_name(n.note), phosphor_midi::note::octave_of(n.note));
    super::transport::write_position(out, &nav.tempo, clip.start_tick + n.start_tick);
    let _ = out.write_char(' ');
    write_length(out, n.duration_ticks);
    let _ = write!(out, " v{}", n.velocity);
    true
}

/// The box, framed, in `area`: the live lanes while the song plays or the
/// keys are played (see [`super::note_lanes`]), else the inspector.
///
/// A few passes over the open clip's notes a frame — the note under the
/// cursor, the chord it sounds in, the spread — and no more: one clip, the
/// one the roll beside it is already drawing note by note.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
    if area.width < 12 || area.height < 4 {
        return;
    }
    let Some(track) = nav.active_clip_track() else { return };
    let tc = theme::track_color(track.color_index);
    // No title: what the box is says itself.
    let block = Block::default().borders(ratatui::widgets::Borders::ALL).border_style(theme::border_style());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    // The lanes need no clip of this track's own: a track about to have
    // its first take recorded still sees the others coming down the road.
    if super::note_lanes::showing(nav, snap, inner) {
        let mut line = Short::new();
        let summary = nav.active_clip().filter(|clip| cursor_line(nav, clip, &mut line)).map(|_| line.as_str());
        super::note_lanes::render(frame, inner, nav, snap, summary);
        return;
    }
    let Some(clip) = nav.active_clip() else { return };
    let notes = clip.notes.as_slice();
    let clip_len = clip.content_ticks().max(1);
    let pr = &nav.clip_view.piano_roll;
    let label = |s: &str| Span::styled(format!("{s:<8}"), theme::muted());
    let mut lines: Vec<Line> = Vec::new();

    if let Some((from, to)) = pr.highlight_range() {
        // The highlighted columns, summed up.
        let cols = pr.column_count.max(1) as i64;
        let (a, b) = (from as i64 * clip_len / cols, (to as i64 + 1) * clip_len / cols);
        let held: Vec<&NoteSnapshot> = notes.iter().filter(|n| n.start_tick >= a && n.start_tick < b).collect();
        let (lo, hi) = held.iter().fold((127u8, 0u8), |(l, h), n| (l.min(n.velocity), h.max(n.velocity)));
        lines.push(Line::from(Span::styled(format!("{} notes", held.len()), theme::bright().add_modifier(Modifier::BOLD))));
        if !held.is_empty() {
            lines.push(Line::from(vec![label("vel"), Span::styled(format!("{lo}\u{2013}{hi}"), theme::normal())]));
        }
        lines.push(Line::from(vec![label("spans"), Span::styled(length_words(b - a), theme::normal())]));
    } else if let Some(n) = under_cursor(nav, clip) {
        let accent = theme::glow().accent;
        let at = super::transport::position_text(&nav.tempo, clip.start_tick + n.start_tick);
        lines.push(Line::from(vec![
            Span::styled(phosphor_midi::note::note_name(n.note), Style::default().fg(accent).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  on {at}"), theme::normal()),
        ]));
        lines.push(Line::from(vec![label("length"), Span::styled(length_words(n.duration_ticks), theme::normal())]));
        // Velocity: a bar and the number beside it.
        let bar_w = usize::from(inner.width.saturating_sub(13)).max(4);
        let lit = (usize::from(n.velocity) * bar_w).div_ceil(127);
        lines.push(Line::from(vec![
            label("vel"),
            Span::styled("\u{2588}".repeat(lit), Style::default().fg(theme::dim_color(tc, 90))),
            Span::styled("\u{00b7}".repeat(bar_w - lit), theme::dim()),
            Span::styled(format!(" {:>3}", n.velocity), theme::normal()),
        ]));
        // The chord it sounds in: every note of the clip sounding where it
        // starts.
        let together: Vec<u8> = notes
            .iter()
            .filter(|m| !m.muted && m.start_tick <= n.start_tick && m.start_tick + m.duration_ticks > n.start_tick)
            .map(|m| m.note)
            .collect();
        if together.len() >= 3 {
            if let Some(chord) = phosphor_app::chords::identify(&together) {
                lines.push(Line::from(vec![label("chord"), Span::styled(chord.name(), Style::default().fg(tc).add_modifier(Modifier::BOLD))]));
            }
        }
        // In the song's key — said only when the song has one.
        if let Some(key) = nav.chords.key() {
            let inside = key.mask() & (1 << (n.note % 12)) != 0;
            let (mark, colour) = if inside { ("\u{2713}", theme::glow().meter_lo) } else { ("out", theme::rec_active_val()) };
            lines.push(Line::from(vec![label("in key"), Span::styled(format!("{} {mark}", key.name()), Style::default().fg(colour))]));
        }
    } else {
        lines.push(Line::from(Span::styled("no note here", theme::dim())));
    }
    frame.render_widget(Paragraph::new(lines), inner);

    // How the clip's velocities spread, soft to hard, three rows tall.
    let hist_h = 3u16;
    if inner.height < 9 || notes.is_empty() {
        return;
    }
    let y = inner.bottom() - hist_h - 2;
    frame.render_widget(Paragraph::new(Span::styled("velocity spread", theme::muted())), Rect::new(inner.x, y, inner.width, 1));
    const BINS: usize = 10;
    let mut bins = [0u32; BINS];
    for n in notes {
        bins[(usize::from(n.velocity) * BINS / 128).min(BINS - 1)] += 1;
    }
    let most = bins.iter().copied().max().unwrap_or(1).max(1);
    let eighths = ['\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];
    let buf = frame.buffer_mut();
    let ink = Style::default().fg(theme::dim_color(tc, 80)).bg(theme::bg_val());
    for (i, &count) in bins.iter().enumerate() {
        let x = inner.x + 1 + i as u16 * 2;
        let tall = (count * u32::from(hist_h) * 8).div_ceil(most);
        for row in 0..hist_h {
            let from_bottom = u32::from(hist_h - 1 - row) * 8;
            let fill = tall.saturating_sub(from_bottom).min(8);
            if fill > 0 {
                super::kit::put_char(buf, x, y + 1 + row, eighths[fill as usize - 1], ink);
            }
        }
    }
    super::kit::put_str(buf, inner.x, inner.bottom() - 1, "soft", theme::dim());
    super::kit::put_str(buf, inner.x + 17, inner.bottom() - 1, "hard", theme::dim());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lengths read as the note values a musician names them by.
    #[test]
    fn lengths_read_as_note_values() {
        assert_eq!(length_words(480), "1/8");
        assert_eq!(length_words(720), "3/16");
        assert_eq!(length_words(3840), "1/1");
        assert_eq!(length_words(7680), "2/1");
    }

    #[test]
    fn the_inspector_only_takes_a_wide_screen() {
        assert_eq!(inspector_width(149), 0);
        assert_eq!(inspector_width(160), WIDTH);
    }
}
