//! The transport at the top of the screen: two rows on a screen of 24 rows
//! or more ([`two_row`]), one below that ([`one_row`]). Both lay out the
//! same fields ([`fields`]) — the cells the transport cursor walks are the
//! same cells in either — and both draw the same song strip ([`minimap`]).
//! Both start after the buttons at the top left ([`buttons`]).

mod beat;
mod buttons;
mod fields;
pub(crate) mod minimap;
mod one_row;
mod two_row;

use super::*;
pub(super) use beat::{position_text, write_position};

/// The screen height from which the transport takes two rows.
pub(super) const TWO_ROWS_FROM: u16 = 24;

/// How many rows the transport takes on a screen `screen_height` tall.
pub(super) fn transport_rows(screen_height: u16) -> u16 {
    if screen_height >= TWO_ROWS_FROM { 2 } else { 1 }
}

pub(super) fn render_top_bar(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    // Anywhere on the bar focuses the transport; its cells lie on top.
    hits.add(area, Target::Pane(Pane::Transport));
    // In a window the whole bar glows a panel's worth brighter; what is
    // drawn dim (a switch that is off) still gives off nothing.
    crate::pixels::light(area, crate::pixels::PANEL);
    let area = buttons::render(frame, area, nav, hits);
    if area.height >= 2 {
        two_row::render(frame, area, nav, snap, hits);
    } else {
        one_row::render(frame, area, nav, snap, hits);
    }
}

/// Real time at the playhead, through every tempo change: `01:42.50`.
fn clock(nav: &NavState, snap: &TransportSnapshot) -> String {
    let secs = nav.tempo.seconds_at(snap.position_ticks).max(0.0);
    format!("{:02}:{:05.2}", (secs / 60.0) as u32, secs % 60.0)
}
