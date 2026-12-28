//! UI rendering: the sends block at the foot of a track's `[trk fx]` rack —
//! one row a return, `A rvb ▇▇▍····· 35%`, and `+ new return` — the clean way
//! to see and set where a track sends (see `app::sends_block`).

use super::*;

use phosphor_app::state::TrackState;

/// The block, its lines pushed onto `lines` in the rack's own column and
/// its hits onto `hits` by line. Not on a return or the master, which send
/// nowhere. Answers the line the cursor is on, when it is in the block.
pub(super) fn block(
    lines: &mut Vec<Line<'static>>,
    hits: &mut Vec<(Rect, usize, Target)>,
    area: Rect,
    nav: &NavState,
    track: &TrackState,
    focused: bool,
) -> Option<usize> {
    if nav.sends_rows(track) == 0 {
        return None;
    }
    let w = usize::from(area.width);
    let start = nav.sends_start();
    let cursor = nav.clip_view.fx_cursor;
    let mut cursor_line = None;
    lines.push(Line::from(Span::styled(" sends", theme::dim())));
    // Marker, letter and name, then the bar, then the amount: the bar takes
    // all the column has left.
    let bar_w = w.saturating_sub(16).clamp(3, 24);
    for (place, (row, slot)) in nav.returns().enumerate() {
        let here = focused && cursor == start + place;
        if cursor == start + place {
            cursor_line = Some(lines.len());
        }
        let gain = track.send(slot);
        let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else if gain > 0.0 { theme::normal() } else { theme::dim() };
        let name = phosphor_app::state::elide_right(&nav.strip_name(row), 5);
        hits.push((area, lines.len(), Target::Control(Control::Send(slot))));
        let target = phosphor_app::lfo::Target::Send(slot);
        let mark = crate::ui::lfo::Mark::of(nav, track, target);
        let percent = phosphor_app::sends::percent(gain) / 100.0;
        // An LFO's place drawn on the bar's own law: its knob position is
        // a gain, read back through the send's taper and put in percent.
        let swing = mark
            .swing
            .zip(phosphor_app::lfo::taper(track, target).ok())
            .map(|(at, taper)| phosphor_app::sends::percent(taper.value(at)) / 100.0);
        lines.push(Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("{} ", phosphor_app::state::returns::place_letter(place)), style),
            Span::styled(mark.name(&name, 5), style),
            Span::styled(" ", theme::bg()),
            Span::styled(crate::ui::kit::meter::send_bar(percent, bar_w, swing), if here { theme::amber() } else { theme::muted() }),
            Span::styled(format!(" {:>4}", phosphor_app::sends::words(gain)), if here { theme::amber() } else { theme::dim() }),
        ]));
    }
    let new_row = start + nav.returns().count();
    let here = focused && cursor == new_row;
    if cursor == new_row {
        cursor_line = Some(lines.len());
    }
    hits.push((area, lines.len(), Target::Row(List::Rack, new_row)));
    let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::dim() };
    let words = if nav.free_return_slot().is_some() { "+ new return" } else { "8 returns, the most" };
    lines.push(Line::from(vec![Span::styled(if here { " \u{25B6} " } else { "   " }, style), Span::styled(words, style)]));
    cursor_line
}
