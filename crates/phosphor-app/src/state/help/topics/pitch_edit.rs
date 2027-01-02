//! Help topic: the take editor, `-- PITCH --`.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "pitch editing",
    summary: "move the notes of a recorded voice",
    body: &[
        Key("enter", "on an audio clip's panel: -- PITCH --"),
        Note("The take is listened to first (esc stops). Its"),
        Note("notes stand on the key grid, the chords' notes"),
        Note("tinted; the pitch sung runs faint through them, the"),
        Note("pitch they sing at now bright. The take itself is"),
        Note("never changed: u, or \u{232b}, puts any note back."),
        Gap,
        Heading("moving notes"),
        Key("h / l", "the note before / after \u{b7} H / L widen"),
        Key("j / k", "a semitone \u{b7} { } an octave"),
        Key(", .  < >", "5 cents \u{b7} 25 cents"),
        Key("f", "fold: j/k step through the song's notes"),
        Key("F", "fit the notes picked onto the song's notes"),
        Key("Q", "the correct card: aim, amount, drift"),
        Note("Amount is how far of the way to the chord's note:"),
        Note("80 % leaves a note sung 30c flat 6c flat."),
        Key("~", "drift: kept \u{2192} half \u{2192} flat (vibrato too)"),
        Key("o", "formant kept / moving with the pitch"),
        Key("drag", "a note up or down: a semitone a row"),
        Gap,
        Heading("cutting and the rest"),
        Key("t", "cut the note: h/l place it, enter cuts"),
        Key("g", "join the notes picked, or with the next"),
        Key("y / p / P", "copy a note's treatment \u{b7} paste \u{b7} with move"),
        Key("\u{232b} \u{b7} X", "back as sung \u{b7} every note (asks)"),
        Key("r", "set the song key to the take's (asks)"),
        Key("esc / q", "back to the clip's panel"),
        Note("A clip with moved notes shows \u{2248} after its number."),
        Note("Export, freeze and bounce sing the moved notes."),
        Note("A take of chords moves only whole, with j/k:"),
        Note("its notes can't be pulled apart."),
    ],
};
