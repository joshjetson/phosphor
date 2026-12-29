//! Help topic: export.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "export",
    summary: "the song as a wav, mp3 or midi file",
    body: &[
        Key("spc+b", "the export panel (a small b), on \u{25b6} export"),
        Key("enter", "export \u{2014} or, on to, choose folder and name"),
        Key("j / k", "pick a row"),
        Key("h / l", "change it"),
        Key("esc", "close \u{00b7} while exporting: cancel"),
        Gap,
        Heading("the rows"),
        Note("what: the song, bar 1 to its end and the tail \u{2014}"),
        Note("or the loop brace, exactly, with held notes kept."),
        Note("files: one mix, or stems \u{2014} a folder with a file"),
        Note("for each track, group and return you can hear, and"),
        Note("Master.wav. Same length, all from bar 1 (or the"),
        Note("brace), dry of sends, without the master chain."),
        Note("format: wav 24-bit, 16-bit (dithered), 32-bit"),
        Note("float, mp3, wav + mp3 from one render, or midi."),
        Note("mp3: 320, 256, 192 or 128 kbps, with an mp3."),
        Note("rate: the song's own, 44.1 or 48 kHz."),
        Note("to: a list that opens on \u{25b6} export here; enter"),
        Note("on a folder walks in and keeps the name. No / path."),
        Gap,
        Heading("the result card"),
        Note("Where it went, how long, peak and loudness."),
        Key("enter / esc", "back to the settings / close"),
        Gap,
        Note("Files go to ~/Music/Phosphor unless you pick"),
        Note("another folder. Mutes and solos play as they are;"),
        Note("the metronome never does. It asks before writing"),
        Note("over a file, and esc leaves the old one alone."),
        Note("The song keeps its settings: next time it is"),
        Note("spc+b enter. Headless: phosphor --export a.phos a.wav"),
        Note("(--range loop for the brace)."),
    ],
};
