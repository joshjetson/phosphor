use super::*;
use crate::timeline::TICKS_PER_BAR;

const BAR: i64 = TICKS_PER_BAR;

fn sig(num: u8, den: u8) -> Signature {
    Signature::new(num, den).unwrap()
}

fn plain() -> TempoMap {
    TempoMap::default()
}

#[test]
fn a_tempo_is_added_then_given_a_new_value_in_place() {
    let map = set_tempo(&plain(), 4 * BAR, 12_800);
    assert_eq!(map.tempos().len(), 2);
    assert_eq!(map.centibpm_at(4 * BAR), 12_800);
    let map = set_tempo(&map, 4 * BAR, 9_000);
    assert_eq!(map.tempos().len(), 2, "a value typed on a point replaces it");
    assert_eq!(map.centibpm_at(4 * BAR), 9_000);
    let map = set_tempo(&map, 0, 10_000);
    assert_eq!(map.base_centibpm(), 10_000, "a on bar 1 changes the song's tempo");
}

#[test]
fn bar_one_stays_and_says_why() {
    let map = set_tempo(&plain(), 4 * BAR, 12_800);
    assert_eq!(delete(&map, RulerRow::Tempo, 0).unwrap_err(), "bar 1 always has a tempo \u{00b7} a changes it");
    assert_eq!(delete(&map, RulerRow::Signature, 0).unwrap_err(), "bar 1 always has a signature \u{00b7} a changes it");
    assert_eq!(delete(&map, RulerRow::Tempo, BAR).unwrap_err(), "no tempo change here");
    let gone = delete(&map, RulerRow::Tempo, 4 * BAR).unwrap();
    assert!(gone.is_constant());
}

/// A ramp needs somewhere to ramp to; a second `r` makes it a jump again.
#[test]
fn r_turns_a_segment_into_a_ramp_and_back() {
    assert!(toggle_ramp(&plain(), 0).is_err());
    let map = set_tempo(&plain(), 4 * BAR, 18_000);
    let (ramped, on) = toggle_ramp(&map, 2 * BAR).unwrap();
    assert!(on);
    assert!(ramped.tempos()[0].ramp, "the segment the cursor is in is the one that ramps");
    assert!((ramped.bpm_at(2 * BAR) - 150.0).abs() < 1.0);
    assert_eq!(tempo_words(&ramped, 0), "tempo at bar 1: 120 (ramps to 180)");
    let (back, on) = toggle_ramp(&ramped, 2 * BAR).unwrap();
    assert!(!on);
    assert_eq!(back, map);
}

/// A held point walks, but never past its neighbours and never off bar 1.
#[test]
fn a_moved_point_stops_at_its_neighbours() {
    let map = set_tempo(&set_tempo(&plain(), 4 * BAR, 13_000), 8 * BAR, 14_000);
    let moved = move_point(&map, RulerRow::Tempo, 4 * BAR, 5 * BAR).unwrap();
    assert_eq!(moved.tempos()[1].tick, 5 * BAR);
    assert_eq!(move_point(&map, RulerRow::Tempo, 4 * BAR, 8 * BAR).unwrap_err(), "another tempo change at bar 9");
    assert_eq!(move_point(&map, RulerRow::Tempo, 4 * BAR, 0).unwrap_err(), "another tempo change at bar 1");
    assert_eq!(move_point(&map, RulerRow::Tempo, 0, BAR).unwrap_err(), "bar 1's tempo stays at bar 1");
}

/// `+`/`-` ride the segment under the playhead, held to 20..=999.
#[test]
fn a_nudge_moves_the_segment_under_the_playhead() {
    let map = set_tempo(&plain(), 16 * BAR, 12_800);
    let (map, index) = nudge(&map, 17 * BAR + 5, 100);
    assert_eq!(index, 1);
    assert_eq!(tempo_words(&map, index), "tempo at bar 17: 129");
    let (map, index) = nudge(&map, 3 * BAR, -100);
    assert_eq!((index, map.base_centibpm()), (0, 11_900));
    let (low, _) = nudge(&TempoMap::constant(2_050), 0, -100);
    assert_eq!(low.base_centibpm(), MIN_CENTIBPM);
}

/// Bars renumber after a signature, and a later point an earlier change
/// leaves inside a bar is named.
#[test]
fn signatures_renumber_and_name_a_short_bar() {
    let map = set_signature(&plain(), 2 * BAR, sig(7, 8));
    assert_eq!(map.bar_start(3), 2 * BAR + 3360);
    assert_eq!(short_bar_words(&map), None);
    let map = set_signature(&map, 0, sig(3, 4));
    // Two bars of 3/4 end at 5760, and the 7/8 at 7680 is 1920 into bar 3.
    assert_eq!(short_bar_words(&map).unwrap(), "bar 3 is cut short to start the 7/8 at bar 4");
}

#[test]
fn y_lifts_a_point_or_the_brace_and_p_lays_them_down_with_their_spacing() {
    let map = set_tempo(&set_tempo(&plain(), 4 * BAR, 13_000), 6 * BAR, 14_000);
    let one = copy(&map, RulerRow::Tempo, 4 * BAR, None).unwrap();
    assert_eq!(one, RulerClip::Tempos(vec![TempoPoint { tick: 0, centibpm: 13_000, ramp: false }]));
    assert!(copy(&map, RulerRow::Tempo, 5 * BAR, None).is_none(), "nothing here and no brace");
    let both = copy(&map, RulerRow::Tempo, 5 * BAR, Some((3 * BAR, 8 * BAR))).unwrap();
    assert_eq!(both.len(), 2);

    assert_eq!(paste_replaces(&map, &both, 6 * BAR), 1);
    let pasted = paste(&map, &both, 10 * BAR);
    let ticks: Vec<_> = pasted.tempos().iter().map(|p| (p.tick, p.centibpm)).collect();
    assert_eq!(ticks, vec![(0, 12_000), (4 * BAR, 13_000), (6 * BAR, 14_000), (10 * BAR, 13_000), (12 * BAR, 14_000)]);

    let sigs = set_signature(&plain(), 2 * BAR, sig(7, 8));
    let lifted = copy(&sigs, RulerRow::Signature, 2 * BAR, None).unwrap();
    let again = paste(&sigs, &lifted, 2 * BAR + 3 * 3360);
    assert_eq!(again.meters().len(), 3, "the same signature twice is kept as written");
}

/// The cursor walks bars, or beats on the tempo row; the signature row
/// pulls a beat back to its bar line.
#[test]
fn the_cursor_walks_the_rows_grid() {
    let map = set_signature(&plain(), BAR, sig(7, 8));
    let mut ruler = Ruler::default();
    ruler.open_at(BAR + 100, &map);
    assert_eq!(ruler.cursor, BAR);
    assert_eq!(ruler.next_cursor(&map, true), BAR + 3360);
    ruler.beats = true;
    assert_eq!(ruler.next_cursor(&map, true), BAR + 480, "a beat of 7/8 is an eighth");
    ruler.cursor = BAR + 480;
    ruler.change_row(true, &map);
    assert_eq!((ruler.row, ruler.cursor), (RulerRow::Signature, BAR));
    assert_eq!(ruler.next_cursor(&map, true), BAR + 3360, "signatures walk by bars");
    ruler.cursor = 0;
    assert_eq!(ruler.next_cursor(&map, false), 0, "never before the song");
}

/// A carried signature walks the bars behind it, so none is cut short.
#[test]
fn a_carried_signature_walks_the_bars_behind_it() {
    let map = set_signature(&plain(), 2 * BAR, sig(7, 8));
    let mut ruler = Ruler { open: true, row: RulerRow::Signature, cursor: 2 * BAR, held: true, ..Ruler::default() };
    assert_eq!(ruler.next_cursor(&map, true), 3 * BAR, "a bar of the 4/4 it leaves behind");
    ruler.held = false;
    assert_eq!(ruler.next_cursor(&map, true), 2 * BAR + 3360, "not carried, the cursor walks its own bars");
    let moved = move_point(&map, RulerRow::Signature, 2 * BAR, 3 * BAR).unwrap();
    assert_eq!(short_bar_words(&moved), None);
}

/// Deleting the change a ramp ramped to leaves no ramp behind: adding a
/// change after it later is a jump until `r` says otherwise.
#[test]
fn a_ramp_goes_with_the_change_it_ramped_to() {
    let map = set_tempo(&plain(), 4 * BAR, 18_000);
    let (ramped, _) = toggle_ramp(&map, 0).unwrap();
    let gone = delete(&ramped, RulerRow::Tempo, 4 * BAR).unwrap();
    assert!(!gone.tempos()[0].ramp, "the flag stayed on the last point");
    let again = set_tempo(&gone, 8 * BAR, 9_000);
    assert!(!again.tempos()[0].ramp, "the old ramp came back");
}
