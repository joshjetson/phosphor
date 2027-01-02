//! The signal through the open effect, on its panel: a row of two meters
//! along the bottom of every built-in effect's panel and face — what goes
//! in and what comes out — and, behind an EQ's or a filter's curve, the
//! spectrum of both (see `kit::pictures::signal`). `i` steps what is shown:
//! in and out, out alone, nothing.

use phosphor_app::analyser::{Analyser, Which, LEVEL_FLOOR_DB};

use super::*;
use crate::ui::kit::meter::{meter_h, Level};
use crate::ui::kit::put_str;
use crate::ui::kit::pictures::signal::Behind;

/// The fewest rows a panel keeps for itself before it gives one to the
/// meters: at 60×16 the pane has this and more.
const STRIP_MIN_ROWS: u16 = 6;

/// The analyser, while it listens at the open panel's slot `index` and the
/// view is on.
pub(super) fn listening(nav: &NavState, index: usize) -> Option<&Analyser> {
    nav.analyser.as_deref().filter(|a| a.aim().slot == index && nav.analyser_view.on())
}

/// What to draw behind a frequency curve on the open panel.
pub(super) fn behind(nav: &NavState, index: usize) -> Option<Behind<'_>> {
    listening(nav, index).map(|analyser| Behind { analyser, with_in: nav.analyser_view.shows_in() })
}

/// The panel's room and the meters' row under it, when the analyser is
/// listening here and the pane can spare the row.
pub(super) fn split(area: Rect, nav: &NavState, index: usize) -> (Rect, Option<(Rect, &Analyser)>) {
    match listening(nav, index) {
        Some(analyser) if area.height > STRIP_MIN_ROWS => {
            let row = Rect { y: area.bottom() - 1, height: 1, ..area };
            (Rect { height: area.height - 1, ..area }, Some((row, analyser)))
        }
        _ => (area, None),
    }
}

/// A level as the meters' row reads it: `-12.3`, or `-∞` under the floor.
fn reading(db: f32) -> String {
    if db <= LEVEL_FLOOR_DB {
        "  -\u{221e}".into()
    } else {
        format!("{db:>5.1}")
    }
}

/// The meters' row: ` in ▕━━━━  ▏ -12.3   out ▕━━━   ▏ -14.1`, the two
/// meters sharing what the words leave; out alone when the view says so.
pub(super) fn strip(buf: &mut Buffer, row: Rect, nav: &NavState, analyser: &Analyser) {
    let sides: &[(Which, &str)] = if nav.analyser_view.shows_in() { &[(Which::In, " in "), (Which::Out, "  out ")] } else { &[(Which::Out, " out ")] };
    let words: u16 = sides.iter().map(|(_, label)| label.len() as u16 + 6).sum();
    let meter = (row.width.saturating_sub(words) / sides.len() as u16).min(40);
    if meter < 3 {
        return;
    }
    let mut x = row.x;
    for &(which, label) in sides {
        put_str(buf, x, row.y, label, theme::muted());
        x += label.len() as u16;
        let db = analyser.level_db(which);
        meter_h(buf, x, row.y, meter, Level { db, peak_db: db, clipped: db >= 0.0 }, theme::bg_val());
        x += meter;
        put_str(buf, x, row.y, &format!(" {}", reading(db)), if db >= 0.0 { theme::amber_bright() } else { theme::normal() });
        x += 6;
    }
}
