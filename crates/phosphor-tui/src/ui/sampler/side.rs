//! The column beside the panel: what is on the kit, in whichever unit the
//! mode is in, and its rows as clicks. Pads have a pad list; zones have a
//! zone list, because in keys mode a list of eighty-eight keys would be a
//! list of the same sound twenty-four times.

use super::*;

pub(super) fn side_list(map: &Map, width: usize, height: usize) -> Vec<Line<'static>> {
    match map.state.mode {
        MapMode::Pads => pad_list(map, width, height),
        MapMode::Keys => zone_list(map, width, height),
    }
}

/// The side list's pads, first row first: each filled pad, or each zone's
/// lowest key — what a click on its row picks.
fn side_pads(state: &SamplerState) -> Vec<usize> {
    match state.mode {
        MapMode::Pads => state.occupied_pads().collect(),
        MapMode::Keys => state.zones.iter().map(|z| z.lo).collect(),
    }
}

/// Which of the side list's rows fit `height` lines under its heading,
/// scrolled to the one under the caret. The drawing and the clicks both
/// read it, so a click lands on the row drawn.
pub(super) fn side_shown(state: &SamplerState, height: usize) -> std::ops::Range<usize> {
    let (count, here) = match state.mode {
        MapMode::Pads => (state.occupied_pads().count(), state.occupied_pads().position(|p| p == state.cursor).unwrap_or(0)),
        MapMode::Keys => (state.zones.len(), state.cursor_zone().unwrap_or(0)),
    };
    crate::ui::kit::choices::shown(count, here, height.saturating_sub(1))
}

/// The side list's rows as clicks, the list drawn from `area`'s top line
/// (its heading) down: a row picks its pad, as playing its key does.
pub(super) fn register_side(hits: &mut HitMap, area: Rect, state: &SamplerState) {
    let pads = side_pads(state);
    let shown = side_shown(state, usize::from(area.height));
    for (line, i) in shown.enumerate() {
        let y = area.y + 1 + line as u16;
        if y < area.bottom() {
            hits.add(Rect { y, height: 1, ..area }, Target::Row(List::Kit, pads[i]));
        }
    }
}
