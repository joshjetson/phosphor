//! Help topic: the first-run tour, and the way back to it.
//!
//! First in the list, so Space, h, Enter brings the tour back. Enter on
//! this row starts the tour rather than opening this card (see
//! `NavState::enter`); the card is what a search for a key finds.

use crate::state::help::{HelpTopic, TOUR_TOPIC};
use crate::state::help::HelpLine::{Gap, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: TOUR_TOPIC,
    summary: "six cards with the keys to start with",
    body: &[
        Key("enter", "on tour in the help list: start the tour"),
        Gap,
        Note("Six small cards: the Space menu, adding a track,"),
        Note("the computer keyboard, play and record, the library"),
        Note("and help. It comes up by itself on the first launch."),
        Gap,
        Key("enter / l", "the next card"),
        Key("h", "the card before"),
        Key("esc", "end the tour"),
        Gap,
        Note("The whole manual is in the docs folder online:"),
        Note("github.com/joshjetson/phosphor/tree/main/docs"),
    ],
};
