//! Help topic: tempo & ruler.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "tempo & ruler",
    summary: "sections, tempo, signatures, chords",
    body: &[
        Key("spc+t", "the ruler: sections, tempo, signature, chords"),
        Key("h / l", "move along, by bars"),
        Key("j / k", "sections \u{00b7} tempo \u{00b7} signature \u{00b7} chords"),
        Key("a", "type a value here: 128, 92.5 \u{00b7} 3/4, 7/8"),
        Key("d", "delete the change here (asks)"),
        Key("enter", "hold it \u{00b7} h/l carry it \u{00b7} enter drops"),
        Key("r", "this tempo ramps to the next \u{00b7} r: jumps"),
        Key("g", "tempo cursor by beats instead of bars"),
        Key("y / p", "copy the change here \u{00b7} paste at the cursor"),
        Key("esc", "close the ruler"),
        Gap,
        Note("A tempo change jumps at its point unless r makes"),
        Note("it a ramp. Signatures sit on bar lines, and the"),
        Note("bars after one renumber. Bar 1 always has a tempo"),
        Note("and a signature: a changes them."),
        Gap,
        Note("Notes stay on their beats: a change of tempo"),
        Note("moves the music in time, never on the grid. The"),
        Note("metronome clicks the signature: every beat in 3/4,"),
        Note("the groups in 6/8 and 7/8 (2+2+3)."),
        Gap,
        Note("y with the loop brace on and no change here"),
        Note("copies every change inside the brace."),
        Note("The top bar shows the tempo and signature where"),
        Note("the playhead is."),
    ],
};
