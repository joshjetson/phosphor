//! Help topic: chord track.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "chord track",
    summary: "chords on the ruler that tracks can follow",
    body: &[
        Heading("the chord row (spc+t, then j j)"),
        Key("a", "type a chord here: Cm7, F#maj9, Bb7b9, C/E, N.C."),
        Key("r", "learn it: play it on the keyboard, enter takes it"),
        Note("r needs a MIDI keyboard \u{00b7} a types a chord."),
        Key("P", "a saved progression from a list, a bar a chord"),
        Note("In the list: j/k pick, h/l key, enter puts it in, esc."),
        Key("enter", "hold it \u{00b7} h/l move it \u{00b7} H/L move its end"),
        Key("d", "delete the chord here (asks)"),
        Key("y / p", "copy \u{00b7} paste at the cursor"),
        Key("g", "cursor by beats instead of bars"),
        Note("A chord lasts until the next one. N.C. is a rest."),
        Note("A name it cannot read is refused in words."),
        Gap,
        Heading("following (the fol cell on a track)"),
        Key("enter", "off \u{2192} scale \u{2192} chords \u{2192} voicing \u{2192} off"),
        Note("scale: notes outside the chord's scale move to the"),
        Note("nearest note in it. chords: every note moves to the"),
        Note("nearest chord tone. voicing: notes struck together"),
        Note("are re-voiced onto the chord with the least motion."),
        Note("A note keeps its pitch until it is let go. What you"),
        Note("record is what you played, so a new chord changes"),
        Note("an old take. Drum Racks and sampler pads never"),
        Note("follow: their keys are sounds, not pitches."),
        Gap,
        Key("c", "on the [trk fx] tab: print the followed notes"),
        Note("into the clip; following turns off. u undoes."),
        Note("The chord fx's key knob can follow the chord track."),
        Note("The piano roll tints the chord's notes and scale;"),
        Note("the top bar names the chord at the playhead."),
        Note("y/x/p with the loop brace carry the chords too."),
    ],
};
