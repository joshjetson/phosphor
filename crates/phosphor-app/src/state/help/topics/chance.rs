//! Help topic: chance.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "chance",
    summary: "notes that sometimes play",
    body: &[
        Key("%", "on a note (spc+e) or a step: how often it plays"),
        Note("100 \u{2192} 90 \u{2192} 75 \u{2192} 50 \u{2192} 25 \u{2192} 10, then back to 100."),
        Note("A selection all takes the cursor note's new value."),
        Key("chance knob", "in the step panel: h/l by 5, H/L by 25"),
        Gap,
        Note("Each time the song reaches the note it throws a die."),
        Note("The dice are fixed, not random: play the song again"),
        Note("and it plays the same way. Each time round the loop"),
        Note("throws new ones. A chord step comes or goes whole."),
        Note("A light-shaded note or step leaves it to chance."),
        Gap,
        Note("An export, a freeze, a print (c) and a MIDI file all"),
        Note("hold the first time through, as you heard it."),
    ],
};
