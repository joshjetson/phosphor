//! Help topic: clips.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "clips",
    summary: "move, stretch, trim, copy",
    body: &[
        Note("With a track selected, h/l walks its clips; the clip"),
        Note("view follows whichever one the cursor is on."),
        Gap,
        Heading("locked to a clip (enter)"),
        Key("h / l", "move it, one beat a press"),
        Key("H / L", "the right edge \u{2014} shrink and stretch"),
        Key("ctrl+h / ctrl+l", "the left edge \u{2014} trim and extend"),
        Key("y / p", "yank \u{00b7} paste after this clip"),
        Key("P", "paste onto another track, same position"),
        Key("d", "duplicate it, straight after itself"),
        Key("esc", "release"),
        Gap,
        Heading("layering"),
        Key("y on the label", "yank the whole arrangement"),
        Key("P elsewhere", "lay it down on the same bars"),
        Note("Record a part, yank the lot, put it under a second"),
        Note("instrument \u{2014} two keys, and every clip keeps its bars."),
        Gap,
        Heading("elsewhere"),
        Key("1-9", "jump to a clip by number"),
        Key("spc+d", "delete the selected clip"),
        Key("u / ctrl+r", "undo \u{00b7} redo"),
        Gap,
        Note("Clips cannot overlap: moving, stretching, trimming and"),
        Note("pasting all stop at the neighbour. Notes keep their"),
        Note("timeline positions when a clip is stretched."),
    ],
};
