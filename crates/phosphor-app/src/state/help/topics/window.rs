//! Help topic: the optional window version.

use crate::state::help::HelpTopic;
use crate::state::help::HelpLine::{Gap, Heading, Key, Note};

pub(crate) const TOPIC: HelpTopic = HelpTopic {
    title: "window",
    summary: "optional: the same Phosphor in a window",
    body: &[
        Note("The terminal is Phosphor's home. phosphor --gui"),
        Note("opens the same screens and keys in a window of its"),
        Note("own: crisp waveforms, meters and knobs, right-click"),
        Note("that just works, files dropped straight onto it."),
        Gap,
        Heading("keys only the window has"),
        Note("On a Mac with Cmd; elsewhere with Ctrl+Shift."),
        Key("cmd+= / cmd+-", "text bigger \u{00b7} smaller"),
        Key("cmd+0", "text back to its first size"),
        Key("cmd+g", "the glow: full, soft, off"),
        Key("cmd+shift+v", "paste text (Ctrl+Shift+V, Shift+Insert)"),
        Key("cmd+q / cmd+w", "close (a Mac): asks about unsaved changes"),
        Key("f11", "full screen (off a Mac)"),
        Key("spc+*", "motion in the window, kept apart from the"),
        Note("terminal's. A Mac set to reduce motion opens the"),
        Note("window with motion off."),
        Gap,
        Heading("getting it"),
        Note("The Windows download has it. On a Mac or Linux:"),
        Note("cargo install phosphor-studio --locked --features gui"),
        Note("On a Mac, assets/macos/make-app.sh makes an app for"),
        Note("your Applications folder and the Dock. On Linux,"),
        Note("assets/linux/phosphor.desktop adds it to the menus."),
        Note("Builds for the Raspberry Pi leave the window out."),
    ],
};
