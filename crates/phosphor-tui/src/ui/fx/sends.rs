//! UI rendering: the sends block at the foot of a track's `[trk fx]` rack —
//! one row a return, `A rvb ▇▇▍····· 35%`, and `+ new return` — the clean way
//! to see and set where a track sends (see `app::sends_block`). A Dream
//! layer's rack ends in the same block, its own sends in it (see
//! `app::dream_rack`).

use super::*;

use phosphor_app::state::TrackState;
use phosphor_core::fx::ReturnSlot;

/// Whose sends a block shows.
pub(super) enum Sender<'a> {
    /// A track's or a group's, its LFOs marked on them, and `+ new return`
    /// under them.
    Track(&'a TrackState),
    /// A Dream layer's, by the return's letter.
    Layer(&'a phosphor_app::dream::Layer),
}

impl Sender<'_> {
    fn gain(&self, nav: &NavState, slot: ReturnSlot) -> f32 {
        match self {
            Self::Track(track) => track.send(slot),
            Self::Layer(layer) => nav.return_place(slot).map_or(0.0, |place| phosphor_app::dream::fx::send(layer, place)),
        }
    }
}

/// The block, its lines pushed onto `lines` in the rack's own column and
/// its hits onto `hits` by line. Not on a return or the master, which send
/// nowhere. Answers the line the cursor is on, when it is in the block.
pub(super) fn block(
    lines: &mut Vec<Line<'static>>,
    hits: &mut Vec<(Rect, usize, Target)>,
    area: Rect,
    nav: &NavState,
    sender: &Sender<'_>,
    focused: bool,
) -> Option<usize> {
    if let Sender::Track(track) = sender {
        if nav.sends_rows(track) == 0 {
            return None;
        }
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
        let gain = sender.gain(nav, slot);
        let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else if gain > 0.0 { theme::normal() } else { theme::dim() };
        let name = phosphor_app::state::elide_right(&nav.strip_name(row), 5);
        // A track's send turns under the pointer; a layer's row is picked,
        // its keys turning it.
        let hit = match sender {
            Sender::Track(_) => Target::Control(Control::Send(slot)),
            Sender::Layer(_) => Target::Row(List::Rack, start + place),
        };
        hits.push((area, lines.len(), hit));
        let target = phosphor_app::lfo::Target::Send(slot);
        // An LFO's place drawn on the bar's own law: its knob position is
        // a gain, read back through the send's taper and put in percent. A
        // layer's sends have no LFOs: they are a track's.
        let (label, swing) = match sender {
            Sender::Track(track) => {
                let mark = crate::ui::lfo::Mark::of(nav, track, target);
                let swing = mark
                    .swing
                    .zip(phosphor_app::lfo::taper(track, target).ok())
                    .map(|(at, taper)| phosphor_app::sends::percent(taper.value(at)) / 100.0);
                (mark.name(&name, 5), swing)
            }
            Sender::Layer(_) => (format!("{name:<5}"), None),
        };
        let percent = phosphor_app::sends::percent(gain) / 100.0;
        lines.push(Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("{} ", phosphor_app::state::returns::place_letter(place)), style),
            Span::styled(label, style),
            Span::styled(" ", theme::bg()),
            Span::styled(crate::ui::kit::meter::send_bar(percent, bar_w, swing), if here { theme::amber() } else { theme::muted() }),
            Span::styled(format!(" {:>4}", phosphor_app::sends::words(gain)), if here { theme::amber() } else { theme::dim() }),
        ]));
    }
    if matches!(sender, Sender::Layer(_)) {
        return cursor_line;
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
