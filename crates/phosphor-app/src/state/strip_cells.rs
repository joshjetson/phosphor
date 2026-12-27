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
        match self.kind {
            TrackKind::Return(_) | TrackKind::Master => matches!(cell, E::Label | E::Fx | E::Volume | E::Mute),
            TrackKind::Audio => cell != E::Follow,
            // A group's notes are its tracks', so it has no follow; its
            // arm cell is where its fold sits.
            TrackKind::Group => !matches!(cell, E::Input | E::Follow),
            TrackKind::Instrument => cell != E::Input,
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
