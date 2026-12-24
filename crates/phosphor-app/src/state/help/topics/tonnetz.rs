//! Help topic: the Tonnetz.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "tonnetz",
    summary: "walk from chord to chord, one key a move",
    body: &[
        Note("A map where every triangle is a chord: fifths run"),
        Note("across, thirds up the slopes, and neighbours share"),
        Note("two notes. Add tonnetz \u{00b7} midi in [trk fx]."),
        Gap,
        Heading("playing it"),
        Note("Below the split (C4) a key picks the chord: one key"),
        Note("is major, with its minor third it is minor. Above"),
        Note("it every key is a move, the same in every octave."),
        Note("The chord sounds while you hold the key; shared"),
        Note("notes keep ringing, only the moved voice plays."),
        Key("C", "play the chord again"),
        Key("D E A", "P L R: flip major and minor"),
        Key("F / G", "down / up a fifth"),
        Key("Eb / F#", "up / down a minor third"),
        Key("Ab / Bb", "down / up a major third"),
        Key("C# / B", "S (slide) / N"),
        Note("From C, most keys land on their own name: E is Em,"),
        Note("A is Am, F is F, G is G, Eb is Eb, Ab is Ab."),
        Gap,
        Heading("the panel"),
        Key("j / k", "pick a knob \u{00b7} h/l turns it"),
        Key("g", "back to the start chord"),
        Key("G", "make this chord the start (u undoes)"),
        Key("x", "stop a latched chord"),
        Key("click", "a triangle plays its chord; drag to walk"),
        Note("Each reachable triangle shows its key and move;"),
        Note("\u{25C6} marks the start chord, a line the trail."),
        Note("Every play and every loop starts at the start"),
        Note("chord, so a clip of moves plays the same chords."),
    ],
};
