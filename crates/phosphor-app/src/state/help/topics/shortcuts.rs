//! Help topic: shortcuts.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "shortcuts",
    summary: "the keys that work everywhere",
    body: &[
        Heading("global"),
        Key("spc", "this menu \u{00b7} spc again plays/pauses \u{00b7} esc closes it"),
        Key("spc+h", "these help topics"),
        Key("tab / shift+tab", "next / previous pane"),
        Key("esc", "back one level, anywhere"),
        Key("u", "undo \u{00b7} ctrl+r: redo"),
        Key("spc+z", "undo history: go back to any step"),
        Key("ctrl+s", "save the session"),
        Key("ctrl+c", "quit \u{00b7} q in the tracks or transport pane"),
        Key("ctrl+k", "play the computer keyboard \u{00b7} the keys topic"),
        Key("+ / -", "tempo"),
        Key("spc+!", "panic"),
        Key("' then 1-9", "jump to that song section \u{00b7} 0: the tenth"),
        Key("~", "an LFO on the knob under the cursor"),
        Note("Quitting with unsaved changes asks first."),
        Gap,
        Heading("the space menu"),
        Key("j / k", "move \u{00b7} enter: choose"),
        Key("tab", "switch between actions and help"),
        Key("<key>", "any shortcut fires straight from the menu"),
        Gap,
        Note("A held control \u{2014} a fader, a knob, a step grid knob"),
        Note("\u{2014} takes every key it is given until esc lets go."),
    ],
};
