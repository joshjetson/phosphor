//! Help topic: the wingman.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "wingman",
    summary: "see another track's keys while you play",
    body: &[
        Note("Playing a bass line or a melody over chords you"),
        Note("recorded earlier? Add wingman \u{00b7} midi in [trk fx] on"),
        Note("the track you play. The roll's keys light the notes"),
        Note("the chord track is sounding, in a cool colour of"),
        Note("their own, and its chord is named on the roll's top"),
        Note("row, with the next one a beat before it comes."),
        Gap,
        Heading("what lights"),
        Note("The chord's own keys, bright; the same notes in other"),
        Note("octaves, softly, along the rows too, so you can see"),
        Note("where the chords change. On a key you play, \u{25CF}:"),
        Note("the chords play that key; \u{25CB}: they play that note"),
        Note("in another octave. An arpeggiated chord lights the"),
        Note("arp's note bright and is named as the chord."),
        Note("Stopped, the keys follow the roll's cursor;"),
        Note("playing, the playhead."),
        Gap,
        Heading("what you hear, not what's written"),
        Note("A pitch shifter on the chord track moves the lit"),
        Note("keys with it, a harmonizer adds its interval, and"),
        Note("a shifter on your own track moves them back, so the"),
        Note("keys that light are the keys to press. Automation"),
        Note("and LFOs on the shifter count, and so does an"),
        Note("instrument's octave switch."),
        Gap,
        Heading("the panel"),
        Key("h / l", "step the track to follow"),
        Key("enter", "a list of them \u{00b7} a click on source too"),
        Key("m / b", "switch the lights off and on"),
        Key("y / p", "copy it \u{00b7} paste it on another track"),
        Note("It makes no sound and changes no notes. Audio"),
        Note("tracks and drum kits have no keys to light. A"),
        Note("deleted source says (missing) until you pick another."),
    ],
};
