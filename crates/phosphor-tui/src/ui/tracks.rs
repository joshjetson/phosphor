//! UI rendering: tracks — the rows of the tracks pane, each a header
//! ([`super::track_header`]) beside its lane ([`super::lanes`]).

use super::*;

pub(super) fn render_tracks(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    use phosphor_app::envelope::rows::PaneRow;
    let rows = nav.pane_rows();
    let solo_on = nav.tracks.iter().any(|t| t.soloed);
    let links = phosphor_app::state::LinkCensus::of(&nav.tracks);
    let held_link = match nav.track_element {
        TrackElement::Clip(i) if nav.focused_pane == Pane::Tracks && nav.track_selected => {
            nav.tracks.get(nav.track_cursor).and_then(|t| t.clips.get(i)).and_then(|c| links.live(c))
        }
        _ => None,
    };

    for (vi, &row) in rows.iter().enumerate() {
        let y = area.y + vi as u16 * TRACK_H;
        if y + TRACK_H > area.y + area.height { break; }
        let ai = match row {
            PaneRow::Track(ai) => ai,
            PaneRow::Lane(ai) => {
                super::envelope_lane::render_lane_row(frame, Rect::new(area.x, y, area.width, TRACK_H), nav, ai, snap, hits);
                continue;
            }
            PaneRow::Take(ai, take) => {
                super::take_lanes::render_take_row(frame, Rect::new(area.x, y, area.width, TRACK_H), nav, ai, take, snap, hits);
                continue;
            }
        };
        let track = &nav.tracks[ai];

        let cur = nav.focused_pane == Pane::Tracks && nav.track_cursor == ai && !nav.cursor_on_lane();
        let sel = cur && nav.track_selected;
        let dim = track.muted || (solo_on && !nav.heard_under_solo(ai));
        let (vu_l, vu_r) = track.vu_levels();

        let ctx = TrackCtx {
            track, index: ai, is_cursor: cur, is_selected: sel,
            is_dimmed: dim, vu_level: if dim { 0.0 } else { vu_l.max(vu_r) }, nav,
            links: &links, held_link,
        };

        let r = Rect::new(area.x, y, area.width, TRACK_H);
        render_track_row(frame, r, &ctx, snap, hits);
    }

    // Rows above and below the pane are said in the gutter between the
    // headers and the lanes, where an arrow covers nothing a row needs —
    // drawn over the header, it hid the last row's pan and sends. Muted,
    // in the rule's own colour: amber, beside a lane's line, it read as the
    // playhead's marker gone astray.
    let header_w = header_width(area.width);
    if area.width > header_w && area.height > 0 {
        let gutter = area.x + header_w;
        if nav.can_scroll_up() {
            frame.render_widget(Span::styled("\u{25B2}", theme::muted()), Rect::new(gutter, area.y, 1, 1));
        }
        if nav.more_rows_below() {
            frame.render_widget(Span::styled("\u{25BC}", theme::muted()), Rect::new(gutter, area.bottom() - 1, 1, 1));
        }
    }
}

/// Under the buses of a song with nothing to play yet, the one thing to do
/// next, said where the tracks will go — and a click on it does it, as the
/// `+ add` over the headers does.
pub(super) fn render_empty_song(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    if area.height == 0 || nav.tracks.iter().any(|t| t.is_live() || t.is_group()) {
        return;
    }
    let words = elide_right("+ add a track \u{00b7} or spc a", usize::from(area.width));
    let w = words.chars().count() as u16;
    let at = Rect::new(area.x + area.width.saturating_sub(w) / 2, area.y, w, 1);
    frame.render_widget(Paragraph::new(Span::styled(words, theme::muted())), at);
    hits.add(at, Target::Action(SpaceAction::AddInstrument));
}

pub(super) fn render_track_row(frame: &mut Frame, area: Rect, ctx: &TrackCtx, snap: &TransportSnapshot, hits: &mut HitMap) {
    // The whole row selects its track; its cells and clips lie on top.
    hits.add(area, Target::Track(ctx.index, TrackElement::Label));
    let (head, lane) = row_columns(frame, area);
    render_header(frame, head, ctx, hits);
    render_clips(frame, lane, ctx, snap, hits);
}

/// A row of the pane split as every row is — a track's own, its automation
/// lane's, its takes' — into the header and the lane, the rule between
/// them drawn: so a lane under a track lines up with it, column for column.
pub(super) fn row_columns(frame: &mut Frame, area: Rect) -> (Rect, Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(header_width(area.width)), Constraint::Length(1), Constraint::Min(4)])
        .split(area);
    let sep: Vec<Line> = (0..area.height)
        .map(|_| Line::from(Span::styled("\u{2502}", theme::border_style())))
        .collect();
    frame.render_widget(Paragraph::new(sep), cols[1]);
    (cols[0], cols[2])
}
