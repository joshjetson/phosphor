//! The translation table: every class of key, against what crossterm
//! reads from a terminal for the same key.

use super::*;
use winit::keyboard::SmolStr;

const MAC: bool = true;
const PC: bool = false;

fn ch(s: &str) -> Key {
    Key::Character(SmolStr::new(s))
}

/// A key pressed with `mods`: `typed` is what the layout makes of it with
/// them held, `base` what it is with none.
fn key(typed: Key, base: Key, mods: ModifiersState, mac: bool) -> Option<KeyEvent> {
    let text = match &typed {
        Key::Character(s) => Some(s.to_string()),
        _ => None,
    };
    let press = Press { key: &typed, base: &base, text: text.as_deref(), mods, state: ElementState::Pressed, repeat: false };
    translate(&press, mac, false)
}

fn ev(code: KeyCode, modifiers: KeyModifiers) -> Option<KeyEvent> {
    Some(KeyEvent::new(code, modifiers))
}

const NONE: ModifiersState = ModifiersState::empty();
const SHIFT: ModifiersState = ModifiersState::SHIFT;
const CTRL: ModifiersState = ModifiersState::CONTROL;
const ALT: ModifiersState = ModifiersState::ALT;
const SUPER: ModifiersState = ModifiersState::SUPER;

#[test]
fn letters_and_capitals() {
    for mac in [MAC, PC] {
        assert_eq!(key(ch("a"), ch("a"), NONE, mac), ev(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(key(ch("A"), ch("a"), SHIFT, mac), ev(KeyCode::Char('A'), KeyModifiers::SHIFT));
        // A shifted symbol is the symbol, no Shift: `?` is `?`.
        assert_eq!(key(ch("?"), ch("/"), SHIFT, mac), ev(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(key(ch("1"), ch("1"), NONE, mac), ev(KeyCode::Char('1'), KeyModifiers::NONE));
    }
}

/// The layout decides the character: a German keyboard's ß, a French
/// one's letters where a US board has others.
#[test]
fn the_layouts_own_characters() {
    assert_eq!(key(ch("ß"), ch("ß"), NONE, PC), ev(KeyCode::Char('ß'), KeyModifiers::NONE));
    assert_eq!(key(ch("é"), ch("é"), NONE, MAC), ev(KeyCode::Char('é'), KeyModifiers::NONE));
    assert_eq!(key(ch("Ä"), ch("ä"), SHIFT, PC), ev(KeyCode::Char('Ä'), KeyModifiers::SHIFT));
}

#[test]
fn control_with_letters_is_the_control_byte() {
    for mac in [MAC, PC] {
        assert_eq!(key(ch("c"), ch("c"), CTRL, mac), ev(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert_eq!(key(ch("k"), ch("k"), CTRL, mac), ev(KeyCode::Char('k'), KeyModifiers::CONTROL));
        // Ctrl+I and Ctrl+M are Tab and Enter, the bytes they are.
        assert_eq!(key(ch("i"), ch("i"), CTRL, mac), ev(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(key(ch("m"), ch("m"), CTRL, mac), ev(KeyCode::Enter, KeyModifiers::NONE));
        // Shift is kept with Ctrl, as Windows sends it: Ctrl+Shift+Z redoes.
        assert_eq!(key(ch("Z"), ch("z"), CTRL | SHIFT, mac), ev(KeyCode::Char('z'), KeyModifiers::CONTROL | KeyModifiers::SHIFT));
        assert_eq!(key(ch("x"), ch("x"), CTRL | ALT, MAC), ev(KeyCode::Char('x'), KeyModifiers::CONTROL | KeyModifiers::ALT));
    }
}

#[test]
fn control_with_the_rest() {
    let pairs = [
        (" ", KeyCode::Char(' '), KeyModifiers::CONTROL),
        ("2", KeyCode::Char(' '), KeyModifiers::CONTROL),
        ("[", KeyCode::Esc, KeyModifiers::NONE),
        ("\\", KeyCode::Char('4'), KeyModifiers::CONTROL),
        ("]", KeyCode::Char('5'), KeyModifiers::CONTROL),
        ("7", KeyCode::Char('7'), KeyModifiers::CONTROL),
        ("8", KeyCode::Backspace, KeyModifiers::NONE),
        // No control byte: the character alone, as a terminal sends it.
        ("1", KeyCode::Char('1'), KeyModifiers::NONE),
        ("=", KeyCode::Char('='), KeyModifiers::NONE),
        (",", KeyCode::Char(','), KeyModifiers::NONE),
    ];
    for (typed, code, modifiers) in pairs {
        assert_eq!(key(ch(typed), ch(typed), CTRL, MAC), ev(code, modifiers), "Ctrl+{typed}");
    }
}

#[test]
fn alt_is_the_key_with_alt() {
    // Option would type ∂ on a Mac; as Alt it is d.
    assert_eq!(key(ch("∂"), ch("d"), ALT, MAC), ev(KeyCode::Char('d'), KeyModifiers::ALT));
    assert_eq!(key(ch("Î"), ch("d"), ALT | SHIFT, MAC), ev(KeyCode::Char('D'), KeyModifiers::ALT | KeyModifiers::SHIFT));
    assert_eq!(key(ch("d"), ch("d"), ALT, PC), ev(KeyCode::Char('d'), KeyModifiers::ALT));
    // AltGr on Windows arrives as Ctrl+Alt: what it typed is the key.
    assert_eq!(key(ch("@"), ch("q"), CTRL | ALT, PC), ev(KeyCode::Char('@'), KeyModifiers::NONE));
}

#[test]
fn command_is_super_with_letters_only() {
    assert_eq!(key(ch("c"), ch("c"), SUPER, MAC), ev(KeyCode::Char('c'), KeyModifiers::SUPER));
    assert_eq!(key(ch("Z"), ch("z"), SUPER | SHIFT, MAC), ev(KeyCode::Char('z'), KeyModifiers::SUPER | KeyModifiers::SHIFT));
    assert_eq!(key(ch("1"), ch("1"), SUPER, MAC), None);
    assert_eq!(key(Key::Named(NamedKey::ArrowLeft), Key::Named(NamedKey::ArrowLeft), SUPER, MAC), None);
    // The Windows key never reaches a terminal program.
    assert_eq!(key(ch("c"), ch("c"), SUPER, PC), None);
}

#[test]
fn named_keys() {
    let n = |k: NamedKey, mods| key(Key::Named(k), Key::Named(k), mods, MAC);
    assert_eq!(n(NamedKey::Enter, NONE), ev(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Enter, SHIFT), ev(KeyCode::Enter, KeyModifiers::NONE), "Shift+Enter is Enter");
    assert_eq!(n(NamedKey::Enter, ALT), ev(KeyCode::Enter, KeyModifiers::ALT));
    assert_eq!(n(NamedKey::Tab, NONE), ev(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Tab, SHIFT), ev(KeyCode::BackTab, KeyModifiers::SHIFT));
    assert_eq!(n(NamedKey::Backspace, NONE), ev(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Backspace, ALT), ev(KeyCode::Backspace, KeyModifiers::ALT));
    assert_eq!(n(NamedKey::Escape, NONE), ev(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Space, NONE), ev(KeyCode::Char(' '), KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Space, CTRL), ev(KeyCode::Char(' '), KeyModifiers::CONTROL));
    assert_eq!(n(NamedKey::Space, SHIFT), ev(KeyCode::Char(' '), KeyModifiers::NONE));
    assert_eq!(n(NamedKey::ArrowUp, NONE), ev(KeyCode::Up, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::ArrowDown, SHIFT | ALT), ev(KeyCode::Down, KeyModifiers::SHIFT | KeyModifiers::ALT));
    assert_eq!(n(NamedKey::ArrowLeft, CTRL), ev(KeyCode::Left, KeyModifiers::CONTROL));
    assert_eq!(n(NamedKey::ArrowRight, NONE), ev(KeyCode::Right, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Home, NONE), ev(KeyCode::Home, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::End, NONE), ev(KeyCode::End, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::PageUp, NONE), ev(KeyCode::PageUp, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::PageDown, NONE), ev(KeyCode::PageDown, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Delete, NONE), ev(KeyCode::Delete, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::Insert, NONE), ev(KeyCode::Insert, KeyModifiers::NONE));
    assert_eq!(n(NamedKey::F1, NONE), ev(KeyCode::F(1), KeyModifiers::NONE));
    assert_eq!(n(NamedKey::F10, SHIFT), ev(KeyCode::F(10), KeyModifiers::SHIFT));
    assert_eq!(n(NamedKey::F12, NONE), ev(KeyCode::F(12), KeyModifiers::NONE));
    // A modifier on its own is nothing to a terminal.
    assert_eq!(n(NamedKey::Shift, SHIFT), None);
    assert_eq!(n(NamedKey::Control, CTRL), None);
}

/// Held keys repeat as presses, and keys coming up are dropped — unless
/// the computer keyboard asked for both, as it asks a terminal.
#[test]
fn repeats_and_releases_follow_what_the_app_asked_for() {
    let a = ch("a");
    let press = |state, repeat| Press { key: &a, base: &a, text: Some("a"), mods: NONE, state, repeat };
    assert_eq!(translate(&press(ElementState::Pressed, true), MAC, false).unwrap().kind, KeyEventKind::Press);
    assert_eq!(translate(&press(ElementState::Released, false), MAC, false), None);
    assert_eq!(translate(&press(ElementState::Pressed, false), MAC, true).unwrap().kind, KeyEventKind::Press);
    assert_eq!(translate(&press(ElementState::Pressed, true), MAC, true).unwrap().kind, KeyEventKind::Repeat);
    let up = translate(&press(ElementState::Released, false), MAC, true).unwrap();
    assert_eq!((up.code, up.kind), (KeyCode::Char('a'), KeyEventKind::Release));
}

/// Text typed through a dead key arrives composed.
#[test]
fn a_dead_key_composes() {
    let e = ch("e");
    let press = Press { key: &e, base: &e, text: Some("é"), mods: NONE, state: ElementState::Pressed, repeat: false };
    assert_eq!(translate(&press, MAC, false), ev(KeyCode::Char('é'), KeyModifiers::NONE));
    let dead = Key::Dead(Some('´'));
    let press = Press { key: &dead, base: &dead, text: None, mods: NONE, state: ElementState::Pressed, repeat: false };
    assert_eq!(translate(&press, MAC, false), None, "the dead key itself types nothing yet");
}
