use phosphor_core::clip::NoteSnapshot;
use phosphor_core::project::TrackKind;

use super::*;

const BEAT: i64 = Transport::PPQ;
const BAR: i64 = 4 * BEAT;

fn nav(tracks: usize) -> NavState {
    let mut nav = NavState::new(Vec::new());
    for k in 0..tracks {
        let mut track = TrackState::new("t", 0, false, TrackKind::Instrument, Vec::new());
        track.mixer_id = Some(k);
        track.handle = Some(std::sync::Arc::new(phosphor_core::project::TrackHandle::new(k, TrackKind::Instrument)));
        nav.tracks.push(track);
    }
    nav
}

/// A clip of one note on every beat, `bars` long from `start`.
fn clip(start: i64, bars: i64) -> Clip {
    let notes = (0..bars * 4).map(|b| NoteSnapshot::new(60, 100, b * BEAT, BEAT / 2)).collect();
    Clip::of_notes(start, bars * BAR, notes)
}

fn spans(nav: &NavState, track: usize) -> Vec<(i64, i64)> {
    nav.tracks[track].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect()
}

fn lay(nav: &mut NavState, track: usize, clips: Vec<Clip>) {
    nav.tracks[track].clips = clips;
    nav.order_track_clips(track);
}

#[test]
fn a_landing_cuts_away_what_it_covers_and_nothing_else() {
    // Over the tail of one clip, the whole of the next, the head of a third.
    let mut nav = nav(1);
    lay(&mut nav, 0, vec![clip(0, 2), clip(3 * BAR, 1), clip(5 * BAR, 2)]);
    let landing = Landing { track: 0, clip: clip(BAR, 5) };
    assert_eq!(nav.landing_refusal(&[], std::slice::from_ref(&landing)), None);
    let cover = nav.landing_cover(&[], std::slice::from_ref(&landing));
    assert_eq!(cover, Cover { cut: 2, gone: 1, first: Some(1) });
    assert_eq!(cover.words(), " \u{b7} cuts 3 clips");
    let at = nav.land(&[], vec![landing]);
    assert_eq!(spans(&nav, 0), vec![(0, BAR), (BAR, 5 * BAR), (6 * BAR, BAR)]);
    assert_eq!(at, vec![(0, 1)]);
    // The head of the third keeps its place in time: its second bar's
    // notes are its first now.
    let third = &nav.tracks[0].clips[2];
    assert_eq!(third.notes.len(), 4);
    assert_eq!(third.notes[0].start_tick, 0);
    assert_eq!(nav.tracks[0].clips.iter().map(|c| c.number).collect::<Vec<_>>(), vec![1, 2, 3]);
}

#[test]
fn a_landing_in_the_middle_of_a_clip_keeps_both_outer_parts() {
    let mut nav = nav(1);
    lay(&mut nav, 0, vec![clip(0, 4)]);
    let landing = Landing { track: 0, clip: Clip::of_notes(BAR, BAR, Vec::new()) };
    assert_eq!(nav.landing_cover(&[], std::slice::from_ref(&landing)).words(), " \u{b7} cuts clip 1");
    nav.land(&[], vec![landing]);
    assert_eq!(spans(&nav, 0), vec![(0, BAR), (BAR, BAR), (2 * BAR, 2 * BAR)]);
    let after = &nav.tracks[0].clips[2];
    assert_eq!(after.notes.first().map(|n| n.start_tick), Some(0));
    assert_eq!(after.notes.len(), 8);
}

#[test]
fn a_moved_clip_passes_its_neighbour_and_only_its_landing_is_checked() {
    let mut nav = nav(1);
    lay(&mut nav, 0, vec![clip(0, 1), clip(2 * BAR, 1)]);
    let mut moved = nav.tracks[0].clips[0].clone();
    moved.start_tick = 4 * BAR;
    let landing = Landing { track: 0, clip: moved };
    assert_eq!(nav.landing_cover(&[(0, 0)], std::slice::from_ref(&landing)), Cover::default());
    let at = nav.land(&[(0, 0)], vec![landing]);
    assert_eq!(spans(&nav, 0), vec![(2 * BAR, BAR), (4 * BAR, BAR)]);
    assert_eq!(at, vec![(0, 1)]);
    // Back onto where it was lifted from: it covers nothing of its own.
    let mut home = nav.tracks[0].clips[1].clone();
    home.start_tick = 2 * BAR;
    let landing = Landing { track: 0, clip: home };
    assert_eq!(nav.landing_cover(&[(0, 1)], std::slice::from_ref(&landing)).words(), " \u{b7} replaces clip 1");
}

#[test]
fn a_sliver_is_never_left_behind() {
    let mut nav = nav(1);
    lay(&mut nav, 0, vec![clip(0, 1)]);
    let landing = Landing { track: 0, clip: Clip::of_notes(SLIVER / 2, BAR - SLIVER, Vec::new()) };
    assert_eq!(nav.landing_cover(&[], std::slice::from_ref(&landing)).words(), " \u{b7} replaces clip 1", "a clip cut to slivers is not said to go");
    nav.land(&[], vec![landing]);
    assert_eq!(spans(&nav, 0), vec![(SLIVER / 2, BAR - SLIVER)], "a piece shorter than a 16th was kept");
}

#[test]
fn a_linked_copy_in_the_way_refuses_the_landing() {
    let mut nav = nav(1);
    let linked = |start| Clip { link: Some(7), ..clip(start, 1) };
    lay(&mut nav, 0, vec![linked(0), linked(2 * BAR)]);
    let landing = Landing { track: 0, clip: clip(BAR / 2, 1) };
    let words = nav.landing_refusal(&[], &[landing]).unwrap();
    assert_eq!(words, "linked clip 1 is in the way \u{b7} c unlinks it");
    assert!(words.chars().count() <= 60);
    // Lifted, a linked clip moves over its own old place.
    let mut moved = nav.tracks[0].clips[0].clone();
    moved.start_tick = BAR / 2;
    assert_eq!(nav.landing_refusal(&[(0, 0)], &[Landing { track: 0, clip: moved }]), None);
}

#[test]
fn a_looped_clip_cut_short_keeps_its_loop_and_one_cut_behind_is_unrolled() {
    let mut nav = nav(1);
    let looped = Clip { loop_ticks: Some(BAR), ..Clip::of_notes(0, 4 * BAR, vec![NoteSnapshot::new(60, 100, 0, BEAT)]) };
    lay(&mut nav, 0, vec![looped]);
    nav.land(&[], vec![Landing { track: 0, clip: Clip::of_notes(2 * BAR, BAR, Vec::new()) }]);
    let clips = &nav.tracks[0].clips;
    assert_eq!(spans(&nav, 0), vec![(0, 2 * BAR), (2 * BAR, BAR), (3 * BAR, BAR)]);
    assert_eq!(clips[0].loop_ticks, Some(BAR), "the part before lost its loop");
    assert_eq!(clips[2].loop_ticks, None);
    assert_eq!(clips[2].notes.len(), 1, "the part after lost the repeat it plays");
}

#[test]
fn a_recording_cut_plays_on_from_further_in() {
    let mut nav = nav(1);
    nav.tracks[0].kind = TrackKind::Audio;
    let take = crate::state::AudioTake { path: "a.wav".into(), pcm: None, skip: 0 };
    lay(&mut nav, 0, vec![Clip::of_audio(0, 2 * BAR, crate::state::AudioClip::of_take(take))]);
    let landing = Landing { track: 0, clip: Clip::of_audio(0, BAR, nav.tracks[0].clips[0].audio.clone().unwrap()) };
    nav.land(&[], vec![landing]);
    let after = &nav.tracks[0].clips[1];
    assert_eq!((after.start_tick, after.length_ticks), (BAR, BAR));
    assert!(after.audio.as_ref().unwrap().trim > 0, "the recording's part after starts from its beginning");
}

#[test]
fn a_landing_on_the_wrong_kind_of_track_says_why() {
    let mut nav = nav(1);
    nav.tracks[0].kind = TrackKind::Audio;
    let words = nav.landing_refusal(&[], &[Landing { track: 0, clip: clip(0, 1) }]);
    assert_eq!(words.as_deref(), Some("notes go on instrument tracks \u{b7} this one plays recordings"));
}
