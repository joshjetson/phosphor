//! Help topic: external synths (MIDI out) and the MIDI clock.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "external synths",
    summary: "play hardware over MIDI, and send it the clock",
    body: &[
        Note("A track can play a synth or drum machine on a MIDI"),
        Note("port: its clips, live keys, arp and chord devices and"),
        Note("controller lanes all go out on its channel."),
        Gap,
        Heading("add one"),
        Key("spc+a", "Tracks \u{b7} External synth (MIDI out)"),
        Key("[inst] tab", "its port, channel, bank, program, latency"),
        Key("enter on port", "the port list: j/k, enter picks, esc"),
        Key("h / l", "change the row \u{b7} H / L by more"),
        Note("The program (and bank) go out when picked, when the"),
        Note("song opens and when the synth is plugged in, never"),
        Note("on play: your edits on the synth are safe."),
        Note("Latency: how late the synth sounds. Its notes leave"),
        Note("that much early and the rest of the mix waits."),
        Note("To hear it, record it on an audio track on input 1/2."),
        Note("Its fader sends CC 7 (the cell reads it) and its pan"),
        Note("CC 10, once moved; lanes on them too. Sends need audio."),
        Gap,
        Heading("no stuck notes"),
        Note("Stop, mute, a loop's wrap and a port change end every"),
        Note("note sent. spc+! also sends all notes off everywhere."),
        Note("A port not plugged in keeps its name, red, and the"),
        Note("track plays again the moment it is back."),
        Gap,
        Heading("midi clock (spc+g, tab)"),
        Key("j / k", "a port \u{b7} enter: clock off, playing, always"),
        Key("h / l", "its offset, 0.1 ms \u{b7} H / L by 1 ms"),
        Note("Start from bar 1, else song position and continue."),
        Note("The clock follows tempo changes; at a loop's wrap or"),
        Note("a jump it sends the new position, so a drum machine"),
        Note("stays on the song's bar. Kept for this computer."),
        Note("An export or freeze never sends MIDI: record the"),
        Note("synth to audio to have it in the file."),
    ],
};
