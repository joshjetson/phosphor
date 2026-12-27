//! Help topic: motion and the scope.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "motion",
    summary: "sparks, glow and the scope as the song plays",
    body: &[
        Key("spc+*", "motion: off, calm, full"),
        Key("spc+=", "the scope, in the clip view's place"),
        Gap,
        Note("While the song plays, with motion on:"),
        Note("\u{00b7} notes sounding in the piano roll glow, and"),
        Note("  each one the playhead strikes throws sparks"),
        Note("\u{00b7} the clips playing glow just behind the"),
        Note("  playhead, on the lanes and the song strip"),
        Note("\u{00b7} SOUNDING on the transport names the notes"),
        Note("  the track you are on plays, and the chord"),
        Note("  when they make one; held keys too"),
        Note("\u{00b7} DR IN AU FX: how busy the drums, the"),
        Note("  instruments, audio tracks and returns are"),
        Gap,
        Note("Full (the first setting) throws plenty of"),
        Note("sparks and flashes the lanes as each note"),
        Note("starts; calm throws a few. Players on calm"),
        Note("before are moved to full once: spc+* puts"),
        Note("calm back. Off draws the screen as it"),
        Note("always was, nothing flashing: the light choice"),
        Note("over SSH or on a Raspberry Pi. Sparks never"),
        Note("cover a note or the cursor, and a slow screen"),
        Note("skips them. Kept in config.json."),
        Gap,
        Note("The scope shows the mix as it leaves: the"),
        Note("vectorscope (mono stands straight up, width"),
        Note("spreads sideways) and the spectrum, the newest"),
        Note("line in front. CORR under 0 turns red: that"),
        Note("part vanishes on a mono speaker. WIDTH is the"),
        Note("side's share, BAL which way it leans. Esc on"),
        Note("the tracks, Space+= again, or going to the clip"),
        Note("view closes it."),
    ],
};
