//! Help topic: comping and the punch.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "comping and punch",
    summary: "the best bar of every take; record one bar",
    body: &[
        Heading("the punch (the loop brace is the range)"),
        Key("enter on punch", "off \u{2192} pre 1 \u{2192} 2 \u{2192} 0 bars (spc+| too)"),
        Note("With it on, R starts the song the pre-roll before"),
        Note("the brace and records only inside it; the song"),
        Note("plays on after (R stops). Loop on: each pass round"),
        Note("the brace is a take. A count-in clicks first."),
        Note("Audio: the new take plays the brace, the old take"),
        Note("either side, crossfaded; nothing is lost. MIDI:"),
        Note("take:new clears only the notes in the brace."),
        Gap,
        Heading("comping \u{2014} e on a held audio clip"),
        Note("A row for each take under the track, newest on"),
        Note("top, lit where the comp plays it. -- TAKES --"),
        Key("j / k", "the take below / above"),
        Key("h / l \u{b7} H / L", "walk a grid step \u{b7} a bar"),
        Key("enter", "start a swipe; h/l stretch; enter: it plays"),
        Key("esc", "call a swipe off \u{b7} shut the takes"),
        Key("t", "this take over the brace"),
        Key("w \u{b7} [ ]", "this take whole \u{b7} the next one whole"),
        Key("s", "hear it alone (s again: the comp)"),
        Key("c", "print the comp into a new take on top"),
        Key("d", "delete take\u{2026} (asks)"),
        Note("Every seam between two takes is a 10 ms crossfade;"),
        Note("one take never crossfades with itself. Each edit is"),
        Note("one u. Drag across a take's row to swipe it in;"),
        Note("click its name: this take whole; right-click it for"),
        Note("swipe from here, this take over the brace, hear it"),
        Note("alone, print the comp, delete take."),
    ],
};
