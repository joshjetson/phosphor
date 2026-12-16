//! Help topic: undo history.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "undo history",
    summary: "every step, and going back to any of them",
    body: &[
        Heading("undo history (spc+z)"),
        Key("j / k", "move \u{00b7} g / G: top / bottom"),
        Key("enter", "move the song to that step"),
        Key("u / ctrl+r", "one step back / forward"),
        Key("esc", "close \u{00b7} spc+z closes it too"),
        Gap,
        Note("Newest at the top. Undone steps sit dimmed above"),
        Note("now, marked redo; a new edit drops them. The step"),
        Note("the last save left is marked saved. A jump is not"),
        Note("a step: the steps it passed stay to go forward to."),
        Note("While recording the list is to look at; u still"),
        Note("scraps the pass. The last 100 steps are kept."),
    ],
};
