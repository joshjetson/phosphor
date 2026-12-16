//! Help topic: LFOs.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "lfo",
    summary: "a knob that moves by itself",
    body: &[
        Key("~", "on a knob: an LFO \u{00b7} ~ again shapes it"),
        Note("A synth's or an effect's knob, a plugin's, a track's"),
        Note("fader, pan or send. It swings the control either side"),
        Note("of where its knob is; the knob stays yours, and is"),
        Note("what is saved and undone. Eight to a track."),
        Gap,
        Heading("the panel"),
        Key("j / k", "shape, sync, rate, depth, phase"),
        Key("h / l", "turn it \u{00b7} H/L strides"),
        Key("enter", "hold the row \u{00b7} esc lets go"),
        Key("m", "mute: the control sits on its knob"),
        Key("d", "remove it (asks first)"),
        Key("y / p", "copy its settings onto another LFO"),
        Key("esc", "close (~ too)"),
        Gap,
        Note("Synced rates run 8/1 (eight whole notes) to 1/32,"),
        Note("dotted and triplet too; off, 0.05 to 20 Hz. Depth"),
        Note("is a share of the knob's travel; below zero turns"),
        Note("the shape over. s&h steps the same way every time."),
        Gap,
        Note("[trk fx] lists the track's LFOs under its effects:"),
        Note("Enter opens one, m mutes it, d removes it. A knob"),
        Note("with an LFO has \u{223F} after its name and \u{2592} where it is."),
    ],
};
