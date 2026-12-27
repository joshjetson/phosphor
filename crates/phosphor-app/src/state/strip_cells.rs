//! Which cells a strip's row has, and the cursor stepping over the rest.
//!
//! One answer for the drawing, the cursor, the hint bar and the mouse: a
//! cell this says a row lacks is not drawn there, `h`/`l` walk past it and
//! no click lands on it. A return has no solo, arm or sends of its own;
//! the master has none of those either; an audio track records an input
//! where an instrument follows chords.

use super::{TrackElement, TrackState};
use phosphor_core::project::TrackKind;

impl TrackState {
    /// Whether this strip's row has the cell `cell`.
    #[must_use]
    pub fn has_cell(&self, cell: TrackElement) -> bool {
        use TrackElement as E;
        // A return's and the master's own cells are on no track.
        let strip_only = matches!(cell, E::PrePost | E::Mono);
        match self.kind {
            // A return: its pan, and whether it feeds from before the
            // tracks' faders, on the routing line.
            TrackKind::Return(_) => matches!(cell, E::Label | E::Fx | E::Volume | E::Mute | E::Pan | E::PrePost),
            // A track's `+n` is there when it sends past B — a question of
            // the returns, which `NavState::step_cell` asks.
            // The master: its mono check, on the same line.
            TrackKind::Master => matches!(cell, E::Label | E::Fx | E::Volume | E::Mute | E::Mono),
            TrackKind::Audio => cell != E::Follow && !strip_only,
            // A group's notes are its tracks', so it has no follow; its
            // arm cell is where its fold sits.
            TrackKind::Group => !matches!(cell, E::Input | E::Follow) && !strip_only,
            TrackKind::Instrument => cell != E::Input && !strip_only,
        }
    }
}

/// The cell after `from` along `step` that `track` has; `from` itself when
/// there is none that way.
#[must_use]
pub fn next_cell(track: &TrackState, from: TrackElement, step: impl Fn(TrackElement) -> TrackElement) -> TrackElement {
    let mut at = from;
    loop {
        let next = step(at);
        if next == at {
            return from;
        }
        if track.has_cell(next) {
            return next;
        }
        at = next;
    }
}
