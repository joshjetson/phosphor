//! Linked clips, below the keys: the spread, the room a stretch needs, the
//! census, a file's links checked on load, and the roads that make a copy
//! a clip of its own.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;

use super::*;
use crate::state::undo::UndoScope;

const BEAT: i64 = Transport::PPQ;
const BAR: i64 = 4 * BEAT;

/// Two instrument tracks, `Bass` and `Keys`, with nothing on them.
fn two_tracks() -> NavState {
    let mut nav = NavState::new(Vec::new());
    for (k, name) in ["Bass", "Keys"].into_iter().enumerate() {
        let mut track = TrackState::new(name, 0, false, phosphor_core::project::TrackKind::Instrument, vec![]);
        track.mixer_id = Some(k);
        nav.tracks.push(track);
    }
    nav
}

/// A take recorded on the track with mixer id `track_id`.
fn take(track_id: usize, start_tick: i64, length_ticks: i64, notes: Vec<NoteSnapshot>) -> phosphor_core::clip::ClipSnapshot {
    phosphor_core::clip::ClipSnapshot {
        track_id,
        clip_index: 0,
        start_tick,
        length_ticks,
        event_count: notes.len() * 2,
        notes,
        controls: Vec::new(),
        played: true,
    }
}

fn riff() -> Vec<NoteSnapshot> {
    vec![NoteSnapshot::new(60, 100, 0, BEAT), NoteSnapshot::new(64, 100, BAR, BEAT)]
}

/// One clip, a copy of it on the same track two bars on, and one on Keys
/// at bar 5: all in group `id`.
fn group_of_three(nav: &mut NavState) -> u32 {
    let id = nav.fresh_link_id();
    let linked = |start| Clip { link: Some(id), ..Clip::of_notes(start, 2 * BAR, riff()) };
    nav.tracks[0].clips = vec![linked(0), linked(2 * BAR)];
    nav.tracks[1].clips = vec![linked(4 * BAR)];
    for track in &mut nav.tracks {
        for (n, clip) in track.clips.iter_mut().enumerate() {
            clip.number = n + 1;
        }
    }
    id
}

#[test]
fn an_edit_spreads_to_every_copy_and_each_keeps_its_place() {
    let mut nav = two_tracks();
    group_of_three(&mut nav);
    nav.tracks[1].clips[0].notes.push(NoteSnapshot::new(67, 90, BEAT, BEAT));
    nav.tracks[1].clips[0].set_length(3 * BAR);
    let copies = nav.spread_link(1, 0);
    assert_eq!(copies, vec![(0, 0), (0, 1)]);
    for &(t, c) in &copies {
        let copy = &nav.tracks[t].clips[c];
        assert!(copy.same_content(&nav.tracks[1].clips[0]));
    }
    assert_eq!(nav.tracks[0].clips[1].start_tick, 2 * BAR, "a copy moved with the edit");
    assert_eq!(nav.tracks[0].clips[1].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), nav.tracks[1].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()));
}

#[test]
fn a_clip_of_its_own_spreads_nowhere_and_keeps_its_track_scope() {
    let mut nav = two_tracks();
    nav.tracks[0].clips = vec![Clip::of_notes(0, BAR, riff())];
    assert!(nav.spread_link(0, 0).is_empty());
    assert_eq!(nav.clip_edit_scope(0, 0), UndoScope::TrackClips { track_idx: 0 });
}

#[test]
fn copies_on_another_track_make_an_edit_song_wide() {
    let mut nav = two_tracks();
    group_of_three(&mut nav);
    assert_eq!(nav.clip_edit_scope(0, 0), UndoScope::Song);
    // Two copies on one track alone stay that track's.
    nav.tracks[1].clips.clear();
    assert_eq!(nav.clip_edit_scope(0, 0), UndoScope::TrackClips { track_idx: 0 });
}

#[test]
fn a_stretch_that_runs_any_copy_into_a_clip_names_where() {
    let mut nav = two_tracks();
    group_of_three(&mut nav);
    // The two Bass copies sit end to end: one beat longer, the first runs
    // into the second.
    let block = nav.link_room(0, 1, 0, 2 * BAR + BEAT).unwrap_err();
    assert_eq!(block.words("stretch"), "clip 2 on Bass in the way \u{b7} can't stretch");
    // With the second gone, the Keys copy at bar 5 runs into Keys' clip 2.
    nav.tracks[0].clips.truncate(1);
    nav.tracks[1].clips.push(Clip { number: 2, ..Clip::of_notes(6 * BAR + BEAT, BAR, riff()) });
    let block = nav.link_room(0, 0, 0, 2 * BAR + 2 * BEAT).unwrap_err();
    assert_eq!(block.words("stretch"), "clip 2 on Keys in the way \u{b7} can't stretch");
    assert_eq!(nav.link_room(0, 0, 0, 2 * BAR + BEAT), Ok(()), "room for a beat more");
    assert_eq!(nav.link_room(0, 0, 0, BAR), Ok(()), "a shrink never collides");
}

#[test]
fn a_trim_that_takes_a_copy_before_the_song_is_refused() {
    let mut nav = two_tracks();
    group_of_three(&mut nav);
    nav.tracks[0].clips.remove(1);
    let block = nav.link_room(1, 0, -BEAT, 2 * BAR + BEAT).unwrap_err();
    assert_eq!(block.words("trim"), "clip 1 on Bass hits bar 1 \u{b7} can't trim");
}

#[test]
fn a_copy_on_a_frozen_track_refuses_the_edit_naming_it() {
    let mut nav = two_tracks();
    group_of_three(&mut nav);
    nav.tracks[1].frozen = Some(crate::freeze::Frozen {
        path: "keys.wav".into(),
        pcm: None,
        map: std::sync::Arc::clone(&nav.tempo),
        chords: None,
        sounds_until: 0.0,
        keys: None,
        keys_changed: false,
    });
    assert_eq!(nav.frozen_copy(0, 0), Some("Keys"));
    assert_eq!(nav.link_room(0, 0, 0, 2 * BAR).unwrap_err(), LinkBlock::Frozen("Keys".into()));
    assert_eq!(LinkBlock::Frozen("Keys".into()).words("stretch"), "'Keys' is frozen \u{b7} F on it unfreezes it");
}

#[test]
fn a_group_of_one_is_a_clip_of_its_own() {
    let mut nav = two_tracks();
    let id = group_of_three(&mut nav);
    nav.tracks[0].clips.clear();
    let census = LinkCensus::of(&nav.tracks);
    assert_eq!(census.size(&nav.tracks[1].clips[0]), 1);
    assert_eq!(census.live(&nav.tracks[1].clips[0]), None);
    assert!(nav.link_copies(1, 0).is_empty());
    assert_eq!(nav.tracks[1].clips[0].link, Some(id), "nothing went round clearing it");
}

#[test]
fn ids_are_never_handed_out_twice() {
    let nav = two_tracks();
    let a = nav.fresh_link_id();
    let b = nav.fresh_link_id();
    assert_ne!(a, b);
}

#[test]
fn letters_go_past_z_without_repeating() {
    let names: Vec<String> = [1, 2, 26, 27, 28, 52, 53, 702, 703].into_iter().map(letters).collect();
    assert_eq!(names, ["A", "B", "Z", "AA", "AB", "AZ", "BA", "ZZ", "AAA"]);
}

#[test]
fn a_song_opens_with_its_groups_numbered_from_one_and_new_ids_past_them() {
    let mut nav = two_tracks();
    let late = |start| Clip { link: Some(900), ..Clip::of_notes(start, BAR, riff()) };
    let later = |start| Clip { link: Some(7), ..Clip::of_notes(start, BAR, Vec::new()) };
    nav.tracks[0].clips = vec![later(0), late(BAR)];
    nav.tracks[1].clips = vec![late(0), later(BAR)];
    verify(&mut nav.tracks);
    // In the order the song meets them: the group at Bass bar 1 is A.
    assert_eq!(nav.tracks[0].clips[0].link, Some(1));
    assert_eq!(nav.tracks[1].clips[1].link, Some(1));
    assert_eq!(nav.tracks[0].clips[1].link, Some(2));
    assert_eq!(nav.tracks[1].clips[0].link, Some(2));
    assert!(nav.fresh_link_id() > 2);
}

#[test]
fn a_long_track_name_is_cut_so_the_words_fit() {
    let block = LinkBlock::InTheWay { clip: 12, track: "Keyboards and more".into() };
    let words = block.words("stretch");
    assert!(words.chars().count() <= 44, "{words}");
    assert!(words.starts_with("clip 12 on Keyb") && words.contains('\u{2026}'), "{words}");
    assert_eq!(LinkBlock::InTheWay { clip: 2, track: "Keys".into() }.words("trim"), "clip 2 on Keys in the way \u{b7} can't trim");
}

#[test]
fn a_file_whose_copy_differs_loses_that_link_and_lone_ones_clear() {
    let mut nav = two_tracks();
    let id = group_of_three(&mut nav);
    // Hand-edited: Keys' copy has another note.
    nav.tracks[1].clips[0].notes[0].note = 61;
    verify(&mut nav.tracks);
    // The two left are the song's first group, so they read A.
    let _ = id;
    assert_eq!(nav.tracks[0].clips[0].link, Some(1));
    assert_eq!(nav.tracks[0].clips[1].link, Some(1));
    assert_eq!(nav.tracks[1].clips[0].link, None);
    // Now one of the two left differs: both are clips of their own.
    nav.tracks[0].clips[1].notes.clear();
    verify(&mut nav.tracks);
    assert!(nav.tracks.iter().flat_map(|t| &t.clips).all(|c| c.link.is_none()));
}

#[test]
fn the_brace_scissors_make_a_cut_copy_its_own() {
    let mut nav = two_tracks();
    let id = group_of_three(&mut nav);
    // Cut the first bar of the song: Bass clip 1 loses a note, the rest
    // are not reached.
    nav.remove_section(0, BAR);
    assert_eq!(nav.tracks[0].clips[0].link, None);
    assert_eq!(nav.tracks[0].clips[1].link, Some(id));
    assert_eq!(nav.tracks[1].clips[0].link, Some(id));
}

#[test]
fn a_print_unlinks_its_tracks_copies_only() {
    let mut nav = two_tracks();
    let id = group_of_three(&mut nav);
    assert_eq!(nav.unlink_track(0), 2);
    assert!(nav.tracks[0].clips.iter().all(|c| c.link.is_none()));
    assert_eq!(nav.tracks[1].clips[0].link, Some(id));
}

#[test]
fn an_overdub_inside_a_copy_lands_in_every_copy() {
    let mut nav = two_tracks();
    group_of_three(&mut nav);
    nav.land_take(take(1, 4 * BAR, 2 * BAR, vec![NoteSnapshot::new(72, 100, BEAT, BEAT)]));
    assert_eq!(nav.take_left_link, None, "an overdub inside says nothing");
    let take = nav.tracks[1].clips.last().unwrap().clone();
    assert!(take.notes.iter().any(|n| n.note == 72));
    assert!(take.link.is_some(), "the overdub left the group");
    for clip in &nav.tracks[0].clips {
        assert!(clip.same_content(&take), "a copy missed the overdub");
    }
    // One undo puts every copy back.
    assert!(nav.undo_stack.top_is_take());
}

#[test]
fn a_take_that_reaches_past_a_copy_makes_it_its_own() {
    let mut nav = two_tracks();
    let id = group_of_three(&mut nav);
    nav.land_take(take(1, 5 * BAR, 2 * BAR, vec![NoteSnapshot::new(72, 100, 0, BEAT)]));
    assert_eq!(nav.take_left_link.as_deref(), Some("clip 1 is its own now \u{b7} the take ran past it"));
    let take = nav.tracks[1].clips.last().unwrap();
    assert_eq!(take.link, None);
    assert_eq!(nav.tracks[0].clips[0].link, Some(id));
    assert!(!nav.tracks[0].clips[0].notes.iter().any(|n| n.note == 72));
}

#[test]
fn a_take_onto_a_copy_with_a_frozen_copy_says_which_track() {
    let mut nav = two_tracks();
    group_of_three(&mut nav);
    nav.tracks[0].name = "Keyboard".into();
    nav.tracks[0].frozen = Some(crate::freeze::Frozen {
        path: "bass.wav".into(),
        pcm: None,
        map: std::sync::Arc::clone(&nav.tempo),
        chords: None,
        sounds_until: 0.0,
        keys: None,
        keys_changed: false,
    });
    nav.land_take(take(1, 4 * BAR, BAR, vec![NoteSnapshot::new(72, 100, 0, BEAT)]));
    let words = nav.take_left_link.clone().unwrap();
    assert_eq!(words, "clip 1 is its own now \u{b7} 'Keyboard' is frozen");
    assert!(words.chars().count() <= 44);
    assert_eq!(nav.tracks[1].clips.last().unwrap().link, None);
}

#[test]
fn moving_a_section_with_j_or_k_keeps_links() {
    let mut nav = two_tracks();
    let id = group_of_three(&mut nav);
    // Sections at bars 1, 3 and 5: swap the first two.
    let map = (*nav.tempo).clone();
    let map = crate::state::arrange::name_section(&map, 0, "A");
    let map = crate::state::arrange::name_section(&map, 2 * BAR, "B");
    let map = crate::state::arrange::name_section(&map, 4 * BAR, "C");
    nav.tempo = std::sync::Arc::new(map);
    nav.tracks[0].clips[1].notes.push(NoteSnapshot::new(48, 100, 0, BEAT));
    nav.tracks[0].clips[1].link = None;
    let moved = nav.swap_sections(0, true).unwrap();
    let bass = &nav.tracks[0].clips;
    assert_eq!(bass.iter().map(|c| (c.start_tick, c.link)).collect::<Vec<_>>(), vec![(0, None), (2 * BAR, Some(id))]);
    assert!(moved.touched.contains(&0));
    assert!(bass[1].same_content(&nav.tracks[1].clips[0]));
}
