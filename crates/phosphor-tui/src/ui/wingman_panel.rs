//! The wingman's panel and its word on the roll.
//!
//! The panel names the source and how it is heard, says the chord it is
//! sounding now and the next one coming, and draws the keys to press on a
//! keyboard of their own — the roll is hidden while a panel is open. On
//! the roll, the chord and the next one stand at the right end of its top
//! row, the least the smallest screen keeps.

use super::keyboard::{KeyPaint, Shape};
use super::midi_fx_panel::put;
use super::*;
use phosphor_app::wingman::{self, sources};

/// The lowest and highest keys the panel's keyboard scrolls over.
const LOWEST: u8 = 21;
const HIGHEST: u8 = 108;

/// The panel for the wingman in `slot` of `track`.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, track: &TrackState, slot: usize, hits: &mut HitMap) {
    let Some(instance) = track.midi_fx.get(slot) else { return };
    let tracks = &nav.tracks;
    let found = instance.source.as_ref().and_then(|s| sources::find(tracks, s));
    let bright = theme::amber_bright().add_modifier(Modifier::BOLD);
    let mut y = 0u16;
    put(frame, area, y, Line::from(vec![
        Span::styled("  wingman ", bright),
        Span::styled("\u{00b7} lights another track's keys here", theme::dim()),
        Span::styled(if instance.bypass { "  \u{00b7} off" } else { "" }, theme::dim()),
    ]));
    y += 2;
    let source = match (&instance.source, found) {
        (Some(_), Some(i)) => Span::styled(tracks[i].name.clone(), bright),
        (Some(s), None) => Span::styled(format!("{} (missing) \u{00b7} h/l picks another", s.name), Style::default().fg(theme::rec_active_val())),
        (None, _) => Span::styled("none \u{00b7} h/l picks one", theme::dim()),
    };
    put(frame, area, y, Line::from(vec![Span::styled(" \u{25B6} source  ", bright), source]));
    // A click on the row lists the sources, as Enter does; a drag steps
    // them, as h/l do.
    if y < area.height {
        hits.add(Rect { y: area.y + y, height: 1, ..area }, Target::Control(Control::Fx(0)));
    }
    y += 1;
    if let Some(i) = found {
        // As the song has the shifters at the playhead: automation moves them.
        let at = wingman::At { tick: nav.playhead_ticks, seconds: nav.tempo.seconds_at(nav.playhead_ticks) };
        let shift = heard_words(wingman::heard(tracks, &tracks[i], at), wingman::carried(tracks, track, at));
        put(frame, area, y, Line::from(vec![Span::styled("   heard   ", theme::muted()), Span::styled(shift, theme::normal())]));
        y += 1;
    }
    // Now, when the roll's track is this one: what the wingman read for it.
    let view = nav.wingman.view();
    let reads_here = view.lit && wingman::lit_pair(nav).is_some_and(|(dest, _)| dest == nav.track_cursor);
    if reads_here {
        let mut line = vec![Span::styled("   now     ", theme::muted())];
        line.extend(chord_spans(view, true));
        put(frame, area, y, Line::from(line));
        y += 1;
    }
    let help_y = area.height.saturating_sub(1);
    // The keys to press, on a keyboard of their own, where there is room
    // for one above the keys' line.
    if reads_here && help_y > y + 3 {
        let rows = usize::from(help_y - y - 2).min(super::keyboard::ROWS);
        let shape = Shape { ivory: true, ..Shape::band(rows) };
        let width = usize::from(area.width);
        let (from, to) = span_of(view.keys);
        let lo = shape.window_lo(LOWEST, HIGHEST, width, from, to);
        let key = theme::wingman_key();
        let paint = |n: u8| {
            if view.keys & 1u128 << n != 0 {
                KeyPaint::lit(key)
            } else if view.classes & 1 << (n % 12) != 0 {
                // A shade of the lit colour over the key's own rest, so the
                // other octaves read as the same notes, softer — on ivory a
                // ground-coloured tint would read as a hole.
                let rest = if super::keyboard::is_black(n) { super::keyboard::black_rest() } else { theme::key_ivory() };
                KeyPaint::lit(theme::blend(rest, key, 40))
            } else {
                KeyPaint::plain(n)
            }
        };
        for (dy, line) in shape.draw(lo, HIGHEST, width, paint).into_iter().enumerate() {
            put(frame, area, y + 1 + dy as u16, line);
        }
    }
    put(frame, area, help_y, Line::from(Span::styled("  h/l source \u{00b7} enter list \u{00b7} m off \u{00b7} esc back", theme::dim())));
}

/// The lowest and highest key lit, or the middle of the keyboard when
/// none is.
fn span_of(keys: u128) -> (u8, u8) {
    if keys == 0 {
        return (48, 72);
    }
    (keys.trailing_zeros() as u8, 127 - keys.leading_zeros() as u8)
}

/// How the source is heard and how the keys here are, in words: `as
/// written`, `+3 st`, `as written and +7 st`, and the keys' own shift
/// after when they carry one.
fn heard_words(heard: wingman::Heard, carried: i32) -> String {
    let each: Vec<String> = heard.offsets().map(|k| if k == 0 { "as written".to_string() } else { format!("{k:+} st") }).collect();
    let mut words = each.join(" and ");
    if carried != 0 {
        words.push_str(&format!(" \u{00b7} keys here {carried:+} st"));
    }
    words
}

/// The chord now, and the next one after an arrow when one is coming —
/// `N.C.` when nothing sounds — in the wingman's colour.
fn chord_spans(view: &wingman::View, with_next: bool) -> Vec<Span<'_>> {
    let key = Style::default().fg(theme::wingman_key()).add_modifier(Modifier::BOLD);
    let mut spans = vec![Span::styled(view.chord.as_deref().unwrap_or("N.C."), key)];
    if let Some(next) = view.next.as_deref().filter(|_| with_next) {
        spans.push(Span::styled(" \u{2192} ", theme::muted()));
        spans.push(Span::styled(next, theme::muted()));
    }
    spans
}

/// The wingman's word on the roll: at the right end of `row`, the chord
/// the source sounds and the next one coming — `wingman` before them where
/// there is room, the next chord dropped before the current one is — or,
/// with its source gone, that it is.
pub(super) fn readout(frame: &mut Frame, row: Rect, nav: &NavState) {
    let view = nav.wingman.view();
    let spans = if view.lit {
        let full: usize = chord_spans(view, true).iter().map(Span::width).sum();
        let room = usize::from(row.width) / 2;
        let mut spans = Vec::new();
        if full + 9 <= room {
            spans.push(Span::styled("wingman ", theme::muted()));
        }
        spans.extend(chord_spans(view, full <= room));
        spans
    } else {
        match missing(nav) {
            Some(name) => vec![Span::styled(format!("{name} (missing)"), Style::default().fg(theme::rec_active_val()))],
            None => return,
        }
    };
    let width = spans.iter().map(Span::width).sum::<usize>() + 2;
    let w = (width as u16).min(row.width);
    let at = Rect { x: row.right().saturating_sub(w), width: w, ..row };
    let mut line = vec![Span::styled(" ", theme::bg())];
    line.extend(spans);
    line.push(Span::styled(" ", theme::bg()));
    frame.render_widget(Paragraph::new(super::fit_line(Line::from(line), usize::from(w))).style(theme::bg()), at);
}

/// The name of the roll's wingman's source, when it is switched on and
/// its source has been deleted.
fn missing(nav: &NavState) -> Option<String> {
    let (dest, _) = nav.clip_view_target?;
    let track = nav.tracks.get(dest)?;
    let slot = track.midi_fx.get(sources::wingman_slot(track)?).filter(|s| !s.bypass)?;
    let source = slot.source.as_ref()?;
    sources::find(&nav.tracks, source).is_none().then(|| source.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heard_shift_reads_in_words() {
        assert_eq!(heard_words(wingman::Heard::AS_WRITTEN, 0), "as written");
        assert_eq!(heard_words(wingman::Heard::AS_WRITTEN, -12), "as written \u{00b7} keys here -12 st");
    }

    #[test]
    fn the_keyboard_centres_on_what_is_lit() {
        assert_eq!(span_of(0), (48, 72));
        assert_eq!(span_of(1 << 57 | 1 << 67), (57, 67));
    }
}
