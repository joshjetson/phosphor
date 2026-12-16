//! Help topic: instruments.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "instruments",
    summary: "the [inst] panel, patches, MIDI",
    body: &[
        Note("Selecting a track opens its instrument. The [inst]"),
        Note("tab in the clip view is the whole panel, in columns;"),
        Note("the narrow [synth] strip on the left is the same"),
        Note("controls and the same cursor."),
        Gap,
        Heading("the panel"),
        Key("tab", "cycle the clip view's tabs, in this order:"),
        Note("[trk fx] [synth] \u{00b7} [inst] [piano] [settings]"),
        Note("\u{2014} and [seq] first, on a sequencer track."),
        Key("j / k", "move between controls, down each column"),
        Key("h / l", "turn the one under the cursor"),
        Key("esc", "back to the tracks pane"),
        Gap,
        Note("The first control is always the patch selector, and"),
        Note("moving it reloads the whole panel. Selectors step by"),
        Note("position; knobs move by a fraction of their travel."),
        Gap,
        Heading("playing it"),
        Note("MIDI input goes to the selected track, so choosing a"),
        Note("track is how you choose what your keyboard plays."),
        Key("spc+!", "panic, if a note ever hangs"),
        Key("M", "teach a controller's knob the control here"),
    ],
};
