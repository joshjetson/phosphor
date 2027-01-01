//! A key pressed in the window, as the terminal would have sent it.
//!
//! The app was written against what a terminal can say, and what it says
//! is narrower than what a window hears: Ctrl+M is Enter, Shift+Enter is
//! Enter, Ctrl with a digit is mostly just the digit. So a key here becomes
//! the crossterm event a terminal on macOS or Linux turns the same key into
//! — the one every key in the app is already tested against — with two
//! gains a terminal cannot give: Ctrl+Shift with a letter keeps its Shift
//! (as Windows and the kitty protocol send it, so Ctrl+Shift+Z redoes), and
//! Cmd with a letter arrives as Super on a Mac (the app's Cmd+C, X, V, Z).
//!
//! The character is the keyboard layout's: what the key types, Shift and
//! Option included, never a guess from the key's place on the board.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
use winit::event::ElementState;
use winit::keyboard::{Key, ModifiersState, NamedKey};

/// One key as the window heard it, in the parts the translation needs.
pub struct Press<'a> {
    /// What the key means with its modifiers, Ctrl aside.
    pub key: &'a Key,
    /// What it means with none held (`key_without_modifiers`).
    pub base: &'a Key,
    /// The text it typed, dead keys composed.
    pub text: Option<&'a str>,
    pub mods: ModifiersState,
    pub state: ElementState,
    pub repeat: bool,
}

/// The terminal's event for `press`, or `None` for a key a terminal never
/// sends (a modifier alone, Cmd with a digit, a key coming up while the
/// app has not asked for key-ups). `mac` picks Option-as-Alt and Cmd;
/// `releases` is whether the app asked for key-ups and repeats.
pub fn translate(press: &Press, mac: bool, releases: bool) -> Option<KeyEvent> {
    let kind = match (press.state, press.repeat) {
        (ElementState::Pressed, false) => KeyEventKind::Press,
        (ElementState::Pressed, true) if releases => KeyEventKind::Repeat,
        (ElementState::Pressed, true) => KeyEventKind::Press,
        (ElementState::Released, _) if releases => KeyEventKind::Release,
        (ElementState::Released, _) => return None,
    };
    let (code, modifiers) = meaning(press, mac)?;
    Some(KeyEvent { code, modifiers, kind, state: KeyEventState::NONE })
}

fn meaning(press: &Press, mac: bool) -> Option<(KeyCode, KeyModifiers)> {
    let m = press.mods;
    let (shift, ctrl, alt) = (m.shift_key(), m.control_key(), m.alt_key());
    let mut held = KeyModifiers::NONE;
    held.set(KeyModifiers::SHIFT, shift);
    held.set(KeyModifiers::CONTROL, ctrl);
    held.set(KeyModifiers::ALT, alt);
    let alt_only = if alt { KeyModifiers::ALT } else { KeyModifiers::NONE };

    if m.super_key() {
        return if mac { command(press.base, shift) } else { None };
    }
    if let Key::Named(named) = press.key {
        return named_key(*named, held, shift, ctrl, alt_only);
    }
    // Windows reports AltGr as Ctrl+Alt: the character it typed is text.
    let altgr = !mac && ctrl && alt;
    if ctrl && !altgr {
        return control(first(press.base).map(|c| c.to_ascii_lowercase()), first(press.key), shift, alt);
    }
    let c = if alt && mac {
        // Option types é and ø on a Mac; as Alt it is the key itself, as a
        // terminal set to send Option as Esc+ gives it.
        let c = first(press.base)?;
        if shift { c.to_uppercase().next().unwrap_or(c) } else { c }
    } else {
        press.text.and_then(|t| t.chars().next()).filter(|c| !c.is_control()).or_else(|| first(press.key))?
    };
    let mut modifiers = if alt && !altgr { KeyModifiers::ALT } else { KeyModifiers::NONE };
    // A capital comes from the terminal with Shift held; a symbol does not.
    modifiers.set(KeyModifiers::SHIFT, c.is_uppercase());
    Some((KeyCode::Char(c), modifiers))
}

fn first(key: &Key) -> Option<char> {
    match key {
        Key::Character(s) => s.chars().next(),
        _ => None,
    }
}

/// Cmd with a letter, as Super; Cmd with anything else is the system's.
fn command(base: &Key, shift: bool) -> Option<(KeyCode, KeyModifiers)> {
    let c = first(base)?.to_ascii_lowercase();
    if !c.is_ascii_lowercase() {
        return None;
    }
    let mut modifiers = KeyModifiers::SUPER;
    modifiers.set(KeyModifiers::SHIFT, shift);
    Some((KeyCode::Char(c), modifiers))
}

/// Ctrl with a character: the control byte a terminal sends, read back the
/// way crossterm reads it.
fn control(base: Option<char>, typed: Option<char>, shift: bool, alt: bool) -> Option<(KeyCode, KeyModifiers)> {
    let mut with = KeyModifiers::CONTROL;
    with.set(KeyModifiers::ALT, alt);
    let c = base?;
    let code = match c {
        // Tab and Enter are those bytes themselves.
        'i' => return Some((KeyCode::Tab, KeyModifiers::NONE)),
        'm' => return Some((KeyCode::Enter, KeyModifiers::NONE)),
        'a'..='z' => {
            with.set(KeyModifiers::SHIFT, shift);
            KeyCode::Char(c)
        }
        '2' | '@' | ' ' => KeyCode::Char(' '),
        '3' | '[' => return Some((KeyCode::Esc, KeyModifiers::NONE)),
        '4' | '\\' => KeyCode::Char('4'),
        '5' | ']' => KeyCode::Char('5'),
        '6' | '^' => KeyCode::Char('6'),
        '7' | '/' | '-' | '_' => KeyCode::Char('7'),
        '8' => return Some((KeyCode::Backspace, KeyModifiers::NONE)),
        // Anything else has no control byte: the character alone.
        _ => {
            let typed = typed.unwrap_or(c);
            let shifted = if typed.is_uppercase() { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
            return Some((KeyCode::Char(typed), shifted));
        }
    };
    Some((code, with))
}

/// The keys with names. Enter, Tab, Backspace and Esc keep only Alt, as a
/// terminal's bytes for them do; the arrows, the F keys and the editing
/// keys keep every modifier, as a terminal's escape sequences for them do.
fn named_key(
    named: NamedKey,
    held: KeyModifiers,
    shift: bool,
    ctrl: bool,
    alt_only: KeyModifiers,
) -> Option<(KeyCode, KeyModifiers)> {
    let code = match named {
        NamedKey::Enter => return Some((KeyCode::Enter, alt_only)),
        NamedKey::Tab if shift => return Some((KeyCode::BackTab, KeyModifiers::SHIFT)),
        NamedKey::Tab => return Some((KeyCode::Tab, alt_only)),
        NamedKey::Backspace => return Some((KeyCode::Backspace, alt_only)),
        NamedKey::Escape => return Some((KeyCode::Esc, KeyModifiers::NONE)),
        NamedKey::Space => {
            let mut with = alt_only;
            with.set(KeyModifiers::CONTROL, ctrl);
            return Some((KeyCode::Char(' '), with));
        }
        NamedKey::ArrowUp => KeyCode::Up,
        NamedKey::ArrowDown => KeyCode::Down,
        NamedKey::ArrowLeft => KeyCode::Left,
        NamedKey::ArrowRight => KeyCode::Right,
        NamedKey::Home => KeyCode::Home,
        NamedKey::End => KeyCode::End,
        NamedKey::PageUp => KeyCode::PageUp,
        NamedKey::PageDown => KeyCode::PageDown,
        NamedKey::Insert => KeyCode::Insert,
        NamedKey::Delete => KeyCode::Delete,
        _ => KeyCode::F(f_number(named)?),
    };
    Some((code, held))
}

fn f_number(named: NamedKey) -> Option<u8> {
    use NamedKey::*;
    let all = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20];
    all.iter().position(|&f| f == named).map(|i| i as u8 + 1)
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
