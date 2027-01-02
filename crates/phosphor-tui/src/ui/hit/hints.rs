//! Keys written on the screen — the hint bar's, a box's footer — read back
//! into the keys they name, so each is a button for its own key where it
//! is drawn.

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::layout::Rect;

use super::{HitMap, Target};

/// The keys a hint's label names, each with where it sits in the label
/// (`offset`, `width` in cells): `enter` is one key across the word, `jk`
/// is `j` then `k`, `H/L` is `H` and `L`, `u/^R` is `u` and Ctrl+R. A
/// label that names a range or a family of keys — `1-9`, `letter` — names
/// none, and is not clickable.
pub(crate) fn hint_keys(label: &str, mut each: impl FnMut(u16, u16, KeyCode, KeyModifiers)) {
    if let Some(code) = named_key(label) {
        return each(0, label.chars().count() as u16, code, KeyModifiers::NONE);
    }
    if label.contains('/') {
        let mut offset = 0;
        for part in label.split('/') {
            let width = part.chars().count() as u16;
            if let Some((code, mods)) = one_key(part) {
                each(offset, width, code, mods);
            }
            offset += width + 1;
        }
        return;
    }
    if let Some((code, mods)) = one_key(label) {
        return each(0, label.chars().count() as u16, code, mods);
    }
    // A pair written together — jk, hl, [], ↑↓ — is two keys, a cell each.
    let count = label.chars().count();
    if count == 2 && label.chars().all(|c| one_key(c.encode_utf8(&mut [0; 4])).is_some()) {
        for (i, c) in label.chars().enumerate() {
            if let Some((code, mods)) = one_key(c.encode_utf8(&mut [0; 4])) {
                each(i as u16, 1, code, mods);
            }
        }
    }
}

/// A box's own line of keys and their words, drawn from the left of
/// `line`: each key a button for itself where it sits, as the hint bar's
/// are — so a card or a picker can be answered where the eye already is.
pub(crate) fn footer_keys(hits: &mut HitMap, line: Rect, pairs: &[(&str, &str)]) {
    let mut x = line.x;
    for (key, words) in pairs {
        hint_keys(key, |offset, width, code, mods| {
            hits.add(Rect::new(x.saturating_add(offset), line.y, width, 1).intersection(line), Target::Key(code, mods));
        });
        x = x.saturating_add((key.chars().count() + words.chars().count()) as u16);
    }
}

/// A key written as a word.
fn named_key(word: &str) -> Option<KeyCode> {
    Some(match word {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "spc" => KeyCode::Char(' '),
        "\u{232b}" => KeyCode::Backspace,
        _ => return None,
    })
}

/// A single key: a printable character, an arrow, or `^x` for Ctrl+x.
fn one_key(text: &str) -> Option<(KeyCode, KeyModifiers)> {
    if let Some(code) = named_key(text) {
        return Some((code, KeyModifiers::NONE));
    }
    let mut chars = text.chars();
    let (first, second) = (chars.next()?, chars.next());
    if chars.next().is_some() {
        return None;
    }
    match (first, second) {
        ('^', Some(c)) => Some((KeyCode::Char(c.to_ascii_lowercase()), KeyModifiers::CONTROL)),
        ('\u{2191}', None) => Some((KeyCode::Up, KeyModifiers::NONE)),
        ('\u{2193}', None) => Some((KeyCode::Down, KeyModifiers::NONE)),
        ('\u{2190}', None) => Some((KeyCode::Left, KeyModifiers::NONE)),
        ('\u{2192}', None) => Some((KeyCode::Right, KeyModifiers::NONE)),
        // A capital is typed with Shift, and the terminal says so.
        (c, None) if c.is_ascii_uppercase() => Some((KeyCode::Char(c), KeyModifiers::SHIFT)),
        (c, None) if c.is_ascii_graphic() => Some((KeyCode::Char(c), KeyModifiers::NONE)),
        _ => None,
    }
}
