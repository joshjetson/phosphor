//! Help topic: automation lanes.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "automation",
    summary: "knobs moving over the song, drawn on lanes",
    body: &[
        Key("A", "on the tracks: show a lane under each track"),
        Key("j / k", "onto a lane and off it"),
        Key("enter", "draw on it \u{00b7} esc hands the keys back"),
        Key("c", "pick what it draws: mix, synth, effects"),
        Key("[ / ]", "the track's other lanes"),
        Gap,
        Heading("drawing"),
        Key("h / l", "walk the grid \u{00b7} H/L point to point"),
        Key("j / k", "value at the cursor \u{00b7} J/K bigger"),
        Key("a", "a point on the line here"),
        Key("enter", "hold a point: h/l move it, j/k set it"),
        Key(", / .", "bend the segment after the point"),
        Key("|", "make that segment a step"),
        Key("d", "delete the point \u{00b7} in the brace: asks"),
        Key("D", "clear the lane (asks first)"),
        Key("y / p", "copy the point or the brace, paste"),
        Gap,
        Heading("mouse"),
        Note("Click adds a point on the line, drag a point to move"),
        Note("it, drag from empty lane draws a ramp, right-click"),
        Note("deletes. One u takes back any of them."),
        Gap,
        Heading("override"),
        Note("Turning an automated knob takes it off its lane:"),
        Note("the lane goes grey and says off. \u{232b} on the lane,"),
        Note("Space R, or the orange auto on the transport plays"),
        Note("it again. An LFO swings round the lane's value."),
        Gap,
        Note("Points sit on beats, so they follow tempo changes;"),
        Note("moving a clip leaves its track's automation where it"),
        Note("is. A frozen track keeps its synth and effect lanes"),
        Note("in its audio; fader, pan, sends and mute stay live."),
    ],
};
