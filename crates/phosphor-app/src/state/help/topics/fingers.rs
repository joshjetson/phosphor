//! Help topic: fingers.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "fingers",
    summary: "the practice room: technique drills",
    body: &[
        Note("spc+f, on any instrument track. Your controller"),
        Note("sounds that track's synth while the room listens"),
        Note("and judges \u{2014} scales, arpeggios, jazz voicings,"),
        Note("bebop lines, all generated in any key with real"),
        Note("published fingerings drawn on the keys."),
        Gap,
        Heading("in the room"),
        Key("j / k", "choose a drill \u{00b7} < > walk keys in 4ths"),
        Key("h", "RH \u{2192} LH \u{2192} hands together"),
        Key("w", "wait (pauses for you) / flow (the clock rolls)"),
        Key("c", "click: every beat \u{00b7} 2&4 \u{00b7} off"),
        Key("[ / ]", "tempo down / up"),
        Key("enter", "start \u{00b7} esc stops, esc again leaves"),
        Gap,
        Heading("the ladder"),
        Note("Three clean reps in a row and the tempo climbs 5."),
        Note("Your best clean tempo is saved per drill, per key,"),
        Note("per hand \u{2014} next time you start where you left off."),
        Note("Flow judges every note against the grid: bias says"),
        Note("rushing or dragging, spread says consistency, and"),
        Note("evenness under 8% is what a conservatory hand does."),
        Gap,
        Heading("the screen"),
        Note("WAIT or FLOW by the drill's name says the mode."),
        Note("Lit keys: play these, the finger on each key, in"),
        Note("your hand's colour. Played notes take a verdict"),
        Note("colour: on time, near, early or late, wrong; the"),
        Note("key under the rep strip names them. The dot field"),
        Note("shows where notes land: early left, late right."),
        Note("\u{25CF}\u{25CF}\u{25CB} counts clean reps to the next tempo step."),
    ],
};
