use super::*;

fn keys_of(label: &str) -> Vec<(u16, u16, KeyCode, KeyModifiers)> {
    let mut found = Vec::new();
    hint_keys(label, |o, w, c, m| found.push((o, w, c, m)));
    found
}

#[test]
fn what_is_drawn_last_is_found_first() {
    let mut map = HitMap::default();
    map.add(Rect::new(0, 0, 10, 5), Target::Pane(Pane::Tracks));
    map.add(Rect::new(2, 1, 3, 1), Target::Track(0, TrackElement::Mute));
    assert_eq!(map.at(3, 1).map(|h| h.1), Some(Target::Track(0, TrackElement::Mute)));
    assert_eq!(map.at(6, 1).map(|h| h.1), Some(Target::Pane(Pane::Tracks)));
    assert_eq!(map.at(10, 1), None);
}

#[test]
fn an_overlay_covers_all_but_the_hint_bar() {
    let screen = Rect::new(0, 0, 60, 16);
    let mut map = HitMap::default();
    map.add(Rect::new(0, 15, 5, 1), Target::Key(KeyCode::Esc, KeyModifiers::NONE));
    map.add(Rect::new(0, 3, 60, 3), Target::Track(0, TrackElement::Label));
    map.cover(screen, Target::Dismiss);
    map.add(Rect::new(4, 10, 20, 1), Target::MenuRow(2));
    assert_eq!(map.at(1, 4).map(|h| h.1), Some(Target::Dismiss));
    assert_eq!(map.at(5, 10).map(|h| h.1), Some(Target::MenuRow(2)));
    assert_eq!(map.at(1, 15).map(|h| h.1), Some(Target::Key(KeyCode::Esc, KeyModifiers::NONE)));
}

#[test]
fn clearing_keeps_the_room() {
    let mut map = HitMap::default();
    let room = map.spots.capacity();
    for i in 0..300 {
        map.add(Rect::new(0, 0, 1, 1), Target::MenuRow(i));
    }
    map.clear();
    assert!(map.at(0, 0).is_none());
    assert_eq!(map.spots.capacity(), room);
}

#[test]
fn a_hint_names_its_keys_where_they_sit() {
    let none = KeyModifiers::NONE;
    assert_eq!(keys_of("enter"), vec![(0, 5, KeyCode::Enter, none)]);
    assert_eq!(keys_of("jk"), vec![(0, 1, KeyCode::Char('j'), none), (1, 1, KeyCode::Char('k'), none)]);
    assert_eq!(
        keys_of("H/L"),
        vec![(0, 1, KeyCode::Char('H'), KeyModifiers::SHIFT), (2, 1, KeyCode::Char('L'), KeyModifiers::SHIFT)]
    );
    assert_eq!(keys_of("u/^R"), vec![(0, 1, KeyCode::Char('u'), none), (2, 2, KeyCode::Char('r'), KeyModifiers::CONTROL)]);
    assert_eq!(keys_of("\u{2191}\u{2193}"), vec![(0, 1, KeyCode::Up, none), (1, 1, KeyCode::Down, none)]);
    assert_eq!(keys_of("d"), vec![(0, 1, KeyCode::Char('d'), none)]);
    assert_eq!(keys_of("^k"), vec![(0, 2, KeyCode::Char('k'), KeyModifiers::CONTROL)]);
    assert!(keys_of("1-9").is_empty());
    assert!(keys_of("letter").is_empty());
}
