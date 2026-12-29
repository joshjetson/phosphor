//! Help topic: midi files.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "midi files",
    summary: "import and export .mid files",
    body: &[
        Key("spc+i", "import a .mid: its tracks join the song"),
        Note("The same list brings in .wav and .mp3 files as"),
        Note("audio clips: see the audio tracks card."),
        Key("spc+o", "on a .mid: open it as a new song"),
        Key("u", "undo the whole import, in one step"),
        Key("spc+b", "format: midi \u{2014} the song as a .mid"),
        Gap,
        Heading("importing"),
        Note("A track for each part, on the nearest sound: a"),
        Note("piano on the DX7, channel 10 on a Drum Rack with"),
        Note("the kit its program names, no program on the"),
        Note("Phosphor Synth. The music lands at the bar the"),
        Note("playhead is on. An empty song takes the file's"),
        Note("tempo and signatures; a song with music keeps"),
        Note("its own and says what the file's was."),
        Note("A .mid opened with spc+o has no project file:"),
        Note("ctrl+s offers its name and never writes over it."),
        Gap,
        Heading("exporting"),
        Note("Type 1: a named track each, the tempo and the"),
        Note("signatures. Notes, mod, bend and pressure as"),
        Note("they play; mutes and solos as they are. A"),
        Note("stopped pattern or a MIDI effect is named on the"),
        Note("result card, not printed; chord follow is printed."),
        Note("Headless: phosphor --export a.phos a.mid"),
    ],
};
