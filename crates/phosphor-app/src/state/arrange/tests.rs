use super::*;
use crate::state::{Clip, TrackState};
use crate::timeline::{arranged_end, TICKS_PER_BAR};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::tempo_map::Signature;

const BAR: i64 = TICKS_PER_BAR;

fn nav_with_tracks(n: usize) -> NavState {
    let mut nav = NavState::new(Vec::new());
    for k in 0..n {
        let mut track = TrackState::new("t", 0, false, phosphor_core::project::TrackKind::Instrument, vec![]);
        track.mixer_id = Some(k);
        nav.tracks.push(track);
    }
    nav
}

fn note(pitch: u8, start_tick: i64) -> NoteSnapshot {
    NoteSnapshot::new(pitch, 100, start_tick, 240)
}

fn clip(start: i64, len: i64, notes: Vec<NoteSnapshot>) -> Clip {
    Clip::of_notes(start, len, notes)
}

/// Every note on a track, as (absolute tick, pitch), in order.
fn notes_of(nav: &NavState, track: usize) -> Vec<(i64, u8)> {
    let mut out: Vec<(i64, u8)> = nav.tracks[track]
        .clips
        .iter()
        .flat_map(|c| c.notes.iter().map(move |n| (c.start_tick + n.start_tick, n.note)))
        .collect();
    out.sort_unstable();
    out
}

fn sections(map: &TempoMap) -> Vec<(i64, String)> {
    map.sections().iter().map(|p| (p.tick, p.name.to_string())).collect()
}

/// intro: bars 1-2 (two notes, 90 bpm), verse: bars 3-6 (one note a bar,
/// 120 bpm from its start), the song's end at bar 7.
fn song() -> NavState {
    let mut nav = nav_with_tracks(1);
    nav.tracks[0].clips.push(clip(0, 2 * BAR, vec![note(36, 0), note(38, BAR)]));
    nav.tracks[0].clips.push(clip(2 * BAR, 4 * BAR, (0..4).map(|b| note(60 + b as u8, b * BAR)).collect()));
    let map = TempoMap::new(
        vec![TempoPoint { tick: 0, centibpm: 9_000, ramp: false }, TempoPoint { tick: 2 * BAR, centibpm: 12_000, ramp: false }],
        Vec::new(),
    );
    let map = name_section(&name_section(&map, 0, "intro"), 2 * BAR, "verse");
    nav.tempo = Arc::new(map);
    nav
}

/// J on the intro: the verse comes first with its tempo, the intro after
/// it with its own — and every note goes with its section.
#[test]
fn a_section_swaps_with_its_neighbour_music_tempo_and_all() {
    let mut nav = song();
    let moved = nav.swap_sections(0, true).expect("the intro moves");
    assert_eq!(moved.at, 4 * BAR, "the intro now starts after the four-bar verse");
    assert_eq!(sections(&moved.map), vec![(0, "verse".into()), (4 * BAR, "intro".into())]);
    assert_eq!(moved.map.centibpm_at(0), 12_000, "the verse kept its tempo");
    assert_eq!(moved.map.centibpm_at(4 * BAR), 9_000, "the intro kept its own");
    assert_eq!(moved.map.tempos().len(), 2, "no point was left that says nothing");
    assert_eq!(
        notes_of(&nav, 0),
        vec![(0, 60), (BAR, 61), (2 * BAR, 62), (3 * BAR, 63), (4 * BAR, 36), (5 * BAR, 38)]
    );
    assert_eq!(moved.touched, vec![0]);
}

/// After a swap the clips are numbered along the lane again — clip 1 the
/// first on the timeline — so the labels on them read in order. The music
/// moved right before, but the labels read 2, 3, 3 here.
#[test]
fn a_swap_numbers_the_clips_in_time_order() {
    let mut nav = song();
    nav.tracks[0].clips.push(clip(6 * BAR, 2 * BAR, vec![note(48, 0)]));
    nav.tempo = Arc::new(name_section(&nav.tempo, 6 * BAR, "chorus"));
    nav.swap_sections(0, true).unwrap();
    let clips = &nav.tracks[0].clips;
    assert!(clips.windows(2).all(|w| w[0].start_tick < w[1].start_tick), "the clips are not in time order");
    let numbers: Vec<usize> = clips.iter().map(|c| c.number).collect();
    assert_eq!(numbers, (1..=clips.len()).collect::<Vec<_>>(), "the labels do not read along the lane");
}

/// K is J's mirror, and swapping back is the song it was.
#[test]
fn swapping_back_restores_the_song() {
    let mut nav = song();
    let original_notes = notes_of(&nav, 0);
    let original_map = Arc::clone(&nav.tempo);
    let moved = nav.swap_sections(0, true).unwrap();
    nav.tempo = Arc::new(moved.map);
    let back = nav.swap_sections(1, false).unwrap();
    assert_eq!(back.at, 0);
    assert_eq!(back.map, *original_map, "tempo and sections came back as they were");
    assert_eq!(notes_of(&nav, 0), original_notes);
}

/// Signatures travel with their section, and the music after the moved
/// pair keeps the signature it had.
#[test]
fn signatures_travel_and_the_rest_of_the_song_keeps_its_own() {
    let mut nav = nav_with_tracks(1);
    let seven = Signature::new(7, 8).unwrap();
    // A: bars 1-2 in 4/4. B: bar 3 on in 7/8, two bars. After: 4/4 again.
    let b = 2 * BAR;
    let after = b + 2 * seven.bar_ticks();
    let map = TempoMap::new(
        vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }],
        vec![MeterPoint { tick: 0, sig: Signature::COMMON }, MeterPoint { tick: b, sig: seven }, MeterPoint {
            tick: after,
            sig: Signature::COMMON,
        }],
    );
    let map = name_section(&name_section(&name_section(&map, 0, "a"), b, "b"), after, "c");
    nav.tempo = Arc::new(map);
    let moved = nav.swap_sections(0, true).unwrap();
    let m = &moved.map;
    assert_eq!(m.signature_at(0), seven, "b's 7/8 came with it");
    assert_eq!(m.signature_at(2 * seven.bar_ticks()), Signature::COMMON, "a is in 4/4 again");
    assert_eq!(m.signature_at(after), Signature::COMMON, "c is untouched");
    assert!(m.is_bar_line(2 * seven.bar_ticks()), "a starts on a bar line");
    assert_eq!(sections(m)[2], (after, "c".into()));
}

/// No neighbour, no music after the last boundary: refused in words.
#[test]
fn a_swap_that_cannot_happen_says_why() {
    let mut nav = song();
    assert!(nav.swap_sections(1, true).unwrap_err().starts_with("this is the last section"));
    assert!(nav.swap_sections(0, false).unwrap_err().starts_with("this is the first section"));
    // A third section past the music: no length to move.
    nav.tempo = Arc::new(name_section(&nav.tempo, 8 * BAR, "outro"));
    assert!(nav.swap_sections(1, true).unwrap_err().starts_with("the last section is empty"));
}

/// A clip that spanned both sections is split between them by the move,
/// and no emptied clip is left behind.
#[test]
fn a_clip_across_the_boundary_is_carried_in_two() {
    let mut nav = nav_with_tracks(1);
    nav.tracks[0].clips.push(clip(0, 4 * BAR, (0..4).map(|b| note(60 + b as u8, b * BAR)).collect()));
    let map = name_section(&name_section(&TempoMap::default(), 0, "a"), BAR, "b");
    nav.tempo = Arc::new(map.clone().with_sections(map.sections().to_vec(), Some(4 * BAR)));
    nav.swap_sections(0, true).unwrap();
    assert_eq!(notes_of(&nav, 0), vec![(0, 61), (BAR, 62), (2 * BAR, 63), (3 * BAR, 60)]);
    assert!(nav.tracks[0].clips.iter().all(|c| !c.notes.is_empty()), "an empty clip was left");
}

/// y then p: the chorus stamped at bar 9 replaces what was there, takes
/// its tempo along, and the section it landed in carries on after it.
#[test]
fn a_stamped_section_replaces_its_bars_and_the_song_carries_on() {
    let mut nav = song();
    // The verse runs on to bar 12.
    nav.tracks[0].clips.push(clip(6 * BAR, 6 * BAR, vec![note(70, 0), note(71, 4 * BAR)]));
    let copy = nav.copy_section(0).expect("the intro copies");
    assert_eq!(copy.len, 2 * BAR);
    assert!(nav.stamp_replaces(&copy, 6 * BAR), "there is music at bar 7");
    let stamped = nav.stamp_section(&copy, 6 * BAR);
    let m = &stamped.map;
    assert_eq!(sections(m), vec![(0, "intro".into()), (2 * BAR, "verse".into()), (6 * BAR, "intro".into()), (
        8 * BAR,
        "verse".into()
    )]);
    assert_eq!(m.centibpm_at(6 * BAR), 9_000, "the intro's tempo came with it");
    assert_eq!(m.centibpm_at(8 * BAR), 12_000, "the verse after it keeps its tempo");
    let notes = notes_of(&nav, 0);
    assert!(notes.contains(&(6 * BAR, 36)) && notes.contains(&(7 * BAR, 38)));
    assert!(!notes.contains(&(6 * BAR, 70)), "the stamp did not replace the bars it landed on");
    assert!(notes.contains(&(10 * BAR, 71)), "music past the stamp went");
}

/// The end mark: set, taken away, and what everything asks for the
/// length of the song.
#[test]
fn the_end_mark_is_the_songs_end() {
    let nav = song();
    assert_eq!(arranged_end(&nav.tracks, &nav.tempo), Some(6 * BAR), "the music's end with no mark");
    let (map, set) = toggle_end(&nav.tempo, 4 * BAR);
    assert!(set);
    assert_eq!(arranged_end(&nav.tracks, &map), Some(4 * BAR));
    assert_eq!(map.section_at(5 * BAR), None, "past the end is no section");
    let (map, set) = toggle_end(&map, 4 * BAR);
    assert!(!set);
    assert_eq!(map.end(), None);
}

/// Names offered in the order songs meet them; the top bar counts
/// repeats.
#[test]
fn names_are_offered_in_order_and_repeats_are_counted() {
    let mut map = TempoMap::default();
    let mut offered = Vec::new();
    for bar in 0..7 {
        let name = default_name(&map);
        map = name_section(&map, bar * BAR, &name);
        offered.push(name);
    }
    assert_eq!(offered, ["intro", "verse", "chorus", "bridge", "outro", "section 6", "section 7"]);
    let map = name_section(&name_section(&map, 7 * BAR, "verse"), 8 * BAR, "chorus");
    assert_eq!(section_label(&map, 1), "verse 1");
    assert_eq!(section_label(&map, 7), "verse 2");
    assert_eq!(section_label(&map, 0), "intro");
    assert_eq!(span_words(&map, "verse", (2 * BAR, 6 * BAR)), "verse (bars 3-6)");
}

/// A tempo edit on the ruler keeps the sections; a section edit keeps the
/// tempo.
#[test]
fn ruler_edits_keep_each_others_points() {
    let map = name_section(&TempoMap::default(), 4 * BAR, "chorus");
    let map = crate::state::ruler::set_tempo(&map, 8 * BAR, 14_000);
    let (map, _) = crate::state::ruler::nudge(&map, 0, 100);
    let map = crate::state::ruler::set_signature(&map, 2 * BAR, Signature::new(3, 4).unwrap());
    assert_eq!(sections(&map), vec![(4 * BAR, "chorus".into())]);
    let map = crate::state::ruler::delete(&map, crate::state::ruler::RulerRow::Section, 4 * BAR).unwrap();
    assert!(map.sections().is_empty());
    assert_eq!(map.tempos().len(), 2);
}

/// A recording goes with its section, cut at the boundary like the loop
/// brace's scissors cut it: after a swap the second bar's audio plays
/// first and the first bar's after it, with nothing lost or doubled.
#[test]
fn a_section_moves_with_its_recordings() {
    use crate::state::{AudioClip, AudioTake};
    let take = AudioTake {
        path: "t.wav".into(),
        pcm: Some(Arc::new(phosphor_plugin::sample::SamplePcm {
            data: vec![0.1; 400_000],
            channels: 1,
            sample_rate: 48_000.0,
        })),
        skip: 0,
    };
    let mut nav = NavState::new(Vec::new());
    let mut vox = TrackState::new("vox", 0, true, phosphor_core::project::TrackKind::Audio, vec![]);
    vox.mixer_id = Some(0);
    vox.clips.push(Clip::of_audio(0, BAR * 2, AudioClip::of_take(take)));
    nav.tracks.push(vox);
    let map = name_section(&name_section(&TempoMap::default(), 0, "a"), BAR, "b");
    nav.tempo = Arc::new(map.clone().with_sections(map.sections().to_vec(), Some(2 * BAR)));

    nav.swap_sections(0, true).expect("the swap");
    let pieces: Vec<(i64, i64, i64)> = nav.tracks[0]
        .clips
        .iter()
        .map(|c| (c.start_tick, c.length_ticks, c.audio.as_ref().unwrap().engine().unwrap().source_start))
        .collect();
    // A bar at 120 is two seconds: 96 000 frames.
    assert_eq!(pieces, vec![(0, BAR, 96_000), (BAR, BAR, 0)]);

    // And a copy carries the recording too.
    let copy = nav.copy_section(1).unwrap();
    assert_eq!(copy.music.recording_count(), 1);
}

/// The chord track goes with the sections: J on the intro puts the verse's
/// chords first and the intro's after them, and a stamped copy brings its
/// chords along — the song after it keeps what it had.
#[test]
fn a_moved_or_stamped_section_takes_its_chords() {
    use crate::chords::{parse, ChordPoint, ChordTrack};
    let chord = |tick: i64, name: &str| ChordPoint { tick, chord: parse(name).unwrap() };
    let names = |nav: &NavState| -> Vec<(i64, String)> {
        nav.chords.points().iter().map(|p| (p.tick, p.name())).collect()
    };
    let mut nav = song();
    // intro: Am for its two bars; verse: F then G, two bars each.
    nav.chords = ChordTrack::new(vec![chord(0, "Am"), chord(2 * BAR, "F"), chord(4 * BAR, "G")]);

    let moved = nav.swap_sections(0, true).unwrap();
    nav.tempo = Arc::new(moved.map);
    assert_eq!(nav.chords.chord_at(0).unwrap().name(), "F", "the verse did not bring its chords first");
    assert_eq!(nav.chords.chord_at(2 * BAR).unwrap().name(), "G");
    assert_eq!(nav.chords.chord_at(4 * BAR).unwrap().name(), "Am", "the intro's chord did not follow it");

    // Copy the intro (now bars 5-6) and stamp it at bar 9: its Am goes
    // down there, and nothing before bar 9 changes.
    let before = names(&nav);
    let copy = nav.copy_section(1).unwrap();
    let stamped = nav.stamp_section(&copy, 8 * BAR);
    nav.tempo = Arc::new(stamped.map);
    assert_eq!(nav.chords.chord_at(8 * BAR).unwrap().name(), "Am");
    let kept: Vec<(i64, String)> = names(&nav).into_iter().filter(|(t, _)| *t < 8 * BAR).collect();
    assert_eq!(kept, before.into_iter().filter(|(t, _)| *t < 8 * BAR).collect::<Vec<_>>());
}

/// A whole section is a musical unit, not a slice of time: a note ringing
/// from the intro into the verse travels whole when the two swap and when
/// the intro is copied — only the loop brace cuts at its edges.
#[test]
fn a_note_across_a_section_boundary_travels_whole() {
    let mut nav = song();
    nav.tracks[0].clips[0].notes[1].duration_ticks = 2 * BAR;
    let len = |nav: &NavState, pitch: u8| {
        nav.tracks[0].clips.iter().flat_map(|c| c.notes.iter()).find(|n| n.note == pitch).map(|n| n.duration_ticks)
    };
    let copy = nav.copy_section(0).expect("the intro copies");
    let rung = copy.music.tracks[0].notes.iter().find(|n| n.note == 38).map(|n| n.duration_ticks);
    assert_eq!(rung, Some(2 * BAR), "the copy cut the note at the section's end");
    nav.swap_sections(0, true).expect("the intro moves");
    assert_eq!(len(&nav, 38), Some(2 * BAR), "the swap cut the note at the boundary");
}
