//! Help topic: navigation.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "navigation",
    summary: "panes, tabs, and getting back out",
    body: &[
        Heading("panes"),
        Key("spc+1 / 2 / 3", "transport \u{00B7} tracks \u{00B7} clip view"),
        Key("tab", "next pane, or next tab inside the clip view"),
        Key("shift+tab", "previous pane"),
        Key("esc", "back one level: release, deselect, leave the pane"),
        Gap,
        Heading("the space menu"),
        Key("spc", "every action, in five groups"),
        Key("a letter", "runs that action at once"),
        Key("spc spc", "play / pause"),
        Key("/", "search every action and every key in help"),
        Key("enter", "on a result: run it, or open its help card"),
        Key("esc", "clear the search, then close"),
        Gap,
        Heading("inside a pane"),
        Key("j / k", "up and down: tracks, notes, parameters, rows"),
        Key("h / l", "left and right: elements, steps, values"),
        Key("enter", "open or lock what the cursor is on"),
        Key("q", "quit, from the tracks and transport panes"),
        Gap,
        Note("The bottom bar always lists the keys that are live"),
        Note("where the cursor is standing."),
    ],
};
