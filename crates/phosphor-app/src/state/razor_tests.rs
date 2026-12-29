use std::path::PathBuf;
use std::sync::Arc;

use phosphor_core::clip::{ClipEvent, NoteSnapshot};
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;
use phosphor_plugin::sample::SamplePcm;

use super::*;
use crate::state::{AudioClip, AudioTake, TimelineView};

const BEAT: i64 = Transport::PPQ;
const BAR: i64 = BEAT * 4;

fn steady() -> TempoMap {
    TempoMap::constant(12_000)
}

/// A bar of notes at bar 2: one on each beat, the third ringing two beats.
fn bar_of_notes() -> Clip {
    let notes = vec![
        NoteSnapshot::new(60, 100, 0, BEAT / 2),
        NoteSnapshot::new(62, 100, BEAT, BEAT / 2),
        NoteSnapshot::new(64, 100, 2 * BEAT, 2 * BEAT - 10),
        NoteSnapshot::new(65, 100, 3 * BEAT, BEAT / 2),
    ];
    Clip { number: 3, ..Clip::of_notes(BAR, BAR, notes) }
}

#[test]
fn notes_go_by_their_onset_and_one_ringing_across_ends_at_the_cut() {
    let clip = bar_of_notes();
    let at = BAR + 2 * BEAT + BEAT / 2;
    let (left, right) = clip.cut_at(at, &steady()).unwrap();
    assert_eq!((left.start_tick, left.length_ticks), (BAR, 2 * BEAT + BEAT / 2));
    assert_eq!((right.start_tick, right.length_ticks), (at, BEAT + BEAT / 2));
    let pitches = |c: &Clip| c.notes.iter().map(|n| n.note).collect::<Vec<_>>();
    assert_eq!(pitches(&left), vec![60, 62, 64]);
    assert_eq!(pitches(&right), vec![65], "the right half took the tail of a note");
    // The ringing note ends at the cut, and nothing of it waits hidden to
    // double the right half if the left edge is stretched back.
    assert_eq!(left.notes[2].duration_ticks, BEAT / 2);
    assert!(left.hidden_notes.is_empty() && right.hidden_notes.is_empty());
    assert_eq!(right.notes[0].start_tick, BEAT / 2);
    assert_eq!(left.number, 3, "the left half keeps the clip's number");
}

#[test]
fn a_note_on_the_cut_starts_the_right_half() {
    let clip = bar_of_notes();
    let (left, right) = clip.cut_at(BAR + 2 * BEAT, &steady()).unwrap();
    assert_eq!(left.notes.iter().map(|n| n.note).collect::<Vec<_>>(), vec![60, 62]);
    assert_eq!(right.notes[0], NoteSnapshot::new(64, 100, 0, 2 * BEAT - 10));
}

/// What a shrink or a trim hid stays by the edge that hid it, so either
/// outer edge dragged back out gives it back.
#[test]
fn hidden_notes_stay_with_the_edge_that_hid_them() {
    let mut clip = bar_of_notes();
    clip.hidden_notes = vec![NoteSnapshot::new(40, 90, -BEAT, 10), NoteSnapshot::new(41, 90, BAR + BEAT, 10)];
    let (left, right) = clip.cut_at(BAR + 2 * BEAT, &steady()).unwrap();
    assert_eq!(left.hidden_notes, vec![NoteSnapshot::new(40, 90, -BEAT, 10)]);
    assert_eq!(right.hidden_notes, vec![NoteSnapshot::new(41, 90, 3 * BEAT, 10)]);
}

#[test]
fn controllers_go_by_their_tick_and_the_right_half_starts_where_they_were() {
    let mut clip = bar_of_notes();
    clip.controls = vec![
        ClipEvent::new(0, 0xB0, 1, 10),
        ClipEvent::new(BEAT, 0xB0, 1, 70),
        ClipEvent::new(BEAT, 0xE0, 0, 80),
        ClipEvent::new(2 * BEAT, 0xB0, 74, 5),
        ClipEvent::new(3 * BEAT, 0xB0, 1, 90),
    ];
    let (left, right) = clip.cut_at(BAR + 2 * BEAT, &steady()).unwrap();
    assert_eq!(left.controls.len(), 3);
    // The wheel at 70 and the bend at 80 held at the cut; cutoff (74) was
    // set on the cut itself and goes over as it was.
    let mut start: Vec<_> = right.controls.iter().filter(|e| e.tick == 0).map(|e| (e.status, e.data1, e.data2)).collect();
    start.sort_unstable();
    assert_eq!(start, vec![(0xB0, 1, 70), (0xB0, 74, 5), (0xE0, 0, 80)]);
    assert!(right.controls.contains(&ClipEvent::new(BEAT, 0xB0, 1, 90)));
}

#[test]
fn a_cut_on_an_edge_or_outside_cuts_nothing() {
    let clip = bar_of_notes();
    for at in [BAR, 2 * BAR, 0, 3 * BAR] {
        assert!(clip.cut_at(at, &steady()).is_none(), "cut at {at}");
    }
}

#[test]
fn a_looped_clip_is_laid_out_then_cut() {
    let mut clip = Clip::of_notes(0, BAR, vec![NoteSnapshot::new(60, 100, 0, BEAT / 2)]);
    clip.toggle_loop();
    clip.loop_ticks = Some(BEAT);
    let heard: Vec<_> = clip.tiled_notes().collect();
    let (left, right) = clip.cut_at(2 * BEAT, &steady()).unwrap();
    assert_eq!((left.loop_ticks, right.loop_ticks), (None, None));
    let mut both: Vec<_> = left.tiled_notes().collect();
    both.extend(right.tiled_notes().map(|n| NoteSnapshot { start_tick: n.start_tick + 2 * BEAT, ..n }));
    assert_eq!(both, heard, "the halves play other than the loop did");
}

fn take(frames: usize) -> AudioTake {
    AudioTake {
        path: PathBuf::from("t.wav"),
        pcm: Some(Arc::new(SamplePcm { data: vec![0.5; frames], channels: 1, sample_rate: 48_000.0 })),
        skip: 100,
    }
}

/// Both halves of a recording keep its sound where it was: the right one
/// plays from as far into the take as the cut is into the clip.
#[test]
fn a_recording_cut_plays_on_from_the_cut_in_its_right_half() {
    let mut audio = AudioClip::of_take(take(4 * 48_000));
    audio.trim = 1_000;
    audio.gain = 0.5;
    let clip = Clip::of_audio(BAR, BAR, audio);
    let (left, right) = clip.cut_at(BAR + BEAT, &steady()).unwrap();
    let source = |c: &Clip| c.audio.as_ref().unwrap().engine().unwrap().source_start;
    assert_eq!(source(&left), 100 + 1_000);
    // A beat at 120 is half a second: 24 000 frames.
    assert_eq!(source(&right), 100 + 1_000 + 24_000);
    assert_eq!(right.audio.as_ref().unwrap().gain, 0.5);
    assert!(left.has_content && right.has_content);
    assert_eq!((left.length_ticks, right.start_tick, right.length_ticks), (BEAT, BAR + BEAT, 3 * BEAT));
}

/// Each half keeps the fade of the end it keeps; the cut edges have none,
/// so the two play on from each other seamlessly.
#[test]
fn a_cut_keeps_each_fade_on_its_own_end() {
    use phosphor_core::fade::{Fade, FadeShape};
    let mut audio = AudioClip::of_take(take(4 * 48_000));
    audio.fades.fade_in = Fade { ticks: BEAT / 2, shape: FadeShape::Exp };
    audio.fades.cross = true;
    audio.fades.fade_out = Fade { ticks: BEAT, shape: FadeShape::SCurve };
    let clip = Clip::of_audio(BAR, BAR, audio.clone());
    let (left, right) = clip.cut_at(BAR + 2 * BEAT, &steady()).unwrap();
    let fades = |c: &Clip| c.audio.as_ref().unwrap().fades;
    assert_eq!(fades(&left).fade_in, audio.fades.fade_in);
    assert!(fades(&left).cross, "the crossfade at the clip's start went");
    assert!(!fades(&left).fade_out.is_on(), "the cut edge took a fade");
    assert!(!fades(&right).fade_in.is_on() && !fades(&right).cross, "the cut edge took a fade");
    assert_eq!(fades(&right).fade_out, audio.fades.fade_out);
}

#[test]
fn the_grid_is_the_finest_still_a_cell_wide() {
    let map = steady();
    let view = |bars| TimelineView { first_bar: 0, bars }.window(&map);
    // Sixteen bars over 64 cells: a cell is a beat.
    assert_eq!(razor_step(&view(16), 64, &map), LoopStep::Beat);
    // One bar over 64 cells: a cell is a 1/64 — the 1/32 is the floor.
    assert_eq!(razor_step(&view(1), 64, &map), LoopStep::ThirtySecond);
    // 128 bars over 40 cells: more than a bar a cell.
    assert_eq!(razor_step(&view(128), 40, &map), LoopStep::Bar);
}

#[test]
fn a_tick_snaps_to_the_nearest_line() {
    let map = steady();
    assert_eq!(snap(LoopStep::Beat, &map, BEAT + 10), BEAT);
    assert_eq!(snap(LoopStep::Beat, &map, 2 * BEAT - 10), 2 * BEAT);
    assert_eq!(snap(LoopStep::Beat, &map, 2 * BEAT), 2 * BEAT);
    assert_eq!(snap(LoopStep::Bar, &map, BAR + 3 * BEAT), 2 * BAR);
    assert_eq!(snap(LoopStep::Sixteenth, &map, 0), 0);
}
