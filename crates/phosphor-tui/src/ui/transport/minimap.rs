//! The song strip: the whole song in one row of the transport — how busy
//! it is, in braille, on its sections' colours, with the loop's band and
//! the playhead — so where the song is reads without scrolling the lanes.
//!
//! Drawn every frame, so drawn cheaply: one pass over the clips adds each
//! clip's span to a fixed array of dot columns, one pass over the columns
//! walks the sections beside them, and nothing is allocated.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::state::NavState;
use phosphor_core::transport::TransportSnapshot;

use super::super::kit::plot::{braille_bit, braille_char};
use crate::theme::{self, blend};

/// The widest strip drawn; past it the strip stops rather than allocating.
const MOST_COLUMNS: usize = 512;

/// The shortest song the strip spans, in bars: a new song's first clip
/// should not fill the strip from end to end.
const LEAST_BARS: i64 = 8;

/// Where the strip's span ends: the song's end, the loop and the playhead
/// all inside it, rounded up to a bar line.
pub(crate) fn span_end(nav: &NavState, snap: &TransportSnapshot) -> i64 {
    let map = &nav.tempo;
    let mut end = phosphor_app::timeline::arranged_end(&nav.tracks, map).unwrap_or(0);
    if nav.loop_editor.enabled || nav.loop_editor.active {
        end = end.max(nav.loop_editor.end);
    }
    end = end.max(snap.position_ticks + 1).max(map.bar_start(LEAST_BARS));
    map.bar_at_or_after(end).max(1)
}

/// The strip drawn into `area`, and its columns a click's: the whole song
/// across them, as [`render`] lays it.
pub(in crate::ui) fn render_clickable(buf: &mut Buffer, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut crate::ui::hit::HitMap) {
    render(buf, area, nav, snap);
    let area = area.intersection(buf.area);
    let w = area.width.min(MOST_COLUMNS as u16);
    if w >= 4 && area.height > 0 {
        hits.add(Rect { width: w, ..area }, crate::ui::hit::Target::SongStrip);
    }
}

/// Draw the strip into `area`: one row of activity, or — two rows tall —
/// activity over the sections' names.
pub(in crate::ui) fn render(buf: &mut Buffer, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
    let area = area.intersection(buf.area);
    let w = usize::from(area.width).min(MOST_COLUMNS);
    if w < 4 || area.height == 0 {
        return;
    }
    let bg = theme::bg_val();
    let end = span_end(nav, snap);
    let dots_across = w * 2;
    let dot_of = |tick: i64| ((tick.max(0) as f64 / end as f64) * dots_across as f64) as usize;
    let col_of = |tick: i64| ((tick.max(0) as f64 / end as f64) * w as f64) as usize;

    // How many clips sound under each dot column. Once over every clip a
    // frame: the strip is the whole song, so the whole song is its input;
    // a few hundred clips, each a range add into a fixed array.
    let mut busy = [0u16; MOST_COLUMNS * 2];
    // Whether a heard clip is playing now: the strip then glows just
    // behind the playhead, the light travelling with it.
    let mut playing = false;
    for (ti, track) in nav.tracks.iter().enumerate().filter(|(_, t)| !t.is_bus()) {
        for clip in track.clips.iter().filter(|c| c.sounds()) {
            let a = dot_of(clip.start_tick).min(dots_across);
            let b = dot_of(clip.start_tick + clip.length_ticks).max(a + 1).min(dots_across);
            for d in &mut busy[a..b] {
                *d = d.saturating_add(1);
            }
            // Heard is asked of the clips under the playhead only.
            playing = playing || super::super::motion::sparks::clip_lit(nav, snap, ti, clip);
        }
    }
    let busiest = busy[..dots_across].iter().copied().max().unwrap_or(0).max(1);

    let rows = if area.height >= 2 { area.height - 1 } else { 1 };
    let dots_down = usize::from(rows) * 4;
    let played = col_of(snap.position_ticks);
    // The glow's tail: the bar the playhead is in, its length in this
    // bar's own signature, behind it — two columns at least, so it shows on
    // a long song.
    let bar = nav.tempo.position(snap.position_ticks).bar;
    let bar_len = nav.tempo.bar_start(bar + 1) - nav.tempo.bar_start(bar);
    let trail_from = col_of(snap.position_ticks - bar_len).min(played.saturating_sub(2));
    let sections = nav.tempo.sections();
    let mut section = None::<usize>;
    let looped = (nav.loop_editor.enabled || nav.loop_editor.active)
        .then(|| (col_of(nav.loop_editor.start), col_of(nav.loop_editor.end).max(col_of(nav.loop_editor.start) + 1)));
    for cx in 0..w {
        // The section this column is in, walked along with the columns.
        let mid = ((cx as f64 + 0.5) / w as f64 * end as f64) as i64;
        while section.map_or(0, |s| s + 1) < sections.len() && sections[section.map_or(0, |s| s + 1)].tick <= mid {
            section = Some(section.map_or(0, |s| s + 1));
        }
        let name = section.map(|s| sections[s].name.as_ref());
        let ink = name.map_or(theme::highlight_val(), theme::section_color);
        let glow = if playing { super::super::motion::sparks::trail_strength(cx, trail_from, played) } else { 0 };
        let ink = if glow > 0 {
            blend(ink, super::super::motion::sparks::glow_colour(), glow)
        } else if cx <= played {
            ink
        } else {
            blend(bg, ink, 55)
        };
        let mut fill = name.map_or(bg, theme::minimap_section);
        if let Some((a, b)) = looped {
            if (a..b).contains(&cx) {
                fill = theme::loop_band();
                if cx == a || cx + 1 == b {
                    fill = blend(fill, theme::glow().accent, 30);
                }
            }
        }
        for row in 0..rows {
            let mut bits = 0u8;
            for (half, right) in [(0, false), (1, true)] {
                let level = busy[cx * 2 + half];
                let tall = (usize::from(level) * dots_down).div_ceil(usize::from(busiest));
                for dot in 0..4 {
                    // Dots counted from the bottom of the strip.
                    let from_bottom = (usize::from(rows - 1 - row)) * 4 + (3 - dot);
                    if from_bottom < tall {
                        bits |= braille_bit(dot, right);
                    }
                }
            }
            let cell = &mut buf[(area.x + cx as u16, area.y + row)];
            cell.set_char(if bits == 0 { ' ' } else { braille_char(bits) }).set_style(Style::default().fg(ink).bg(fill));
        }
        if area.height >= 2 {
            let cell = &mut buf[(area.x + cx as u16, area.y + rows)];
            cell.set_char(' ').set_style(Style::default().fg(ink).bg(fill));
        }
    }

    // The sections' names under the activity, each from its own start.
    if area.height >= 2 {
        let y = area.y + rows;
        let here = nav.tempo.section_at(snap.position_ticks);
        for (i, point) in sections.iter().enumerate() {
            let a = col_of(point.tick);
            let b = sections.get(i + 1).map_or(w, |next| col_of(next.tick)).min(w);
            let room = b.saturating_sub(a + 1);
            let lit = here == Some(i);
            let style = Style::default()
                .fg(if lit { theme::section_color(&point.name) } else { blend(bg, theme::section_color(&point.name), 70) })
                .add_modifier(if lit { Modifier::BOLD } else { Modifier::empty() });
            for (k, ch) in point.name.chars().take(room).enumerate() {
                let cell = &mut buf[(area.x + (a + 1 + k) as u16, y)];
                cell.set_char(ch);
                cell.fg = style.fg.unwrap_or(bg);
                cell.modifier = style.add_modifier;
            }
        }
    }

    // The playhead, down every row.
    if played < w {
        for row in 0..area.height {
            let cell = &mut buf[(area.x + played as u16, area.y + row)];
            cell.set_bg(theme::playhead_bg());
            if cell.symbol() == " " {
                cell.set_char('\u{2502}').set_fg(theme::playhead_fg());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_app::state::initial_tracks;

    fn snap(at: i64) -> TransportSnapshot {
        let t = phosphor_core::transport::Transport::new(120.0);
        t.set_position(at);
        t.snapshot()
    }

    /// An empty song is a strip with the playhead on it, at any width,
    /// and a strip too narrow to mean anything is left alone.
    #[test]
    fn an_empty_song_draws_a_playhead_and_nothing_breaks() {
        let nav = NavState::new(initial_tracks());
        for w in [1u16, 3, 4, 17, 600] {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, 2));
            render(&mut buf, Rect::new(0, 0, w, 2), &nav, &snap(0));
            if w >= 4 {
                assert_eq!(buf[(0, 0)].symbol(), "\u{2502}", "no playhead at width {w}");
            }
        }
    }
}
