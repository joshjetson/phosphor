//! Help topic: sends, the returns they feed, and the master.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "sends & master",
    summary: "send to a reverb, its effects, the master",
    body: &[
        Note("A return is a strip the tracks send to: A ships with"),
        Note("a reverb, B with a delay. Its row wears its letter,"),
        Note("so send A feeds the row lettered A. The master is M."),
        Gap,
        Heading("sending"),
        Key("h / l", "on the track row: pan, send A, send B"),
        Key("enter", "hold a send \u{00b7} h/l 1% \u{00b7} H/L 10%"),
        Key("0-9", "on a held send: type the amount, 35 is 35%"),
        Note("Sends read in percent: 100% is the whole track,"),
        Note("50% is -12 dB, off is a dot. A double-click on a send"),
        Note("types its amount; a drag turns it."),
        Note("A send follows the track's fader, so a muted or"),
        Note("soloed-out track goes quiet in the reverb too."),
        Gap,
        Heading("a return's effects"),
        Key("enter on fx", "open its rack \u{00b7} spc 3 the same"),
        Note("The same rack and panels as a track's: enter opens"),
        Note("an effect, b bypasses, [ ] reorders, d removes,"),
        Note("a adds one. An effect added to a return goes in"),
        Note("100% wet: the dry sound arrives by the track."),
        Note("Tab shows the return's page: who sends to it."),
        Gap,
        Heading("the master"),
        Note("The master's rack is the same again: an EQ, a"),
        Note("compressor or a limiter there works on the whole"),
        Note("mix, before the safety limiter, and in every export."),
        Gap,
        Heading("right-click menus"),
        Key("effects", "spc 3 \u{00b7} the strip's rack"),
        Key("mute", "m"),
        Note("A return and the master are always heard: solo a"),
        Note("track and it keeps its reverb."),
    ],
};
