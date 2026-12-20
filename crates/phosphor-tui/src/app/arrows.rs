//! Shift and an arrow: the capital of the arrow's letter.
//!
//! The arrows are h, j, k and l, and the capitals are the stride: H and L a
//! big step or the far edge, J and K a leap or a widened selection. A
//! terminal sends Shift and an arrow as the arrow with Shift held, which a
//! key table that takes `h` and ← together reads as a plain step. So a
//! table whose capitals are moves runs its key through [`capital`] first,
//! for the arrows its capitals use; a table whose capitals mean nothing —
//! a list, a card — keeps Shift and an arrow as the arrow. The letters are
//! the deck's ([`nav_letter`]), so the arrow keys, the deck's arrows and
//! the letters all agree.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use phosphor_app::surface::binding::{nav_letter, Nav};

/// Which arrows a key table's capitals answer.
#[derive(Clone, Copy)]
pub(crate) enum Arrows {
    /// ← and →, for H and L.
    Across,
    /// ↑ and ↓, for K and J.
    UpDown,
}

/// `key` as its capital letter when it is Shift and one of `arrows`, with
/// Shift still held, as the letter itself arrives; any other key as it is.
pub(crate) fn capital(key: KeyEvent, arrows: Arrows) -> KeyEvent {
    if !key.modifiers.contains(KeyModifiers::SHIFT) {
        return key;
    }
    let dir = match key.code {
        KeyCode::Left => Nav::Left,
        KeyCode::Right => Nav::Right,
        KeyCode::Up => Nav::Up,
        KeyCode::Down => Nav::Down,
        _ => return key,
    };
    let across = matches!(dir, Nav::Left | Nav::Right);
    if across != matches!(arrows, Arrows::Across) {
        return key;
    }
    KeyEvent { code: KeyCode::Char(nav_letter(dir, true)), ..key }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shifted(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::SHIFT)
    }

    #[test]
    fn shift_and_an_arrow_is_its_capital_only_where_asked() {
        let left = shifted(KeyCode::Left);
        assert_eq!(capital(left, Arrows::Across).code, KeyCode::Char('H'));
        assert_eq!(capital(left, Arrows::Across).modifiers, KeyModifiers::SHIFT);
        assert_eq!(capital(shifted(KeyCode::Right), Arrows::Across).code, KeyCode::Char('L'));
        assert_eq!(capital(shifted(KeyCode::Down), Arrows::UpDown).code, KeyCode::Char('J'));
        assert_eq!(capital(shifted(KeyCode::Up), Arrows::UpDown).code, KeyCode::Char('K'));
        // An arrow the table's capitals do not use stays the arrow.
        assert_eq!(capital(shifted(KeyCode::Up), Arrows::Across).code, KeyCode::Up);
        assert_eq!(capital(left, Arrows::UpDown).code, KeyCode::Left);
        // A plain arrow, and anything that is not an arrow, are untouched.
        let plain = KeyEvent::new(KeyCode::Left, KeyModifiers::NONE);
        assert_eq!(capital(plain, Arrows::Across), plain);
        assert_eq!(capital(shifted(KeyCode::Char('H')), Arrows::Across).code, KeyCode::Char('H'));
    }
}
