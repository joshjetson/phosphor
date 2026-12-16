//! Help topic: controllers.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "controllers",
    summary: "teach your own knobs and pads (MIDI learn)",
    body: &[
        Note("Any MIDI controller's knobs, faders and pads can be"),
        Note("taught what to do. Point at a control, press M, then"),
        Note("move a knob or press a pad on the controller."),
        Gap,
        Heading("where M learns"),
        Key("[inst]/[synth]", "the instrument control under the cursor"),
        Key("plugin panel", "an effect plugin's control, too"),
        Key("fader, pan, snd", "the selected track's level, pan or send"),
        Key("rec, loop, met", "on the transport pane: that switch"),
        Key("esc", "call a learn off \u{00b7} any other key does too"),
        Gap,
        Heading("the map (spc+c)"),
        Note("Every switch and strip control, and every instrument"),
        Note("control a knob has learned. Play, stop and next track"),
        Note("are taught from here."),
        Key("j / k", "walk the list"),
        Key("enter", "learn the row: move a knob or press a pad"),
        Key("d", "forget the row (it asks first)"),
        Gap,
        Heading("how a knob behaves"),
        Note("A knob moves the selected track, whichever it is. One"),
        Note("knob can be cutoff on the Prophet-6 and tone on the"),
        Note("Rhodes: teach it on each. On an instrument it was not"),
        Note("taught, it moves the control in the same place on the"),
        Note("panel as the last one it learned."),
        Note("A knob that is not where the value is does nothing"),
        Note("until it reaches it, so nothing jumps. Endless"),
        Note("encoders are recognised by themselves and step."),
        Note("Pads are buttons: they learn switches only."),
        Note("Learned knobs no longer reach the instrument as their"),
        Note("raw CC; the mod wheel, pedal and keys play as before."),
        Note("The map is kept for this computer, not in the song."),
        Note("The Phosphor Deck is never learned from."),
    ],
};
