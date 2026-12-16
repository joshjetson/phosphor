//! Help topic: time-stretch.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "time-stretch",
    summary: "loops and recordings follow the tempo",
    body: &[
        Note("A loop put on a pad learns its own tempo \u{2014} from its"),
        Note("name (loop 100bpm), else from its length in whole"),
        Note("bars \u{2014} and starts on sync beats. One-shots and"),
        Note("recordings start with sync off."),
        Gap,
        Heading("on a pad's layer"),
        Key("sync", "off \u{00b7} beats \u{00b7} smooth \u{00b7} repitch"),
        Key("bpm", "the tempo the loop was made at"),
        Key("enter, h / l", "hold it, then step it \u{00b7} bpm by 1"),
        Key("H / L on bpm", "half / double \u{2014} fixes a wrong guess"),
        Key("0-9 on bpm", "type it: 92.5 \u{00b7} enter keeps it"),
        Gap,
        Heading("on an audio clip"),
        Key("w / W", "sync: the next / the previous way"),
        Key("< / >", "its tempo by 1 \u{00b7} { / }: half / double"),
        Key("0-9", "type its tempo"),
        Gap,
        Heading("the four ways"),
        Note("beats: cut at the hits, each at its own speed \u{2014} drums."),
        Note("smooth: stretched with the pitch kept \u{2014} pads, voices."),
        Note("repitch: faster is higher, like a turntable."),
        Note("A \u{2026} beside sync: the new length is being made, and"),
        Note("the sound plays as it did until it is ready."),
        Note("Pads follow the song's first tempo; audio clips"),
        Note("follow every change. Tune and keytrack still change"),
        Note("the speed, as on any sampler."),
    ],
};
