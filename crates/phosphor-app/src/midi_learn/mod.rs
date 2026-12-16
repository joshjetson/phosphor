//! MIDI learn: any controller's knobs and pads, told what they do.
//!
//! The Phosphor Deck knows what every one of its controls means, because the
//! app and the panel were drawn from the same table. Every other controller —
//! the pad-and-knob boxes people already own — sends numbers nobody here has
//! seen before. So the player says what a number means: point at a control in
//! the app, press `M`, move a knob, and from then on that knob is that
//! control.
//!
//! * [`source`] — where a learned control comes from (a port, a channel and a
//!   CC or note number) and how its messages read: an absolute knob, a
//!   relative encoder, or a pad used as a button.
//! * [`target`] — what can be learned: an instrument's control, the selected
//!   track's volume, pan and sends, and the transport's switches.
//! * [`ladder`] — the rungs an absolute knob climbs on each target, so the
//!   deck's pickup ([`crate::surface::fader::Pickup`]) can keep a knob that
//!   is not where the value is from making it jump.
//! * [`map`] — the table of what has been learned, the rules for learning
//!   over an old binding, and the file it is kept in. A preference of the
//!   machine's, like the theme: a song moved to another computer meets that
//!   computer's controllers, not this one's.
//! * [`route`] — what the MIDI callback is told, through atomics: which
//!   numbers on which ports are learned, so a learned knob does not also
//!   reach the instrument as the raw CC it was before.
//!
//! The deck is never learned from. Its controls already mean something, and
//! a learn that took one of them would make the deck's own layout lie.

pub mod ladder;
pub mod map;
pub mod route;
pub mod source;
pub mod target;

pub use map::{Binding, Loaded, MidiMap};
pub use route::{LearnRoute, NO_PORT};
pub use source::{Input, Kind, Move, Source, Style};
pub use target::{Button, Mix, Target};

/// What the app holds about learning: the table, what a learn is waiting to
/// bind, and the list of bindings when it is open.
#[derive(Debug, Default)]
pub struct LearnState {
    pub map: MidiMap,
    /// The control the next knob moved or pad pressed will be bound to.
    pub armed: Option<Target>,
    /// The list of bindings is on screen.
    pub list_open: bool,
    /// Its cursor, over [`LearnState::rows`].
    pub list_cursor: usize,
}

impl LearnState {
    /// The list's rows: every switch and strip control that can be learned,
    /// whether or not it has been, and then every instrument and plugin
    /// control that has.
    ///
    /// The fixed rows are there so the transport can be learned from one
    /// place — play and stop have no element of their own on the screen to
    /// press `M` on.
    #[must_use]
    pub fn rows(&self) -> Vec<Target> {
        let mut rows = Target::FIXED.to_vec();
        rows.extend(
            self.map
                .bindings()
                .iter()
                .map(|b| b.target)
                .filter(|t| t.panel_owner().is_some()),
        );
        rows
    }

    /// The row under the list's cursor.
    #[must_use]
    pub fn row(&self) -> Option<Target> {
        self.rows().get(self.list_cursor).copied()
    }

    pub fn open_list(&mut self) {
        self.list_open = true;
        self.list_cursor = self.list_cursor.min(self.rows().len().saturating_sub(1));
    }

    /// Walk the list, stopping at both ends.
    pub fn move_cursor(&mut self, delta: i32) {
        let last = self.rows().len().saturating_sub(1) as i32;
        self.list_cursor = (self.list_cursor as i32 + delta).clamp(0, last) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InstrumentType;

    fn knob(number: u8) -> Source {
        Source { port: "Knobs".into(), channel: 0, kind: Kind::Cc, number }
    }

    #[test]
    fn the_list_shows_every_switch_and_then_the_learned_instrument_controls() {
        let mut state = LearnState::default();
        assert_eq!(state.rows(), Target::FIXED.to_vec(), "an empty map still lists what can be learned");
        let cutoff = Target::Instrument { instrument: InstrumentType::Prophet6, param: 7 };
        state.map.learn(knob(74), cutoff);
        state.map.learn(knob(7), Target::Mix(Mix::Volume));
        let rows = state.rows();
        assert_eq!(rows.len(), Target::FIXED.len() + 1, "a strip control was listed twice");
        assert_eq!(rows.last(), Some(&cutoff));
    }

    #[test]
    fn the_cursor_stays_on_the_list() {
        let mut state = LearnState::default();
        state.open_list();
        state.move_cursor(-3);
        assert_eq!(state.list_cursor, 0);
        state.move_cursor(100);
        assert_eq!(state.list_cursor, Target::FIXED.len() - 1);
    }
}
