//! The few keys the window keeps for itself, and files dropped on it.
//!
//! The window takes only keys the app has no use for, so a key means the
//! same in the window as in the terminal: on a Mac, Cmd with = - 0 for the
//! text size, Cmd+Q and Cmd+W to close (the app asks about unsaved
//! changes), Cmd+Shift+V to paste the clipboard's text. Elsewhere Ctrl+V
//! is the app's own paste, so the window's are Ctrl+Shift with = - 0 and V,
//! and Shift+Insert, as in a Linux terminal; F11 fills the screen. Cmd+G
//! (Ctrl+Shift+G) steps the glow, which only a window has.

use std::path::PathBuf;

use winit::keyboard::{Key, ModifiersState, NamedKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Bigger,
    Smaller,
    ActualSize,
    Paste,
    Close,
    FullScreen,
    /// The glow: full, soft, off.
    Glow,
}

/// The window's shortcut `base` (the key with no modifiers) is with `mods`
/// held, if it is one.
pub fn shortcut(base: &Key, mods: ModifiersState, mac: bool) -> Option<Shortcut> {
    let (shift, ctrl, alt, logo) = (mods.shift_key(), mods.control_key(), mods.alt_key(), mods.super_key());
    if let Key::Named(named) = base {
        return match named {
            NamedKey::Insert if shift && !ctrl && !alt && !logo && !mac => Some(Shortcut::Paste),
            NamedKey::F11 if mods.is_empty() && !mac => Some(Shortcut::FullScreen),
            _ => None,
        };
    }
    let Key::Character(s) = base else { return None };
    let c = s.chars().next()?.to_ascii_lowercase();
    let held = if mac { logo && !ctrl && !alt } else { ctrl && shift && !alt && !logo };
    if !held {
        return None;
    }
    match c {
        '=' | '+' => Some(Shortcut::Bigger),
        '-' | '_' => Some(Shortcut::Smaller),
        '0' | ')' => Some(Shortcut::ActualSize),
        'v' if !mac || shift => Some(Shortcut::Paste),
        'g' if !shift || !mac => Some(Shortcut::Glow),
        'q' | 'w' if mac && !shift => Some(Shortcut::Close),
        _ => None,
    }
}

/// How the bar says the text size changed, and how to put it back.
pub fn size_words(points: f32, mac: bool) -> String {
    let reset = if mac { "Cmd+0" } else { "Ctrl+Shift+0" };
    format!("text size {points:.0} \u{b7} {reset} resets")
}

/// Files dropped on the window, as a terminal pastes them: each path quoted
/// the way a shell would read it back, spaces between — what the app
/// already imports when a file is dropped on a terminal.
pub fn dropped(paths: &[PathBuf], windows: bool) -> String {
    let quote = |p: &PathBuf| {
        let text = p.display().to_string();
        if windows {
            // A Windows path cannot hold a double quote.
            format!("\"{text}\"")
        } else {
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                if c.is_whitespace() || matches!(c, '\\' | '\'' | '"') {
                    out.push('\\');
                }
                out.push(c);
            }
            out
        }
    };
    paths.iter().map(quote).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::SmolStr;

    fn ch(s: &str) -> Key {
        Key::Character(SmolStr::new(s))
    }

    const CMD: ModifiersState = ModifiersState::SUPER;
    const CTRL_SHIFT: ModifiersState = ModifiersState::CONTROL.union(ModifiersState::SHIFT);

    #[test]
    fn the_size_keys() {
        assert_eq!(shortcut(&ch("="), CMD, true), Some(Shortcut::Bigger));
        assert_eq!(shortcut(&ch("="), CMD | ModifiersState::SHIFT, true), Some(Shortcut::Bigger), "Cmd++ too");
        assert_eq!(shortcut(&ch("-"), CMD, true), Some(Shortcut::Smaller));
        assert_eq!(shortcut(&ch("0"), CMD, true), Some(Shortcut::ActualSize));
        assert_eq!(shortcut(&ch("="), CTRL_SHIFT, false), Some(Shortcut::Bigger));
        assert_eq!(shortcut(&ch("-"), CTRL_SHIFT, false), Some(Shortcut::Smaller));
        assert_eq!(shortcut(&ch("0"), CTRL_SHIFT, false), Some(Shortcut::ActualSize));
    }

    /// Keys the app uses are left to it: Ctrl+= and Ctrl+- are plain keys
    /// to a terminal program, and Ctrl+V is the app's paste.
    #[test]
    fn the_apps_keys_are_left_alone() {
        assert_eq!(shortcut(&ch("="), ModifiersState::CONTROL, false), None);
        assert_eq!(shortcut(&ch("-"), ModifiersState::CONTROL, true), None);
        assert_eq!(shortcut(&ch("v"), ModifiersState::CONTROL, false), None);
        assert_eq!(shortcut(&ch("v"), CMD, true), None, "Cmd+V is the app's paste");
        assert_eq!(shortcut(&ch("c"), CMD, true), None);
        assert_eq!(shortcut(&ch("q"), ModifiersState::empty(), true), None);
        assert_eq!(shortcut(&Key::Named(NamedKey::F11), ModifiersState::empty(), true), None);
    }

    #[test]
    fn paste_close_and_full_screen() {
        assert_eq!(shortcut(&ch("v"), CMD | ModifiersState::SHIFT, true), Some(Shortcut::Paste));
        assert_eq!(shortcut(&ch("v"), CTRL_SHIFT, false), Some(Shortcut::Paste));
        assert_eq!(shortcut(&Key::Named(NamedKey::Insert), ModifiersState::SHIFT, false), Some(Shortcut::Paste));
        assert_eq!(shortcut(&ch("q"), CMD, true), Some(Shortcut::Close));
        assert_eq!(shortcut(&ch("w"), CMD, true), Some(Shortcut::Close));
        assert_eq!(shortcut(&Key::Named(NamedKey::F11), ModifiersState::empty(), false), Some(Shortcut::FullScreen));
    }

    /// Cmd+G on a Mac, Ctrl+Shift+G elsewhere; plain Ctrl+G is the app's.
    #[test]
    fn the_glow_key() {
        assert_eq!(shortcut(&ch("g"), CMD, true), Some(Shortcut::Glow));
        assert_eq!(shortcut(&ch("G"), CTRL_SHIFT, false), Some(Shortcut::Glow));
        assert_eq!(shortcut(&ch("g"), ModifiersState::CONTROL, false), None);
        assert_eq!(shortcut(&ch("g"), ModifiersState::empty(), true), None);
    }

    #[test]
    fn the_bar_says_how_to_reset() {
        assert_eq!(size_words(16.0, true), "text size 16 \u{b7} Cmd+0 resets");
        assert_eq!(size_words(9.0, false), "text size 9 \u{b7} Ctrl+Shift+0 resets");
    }

    /// A dropped file reads back as the path it is, spaces and quotes in
    /// its name and all.
    #[test]
    fn dropped_files_paste_as_shell_words() {
        let paths = vec![PathBuf::from("/Users/me/My Drums/kick 1.wav"), PathBuf::from("/tmp/it's.mid")];
        assert_eq!(dropped(&paths, false), "/Users/me/My\\ Drums/kick\\ 1.wav /tmp/it\\'s.mid");
        let win = vec![PathBuf::from("C:\\Music\\my loop.wav")];
        assert_eq!(dropped(&win, true), "\"C:\\Music\\my loop.wav\"");
    }
}
