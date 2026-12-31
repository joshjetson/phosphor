//! Whether the terminal hands its right-clicks to Phosphor.
//!
//! iTerm2, as it comes, keeps the right button for its own menu even while
//! a program reads the mouse: its pointer bindings put "Open Context Menu"
//! on a single right-click, and that binding is acted on before the click
//! is reported, so a right-click — and a trackpad's two-finger click, which
//! macOS turns into one — never reaches the program at all. Only its
//! Settings › Pointer › General › "Right click reported to apps, does not
//! open menu" (the `ReportRightClick` default, off unless ticked) hands it
//! over; Ctrl+click has a tick of its own beside it. Nothing a program
//! writes to the terminal can ask for it, so all Phosphor can do is notice
//! and say where the tick is.
//!
//! The settings are read from the computer Phosphor runs on, which is only
//! the one the player sits at when there is no SSH between them: over SSH
//! the docs are the only word on it.

use std::process::{Command, Stdio};

/// What the bar says, once a run, while iTerm2 keeps the right-clicks: the
/// setting that hands them over, and the key that needs no setting.
pub const ITERM_WORDS: &str =
    "right-clicks go to iTerm2's menu \u{b7} tick Settings \u{203a} Pointer \u{203a} Right click reported to apps \u{b7} or press ?";

/// The same, for a bar too narrow for the setting's path: the mouse's
/// help card (Space H) has it.
pub const ITERM_WORDS_SHORT: &str = "iTerm2 keeps right-clicks \u{b7} ? for the menu";

/// Whether this run is inside an iTerm2 on this computer that keeps its
/// right-clicks to itself. Asks iTerm2's saved settings, so it is for the
/// start of a run, never a frame: two short reads.
#[must_use]
pub fn iterm_keeps_right_click() -> bool {
    if !cfg!(target_os = "macos") || cfg!(test) {
        return false;
    }
    let env = |name: &str| std::env::var(name).ok();
    let remote = env("SSH_CONNECTION").is_some() || env("SSH_TTY").is_some();
    if remote || !in_iterm(env("TERM_PROGRAM").as_deref(), env("LC_TERMINAL").as_deref()) {
        return false;
    }
    keeps(read_iterm("ReportRightClick").as_deref(), read_iterm("PointerActions").as_deref())
}

/// Whether the terminal is iTerm2: its own name for itself, or the one it
/// leaves for programs run inside tmux (where `TERM_PROGRAM` is tmux's).
fn in_iterm(term_program: Option<&str>, lc_terminal: Option<&str>) -> bool {
    term_program == Some("iTerm.app") || lc_terminal == Some("iTerm2")
}

/// One of iTerm2's saved settings as `defaults` prints it; `None` when it
/// has never been written, which leaves iTerm2's own default in force.
fn read_iterm(key: &str) -> Option<String> {
    let out = Command::new("defaults")
        .args(["read", "com.googlecode.iterm2", key])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Whether iTerm2 keeps a right-click, from its `ReportRightClick` setting
/// and its pointer bindings as `defaults` prints them. The click is kept
/// while the tick is off and a single right-click is bound to something —
/// which it is when no bindings have been saved, as iTerm2's own put its
/// menu there.
fn keeps(report_right_click: Option<&str>, pointer_actions: Option<&str>) -> bool {
    let reported = report_right_click.is_some_and(|value| value.trim() == "1");
    let bound = pointer_actions.is_none_or(|actions| actions.contains("\"Button,1,1,,\""));
    !reported && bound
}

#[cfg(test)]
mod tests {
    use super::*;

    /// iTerm2's bindings as a fresh install saves them, printed by
    /// `defaults read com.googlecode.iterm2 PointerActions`.
    const FRESH: &str = r#"{
    "Button,1,1,," =     {
        Action = kContextMenuPointerAction;
    };
    "Button,2,1,," =     {
        Action = kPasteFromClipboardPointerAction;
    };
}"#;

    /// As it comes — the tick never written, the bindings iTerm2's own,
    /// saved or not — iTerm2 keeps the right-click.
    #[test]
    fn a_fresh_iterm_keeps_its_right_clicks() {
        assert!(keeps(None, None));
        assert!(keeps(None, Some(FRESH)));
        assert!(keeps(Some("0\n"), Some(FRESH)));
    }

    /// The tick hands them over; so does taking the menu off the right
    /// button in the bindings.
    #[test]
    fn the_tick_or_an_unbound_button_hands_them_over() {
        assert!(!keeps(Some("1\n"), Some(FRESH)));
        assert!(!keeps(Some("1\n"), None));
        let unbound = FRESH.replace("\"Button,1,1,,\"", "\"Button,1,2,,\"");
        assert!(!keeps(None, Some(&unbound)));
    }

    /// iTerm2 by its own name, or by the name it leaves inside tmux.
    #[test]
    fn iterm_is_known_inside_tmux_too() {
        assert!(in_iterm(Some("iTerm.app"), None));
        assert!(in_iterm(Some("tmux"), Some("iTerm2")));
        assert!(!in_iterm(Some("Apple_Terminal"), None));
        assert!(!in_iterm(None, None));
    }

    /// The short words fit beside a mode tag in the smallest terminal (43
    /// columns of a 60-column bar); the long ones beside one in a 140.
    #[test]
    fn the_words_fit_their_bars() {
        assert!(ITERM_WORDS_SHORT.chars().count() <= 43, "{ITERM_WORDS_SHORT}");
        assert!(ITERM_WORDS.chars().count() <= 140 - 17, "{ITERM_WORDS}");
    }
}
