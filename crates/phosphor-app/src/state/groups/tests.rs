use super::*;

/// Five instrument tracks, ids 0-4, then the buses.
fn nav() -> NavState {
    let mut tracks = Vec::new();
    for id in 0..5 {
        let mut t = TrackState::new(&format!("t{id}"), id, false, TrackKind::Instrument, vec![]);
        t.mixer_id = Some(id);
        tracks.push(t);
    }
    tracks.extend(crate::state::initial_tracks());
    NavState::new(tracks)
}

fn strip(id: usize) -> TrackState {
    let mut g = TrackState::new("group 1", 0, false, TrackKind::Group, vec![]);
    g.mixer_id = Some(id);
    g
}

#[test]
fn shift_j_selects_a_run_and_g_rows_go_under_the_group() {
    let mut nav = nav();
    nav.track_cursor = 1;
    nav.extend_track_selection(true);
    nav.extend_track_selection(true);
    assert_eq!(nav.track_selection(), (1, 3));
    assert!(nav.check_groupable((1, 3)).is_ok());
    nav.insert_group((1, 3), strip(9));
    assert!(nav.tracks[1].is_group());
    assert_eq!(nav.group_members(1), 2..5);
    assert!(nav.tracks[2..5].iter().all(|t| t.group == Some(9)));
    assert_eq!(nav.tracks[5].group, None);
    assert_eq!(nav.group_row(3), Some(1));
    assert_eq!(nav.track_anchor, None, "the selection outlived the grouping");
}

#[test]
fn the_selection_stops_at_what_cannot_be_grouped() {
    let mut nav = nav();
    nav.track_cursor = 4;
    nav.extend_track_selection(true);
    assert_eq!(nav.track_cursor, 4, "the selection walked onto a bus");
    nav.insert_group((0, 1), strip(9));
    assert_eq!(nav.check_groupable((0, 1)).unwrap_err(), "a group cannot hold a group \u{00b7} G ungroups it first");
    assert_eq!(nav.check_groupable((1, 2)).unwrap_err(), "already in a group \u{00b7} G takes it out");
}

#[test]
fn ungrouping_puts_the_rows_back_as_they_were() {
    let mut nav = nav();
    nav.insert_group((1, 2), strip(9));
    let (group, held) = nav.remove_group(1).expect("a group to remove");
    assert_eq!((group.mixer_id, held), (Some(9), 2));
    assert!(nav.tracks.iter().all(|t| t.group.is_none() && !t.is_group()));
    assert_eq!(nav.tracks[1].mixer_id, Some(1));
}

#[test]
fn folding_hides_the_rows_and_the_cursor_walks_past_them() {
    let mut nav = nav();
    nav.insert_group((1, 3), strip(9));
    nav.tracks[1].folded = true;
    // Rows: t0, group, (t1 t2 t3 folded), t4, buses.
    assert!(nav.is_folded_away(3) && !nav.is_folded_away(1) && !nav.is_folded_away(5));
    assert_eq!(nav.shown_rows(), vec![0, 1, 5, 6, 7]);
    assert_eq!(nav.next_shown(1), Some(5));
    assert_eq!(nav.prev_shown(5), Some(1));
    nav.tracks[1].folded = false;
    assert_eq!(nav.shown_rows(), vec![0, 1, 2, 3, 4]);
    assert!(nav.more_rows_below());
}

#[test]
fn solo_hears_the_family() {
    let mut nav = nav();
    nav.insert_group((1, 2), strip(9));
    nav.tracks[2].soloed = true;
    assert!(nav.heard_under_solo(1), "the group of a soloed track went quiet");
    assert!(!nav.heard_under_solo(3), "a sibling was kept");
    nav.tracks[2].soloed = false;
    nav.tracks[1].soloed = true;
    assert!(nav.heard_under_solo(2) && nav.heard_under_solo(3), "the group's tracks went quiet");
    assert!(!nav.heard_under_solo(0));
}

#[test]
fn group_names_count_up() {
    let mut nav = nav();
    assert_eq!(nav.next_group_name(), "group 1");
    nav.insert_group((0, 0), strip(9));
    assert_eq!(nav.next_group_name(), "group 2");
}
