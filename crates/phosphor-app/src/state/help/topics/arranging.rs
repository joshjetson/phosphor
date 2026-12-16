//! Help topic: arranging.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "arranging",
    summary: "song sections, groups, freeze",
    body: &[
        Heading("sections (spc+t, then k to the sections row)"),
        Key("a", "a section starts on this bar \u{2014} name it"),
        Key("n", "rename the section the cursor is in"),
        Key("d", "delete this boundary (asks)"),
        Key("enter", "brace the section: the loop plays it"),
        Key("J / K", "swap it with the next / previous one"),
        Key("y / p", "copy it with its music \u{00b7} stamp at the cursor"),
        Key("e", "the song ends on this bar \u{00b7} e again: no end"),
        Key("' then 1-9", "jump to section 1-9 at the next bar"),
        Key("' then 0", "jump to the tenth section"),
        Key("esc", "while a jump waits: let it go"),
        Note("A section's music, tempo, signature and chords"),
        Note("travel with it. Export, freeze and the whole-song"),
        Note("brace stop at the end mark. ' works from any pane."),
        Gap,
        Heading("groups (tracks pane)"),
        Key("J / K", "select a run of tracks"),
        Key("g", "group them under a new group strip"),
        Key("G", "ungroup: the tracks stay"),
        Key("f", "fold the group's tracks away / back"),
        Note("A group is a strip: fader, mute, solo, pan, sends"),
        Note("and effects for everything in it. Its tracks still"),
        Note("send to the buses themselves."),
        Gap,
        Heading("freeze (tracks pane)"),
        Key("F", "freeze the track \u{00b7} F again: unfreeze"),
        Key("esc", "on its row, while it renders: cancel (asks)"),
        Note("The track plays its own sound, rendered: its"),
        Note("instrument and effects rest. Fader, pan, mute, solo"),
        Note("and sends stay live. Editing it asks to unfreeze."),
        Note("Save the song first: the audio lives beside it."),
    ],
};
