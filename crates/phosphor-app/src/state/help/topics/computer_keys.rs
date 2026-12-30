//! Help topic: the computer keyboard.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "keys",
    summary: "play the computer keyboard (ctrl+k)",
    body: &[
        Note("ctrl+k from anywhere: the letters play the"),
        Note("selected instrument track, like a MIDI keyboard."),
        Note("It records, keeps (spc+K) and step-records the same."),
        Gap,
        Note(" w e   t y u   o p"),
        Note("a s d f g h j k l ; '"),
        Note("a is C4 \u{00b7} the row above is the black keys"),
        Gap,
        Heading("in -- KEYS --"),
        Key("z / x", "octave down / up"),
        Key("c / v", "velocity 1 20 40 60 80 100 127"),
        Key("\u{232b} backspace", "undo \u{00b7} u is a note here"),
        Key("\u{2191} / \u{2193}", "previous / next track"),
        Key("r", "learn your layout: tap C, C#\u{2026} then z x c v"),
        Key("esc / ctrl+k", "out \u{00b7} space, tab, +/- still work"),
        Gap,
        Note("Notes are small letters: with caps lock on they"),
        Note("play nothing. On macOS and Windows the keys follow"),
        Note("your layout. Elsewhere, not QWERTY? r, and tap the"),
        Note("keys where QWERTY's would be; again to change them."),
        Gap,
        Note("Chords and held notes need a terminal that reports"),
        Note("keys coming up: kitty, Ghostty, WezTerm, iTerm2,"),
        Note("foot. Elsewhere it plays one note at a time."),
    ],
};
