//! App methods: the mouse on the ruler's strip (Space+T) — a click puts
//! the cursor on that row at that bar, a double click is `a` there, and a
//! click on the bar numbers under the strip moves the cursor along its
//! row. The right-click's menus are `context_menu`'s.
//!
//! Every click moves the same cursor the keys move, so h/l and j/k carry
//! on from wherever the pointer put it.

use super::*;
use crate::state::ruler::RulerRow;

impl App {
    /// The cursor's tick for a click at column `x` on `row`: the bar under
    /// it, or the beat on a row walking beats (`g`).
    pub(super) fn strip_tick(&self, row: RulerRow, x: u16) -> Option<i64> {
        let tick = self.lane_tick_within(x)?.max(0);
        let map = &self.nav.tempo;
        let bar = map.bar_start(map.bar_at(tick));
        if !(self.nav.ruler.beats && row.walks_beats()) {
            return Some(bar);
        }
        let beat = map.signature_at(tick).beat_ticks();
        Some(bar + (tick - bar) / beat * beat)
    }

    /// A click on `row` of the strip at the pointer: the cursor there — a
    /// point being carried put down where it was first — and, the second
    /// of two, `a` there. On the row's name, at the left, the row is
    /// picked and the cursor keeps its bar.
    pub(super) fn click_strip(&mut self, row: RulerRow, double: bool) {
        let tick = self.mouse.at.and_then(|(x, _)| self.strip_tick(row, x)).unwrap_or_else(|| {
            let (map, cursor) = (&self.nav.tempo, self.nav.ruler.cursor);
            if row.on_bars() { map.bar_start(map.bar_at(cursor)) } else { cursor }
        });
        self.ruler_on(row, tick);
        if double {
            self.press_code(KeyCode::Char('a'), KeyModifiers::NONE);
        }
    }
}
