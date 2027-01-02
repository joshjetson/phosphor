//! Joining clips of notes, below the keys: what plays, the gaps, loops,
//! grooves, links, patterns, hidden notes, and the refusals.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::groove::Groove;
use phosphor_core::transport::Transport;

use super::*;
use crate::state::TrackState;

const BEAT: i64 = Transport::PPQ;
const BAR: i64 = 4 * BEAT;

/// Two instrument tracks and an audio track, with nothing on them.
fn tracks() -> NavState {
    let mut nav = NavState::new(Vec::new());
    let kinds = [phosphor_core::project::TrackKind::Instrument, phosphor_core::project::TrackKind::Instrument, phosphor_core::project::TrackKind::Audio];
    for (k, kind) in kinds.into_iter().enumerate() {
        let mut track = TrackState::new("t", 0, false, kind, vec![]);
        track.mixer_id = Some(k);
        nav.tracks.push(track);
    }
    nav
}

fn lay(nav: &mut NavState, track: usize, clips: Vec<Clip>) {
    nav.tracks[track].clips = clips;
    nav.tracks[track].order_clips();
}

/// Every note-on a track's clips play, in song ticks: what is heard.
fn strikes(clips: &[Clip], map: &phosphor_core::tempo_map::TempoMap) -> Vec<(i64, u8, u8)> {
    let mut out: Vec<(i64, u8, u8)> = clips
        .iter()
        .flat_map(|c| c.events_for_audio(map).into_iter().filter(|e| e.status & 0xF0 == 0x90 && e.data2 > 0).map(move |e| (c.start_tick + e.tick, e.data1, e.data2)))
        .collect();
    out.sort_unstable();
    out
}

/// Each note's end, in song ticks, as the engine ends it.
fn ends(clips: &[Clip], map: &phosphor_core::tempo_map::TempoMap) -> Vec<(u8, i64)> {
    let mut out: Vec<(u8, i64)> = clips
        .iter()
        .flat_map(|c| c.events_for_audio(map).into_iter().filter(|e| e.status & 0xF0 == 0x80 || (e.status & 0xF0 == 0x90 && e.data2 == 0)).map(move |e| (e.data1, c.start_tick + e.tick)))
        .collect();
    out.sort_unstable();
    out
}

/// Two clips a bar apart with a bar of silence between: one clip from the
/// first's start to the second's end, every note where it was, the gap
/// left silent, a note that rang past its clip's end cut there as it was.
#[test]
fn two_clips_with_a_gap_join_into_one_that_plays_the_same() {
    let mut nav = tracks();
    let a = Clip::of_notes(0, BAR, vec![NoteSnapshot::new(36, 100, 0, BEAT), NoteSnapshot::new(38, 90, 3 * BEAT, BEAT)]);
    let b = Clip::of_notes(2 * BAR, BAR, vec![NoteSnapshot::new(42, 80, BEAT / 2, BEAT / 4)]);
    lay(&mut nav, 0, vec![a, b]);
    let before = nav.tracks[0].clips.clone();
    let plan = nav.join_plan(&[(0, 0), (0, 1)]).unwrap();
    assert_eq!(plan, JoinPlan { track: 0, clips: vec![0, 1], kind: JoinKind::Notes });
    let at = nav.join_note_clips(0, &plan.clips).unwrap();
    let clips = &nav.tracks[0].clips;
    assert_eq!(clips.len(), 1);
    assert_eq!((at, clips[0].start_tick, clips[0].length_ticks, clips[0].number), (0, 0, 3 * BAR, 1));
    assert_eq!(strikes(clips, &nav.tempo), strikes(&before, &nav.tempo));
    // A note that ended on its clip's end is ended there still — a tick
    // later than the clip's own last-tick off, never rung on.
    for ((pitch, was), (p, now)) in ends(&before, &nav.tempo).into_iter().zip(ends(clips, &nav.tempo)) {
        assert_eq!(pitch, p);
        assert!((now - was).abs() <= 1, "note {pitch} ends at {now}, was {was}");
    }
}

/// A looped clip is laid out as it played; a groove they all share stays,
/// the notes as drawn; grooves that differ are written in as heard.
#[test]
fn loops_are_laid_out_and_a_shared_groove_stays() {
    let swing = Groove { swing: 66, step: BEAT / 4, push_ms: 0 };
    let hats = || (0..4).map(|i| NoteSnapshot::new(42, 100, i * BEAT / 4, BEAT / 8)).collect::<Vec<_>>();
    let looped = Clip { loop_ticks: Some(BEAT), groove: Some(swing), ..Clip::of_notes(0, BAR, hats()) };
    let plain = Clip { groove: Some(swing), ..Clip::of_notes(BAR, BEAT, hats()) };
    let mut nav = tracks();
    lay(&mut nav, 0, vec![looped.clone(), plain.clone()]);
    let heard = strikes(&nav.tracks[0].clips, &nav.tempo);
    nav.join_note_clips(0, &[0, 1]).unwrap();
    let joined = &nav.tracks[0].clips[0];
    assert_eq!(joined.loop_ticks, None);
    assert_eq!(joined.groove, Some(swing), "the groove they shared went");
    assert_eq!(joined.notes.len(), 20, "the loop's repeats were not laid out");
    assert_eq!(strikes(&nav.tracks[0].clips, &nav.tempo), heard);

    let mut nav = tracks();
    lay(&mut nav, 0, vec![looped, Clip { groove: None, ..plain }]);
    let heard = strikes(&nav.tracks[0].clips, &nav.tempo);
    nav.join_note_clips(0, &[0, 1]).unwrap();
    assert_eq!(nav.tracks[0].clips[0].groove, None);
    assert_eq!(strikes(&nav.tracks[0].clips, &nav.tempo), heard, "the swing was lost in the join");
}

/// A linked copy joined leaves its group, the other copies linked still;
/// a pattern clip's notes stay as notes.
#[test]
fn a_linked_copy_leaves_its_group_and_a_pattern_prints() {
    let mut nav = tracks();
    let id = nav.fresh_link_id();
    let riff = vec![NoteSnapshot::new(60, 100, 0, BEAT)];
    let linked = |start| Clip { link: Some(id), ..Clip::of_notes(start, BAR, riff.clone()) };
    let pattern = Clip { pattern: Some(crate::pattern_clip::PatternSource::of("x...", &riff)), ..Clip::of_notes(BAR, BAR, riff.clone()) };
    lay(&mut nav, 0, vec![linked(0), pattern, linked(4 * BAR)]);
    nav.join_note_clips(0, &[0, 1]).unwrap();
    let clips = &nav.tracks[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!((clips[0].link, clips[0].pattern.is_none()), (None, true));
    assert_eq!(clips[1].link, Some(id), "the copy elsewhere lost its link");
}

/// Notes a trim hid inside the new span were never heard and stay gone; a
/// trimmed front and a shortened end keep what they hid for the edge to
/// give back.
#[test]
fn hidden_notes_inside_stay_out_and_the_outer_ones_are_kept() {
    let mut a = Clip::of_notes(BAR, 2 * BAR, vec![NoteSnapshot::new(60, 100, 0, BEAT), NoteSnapshot::new(61, 100, -BEAT, BEAT), NoteSnapshot::new(62, 100, BAR + BEAT, BEAT)]);
    a.resplit(BAR);
    a.length_ticks = BAR;
    let mut b = Clip::of_notes(3 * BAR, 2 * BAR, vec![NoteSnapshot::new(64, 100, 0, BEAT), NoteSnapshot::new(65, 100, BAR + BEAT, BEAT)]);
    b.resplit(BAR);
    b.length_ticks = BAR;
    let mut nav = tracks();
    lay(&mut nav, 0, vec![a, b]);
    nav.join_note_clips(0, &[0, 1]).unwrap();
    let joined = &nav.tracks[0].clips[0];
    let mut hidden: Vec<(u8, i64)> = joined.hidden_notes.iter().map(|n| (n.note, n.start_tick)).collect();
    hidden.sort_unstable();
    assert_eq!(hidden, vec![(61, -BEAT), (65, 3 * BAR + BEAT)], "62 hid in what is now the gap");
    let shown: Vec<u8> = joined.notes.iter().map(|n| n.note).collect();
    assert_eq!(shown, vec![60, 64]);
}

/// The refusals, each in words.
#[test]
fn a_join_is_refused_in_words() {
    let mut nav = tracks();
    let c = |start| Clip::of_notes(start, BAR, vec![NoteSnapshot::new(60, 100, 0, BEAT)]);
    lay(&mut nav, 0, vec![c(0), c(BAR), c(2 * BAR)]);
    lay(&mut nav, 1, vec![c(0)]);
    nav.tracks[2].clips = vec![Clip::of_audio(0, BAR, crate::state::AudioClip::of_take(crate::state::AudioTake { path: "a.wav".into(), pcm: None, skip: 0 }))];
    assert_eq!(nav.join_plan(&[(0, 0)]).unwrap_err(), PICK_TWO);
    assert_eq!(nav.join_plan(&[]).unwrap_err(), PICK_TWO);
    assert!(nav.join_plan(&[(0, 0), (1, 0)]).unwrap_err().starts_with("join works on one track"));
    assert_eq!(nav.join_plan(&[(0, 0), (0, 2)]).unwrap_err(), "clip 2 sits between them \u{00b7} select it too (L) or move it");
    assert_eq!(nav.join_plan(&[(0, 2), (0, 1), (0, 0)]).unwrap().clips, vec![0, 1, 2], "picked in any order");
    // A recording beside notes, on one track.
    let recording = Clip { start_tick: 3 * BAR, ..nav.tracks[2].clips[0].clone() };
    nav.tracks[0].clips.push(recording);
    assert!(nav.join_plan(&[(0, 2), (0, 3)]).unwrap_err().starts_with("notes and recordings don't join"));
    let audio = nav.tracks[2].clips[0].clone();
    nav.tracks[2].clips.push(Clip { start_tick: BAR, ..audio.clone() });
    assert_eq!(nav.join_plan(&[(2, 0), (2, 1)]).unwrap().kind, JoinKind::Audio);

    // A crossfade with a clip left out of the join: refused; one inside
    // it is printed with the rest.
    let mut crossing = Clip { start_tick: 2 * BAR, ..audio };
    let fades = &mut crossing.audio.as_mut().unwrap().fades;
    fades.cross = true;
    fades.fade_in = phosphor_core::fade::Fade { ticks: BEAT, shape: phosphor_core::fade::FadeShape::EqualPower };
    nav.tracks[2].clips.push(crossing);
    nav.tracks[2].order_clips();
    assert_eq!(
        nav.join_plan(&[(2, 0), (2, 1)]).unwrap_err(),
        "clip 2 crossfades with clip 3 \u{00b7} select it too, or take the crossfade off (f)"
    );
    assert!(nav.join_plan(&[(2, 1), (2, 2)]).is_ok(), "the crossfade is inside the join");
    assert!(nav.join_plan(&[(2, 0), (2, 1), (2, 2)]).is_ok());
}
