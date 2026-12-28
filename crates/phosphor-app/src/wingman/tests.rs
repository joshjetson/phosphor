use super::*;

fn bits(pitches: &[u8]) -> u128 {
    pitches.iter().fold(0, |b, &p| b | 1u128 << p)
}

/// Chords are named the house way, bass first for a slash; two notes
/// or one are listed, not guessed at; silence is no name.
#[test]
fn chords_are_named_the_house_way() {
    assert_eq!(name(bits(&[57, 60, 64, 67])).as_deref(), Some("Am7"));
    assert_eq!(name(bits(&[52, 60, 64, 67])).as_deref(), Some("C/E"));
    assert_eq!(name(bits(&[45, 52])).as_deref(), Some("A E"));
    assert_eq!(name(bits(&[45])).as_deref(), Some("A"));
    assert_eq!(name(0), None);
}

/// Every octave of a pitch is its class.
#[test]
fn classes_fold_the_octaves() {
    assert_eq!(classes(bits(&[0, 12, 127])), 1 | 1 << 7);
    assert_eq!(classes(bits(&[57, 60, 64, 67])), 1 << 9 | 1 | 1 << 4 | 1 << 7);
}
