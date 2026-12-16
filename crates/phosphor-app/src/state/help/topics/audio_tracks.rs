//! Help topic: audio tracks.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "audio tracks",
    summary: "record a voice, a guitar, a mic",
    body: &[
        Key("spc+a", "Audio track \u{2014} the top of the list"),
        Note("It is made armed, recording in 1. Every armed audio"),
        Note("track records at once, whichever track you are on."),
        Key("R", "record \u{2014} count-in and punch-in work as for notes"),
        Gap,
        Heading("on the track"),
        Key("enter on in1", "in 1 \u{2192} in 2 \u{2192} 1+2 (stereo)"),
        Key("i", "monitoring on / off \u{2014} hear the input while armed"),
        Note("Crossed out means off. A laptop's own mic and"),
        Note("speakers start with it off: they would howl."),
        Note("Armed, the meter beside in1 is the input; it goes"),
        Note("red for a moment after a clip."),
        Gap,
        Heading("takes"),
        Note("Each loop pass is a take, stacked on one clip, the"),
        Note("newest on top. Each landing is one u."),
        Key("enter on a clip", "lock it: h/l move, H/L and ctrl+h/l edges"),
        Key("[ / ]", "the take before / after"),
        Key("j / k", "clip gain, a dB a press"),
        Key("u, recording", "throw the pass away, keep rolling"),
        Gap,
        Heading("audio setup (spc+g)"),
        Note("The input and output, the input's meters, how late"),
        Note("recordings arrive, and a test tone."),
        Key("h / l", "nudge the latency, 1 ms \u{00b7} H / L by 10"),
        Key("t", "test tone on / off \u{00b7} esc closes"),
        Key("s", "scan for plugins again"),
        Note("The loop brace's y / x / p carry recordings, cut at"),
        Note("the brace; pasted audio replaces, never layers."),
        Note("Recordings are placed by the measured round trip;"),
        Note("nudge it if they land early or late. 24-bit files go"),
        Note("in <song>.samples beside the song when you save."),
    ],
};
