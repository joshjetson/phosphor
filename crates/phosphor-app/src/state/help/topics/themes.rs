//! Help topic: themes.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "themes",
    summary: "nine palettes, and where the choice is kept",
    body: &[
        Key("spc+v", "cycle to the next theme"),
        Gap,
        Note("Nine palettes, in this order:"),
        Note("Phosphor \u{00b7} SpaceVim \u{00b7} Gruvbox \u{00b7} Midnight"),
        Note("Dracula \u{00b7} Nord \u{00b7} Jellybean \u{00b7} Catppuccin"),
        Note("SpaceVim2"),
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
