//! Help topic: themes.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "themes",
    summary: "seventeen palettes, and where yours is kept",
    body: &[
        Key("spc+v", "cycle to the next theme"),
        Gap,
        Note("Seventeen palettes, in this order:"),
        Note("Phosphor \u{00b7} SpaceVim \u{00b7} Gruvbox \u{00b7} Midnight"),
        Note("Dracula \u{00b7} Nord \u{00b7} Jellybean \u{00b7} Catppuccin"),
        Note("SpaceVim2 \u{00b7} Koehler \u{00b7} SynthWave"),
        Note("Contrast Dark \u{00b7} Contrast Light"),
        Note("Console \u{00b7} Scope \u{00b7} Paper \u{00b7} Manila"),
        Gap,
        Note("Every theme keeps every word at 4.5:1 or more."),
        Note("Still hard to read? Contrast Dark and Contrast"),
        Note("Light (and Koehler) go further."),
        Gap,
        Note("The name of the one you land on is shown on the"),
        Note("bottom bar as you cycle."),
        Gap,
        Note("The choice is written to config.json in the"),
        Note("application folder \u{2014} ~/.phosphor on macOS and"),
        Note("Linux, %APPDATA%\\phosphor on Windows \u{2014} and is read"),
        Note("back the next time Phosphor starts."),
        Gap,
        Note("Every colour on the screen comes from the palette,"),
        Note("this help page included."),
    ],
};
