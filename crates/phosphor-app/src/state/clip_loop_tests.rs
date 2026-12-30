//! The clip loop's rules, held to the tick: how a loop tiles, what turning
//! it off gives back, and what the scissors and a take do to one.

use super::*;
use crate::state::{NavState, TrackState};
use phosphor_core::clip::{same_tick_order, ClipSnapshot};
use phosphor_core::project::TrackKind;
use phosphor_core::transport::Transport;

const BEAT: i64 = Transport::PPQ;
const BAR: i64 = 4 * BEAT;

fn note(pitch: u8, start: i64, duration: i64) -> NoteSnapshot {
    NoteSnapshot::new(pitch, 100, start, duration)
}

fn cc(tick: i64, value: u8) -> ClipEvent {
    ClipEvent::new(tick, 0xB0, 1, value)
}

/// Starts and pitches, in order — what a test compares notes by.
fn starts(notes: impl Iterator<Item = NoteSnapshot>) -> Vec<(i64, u8)> {
    let mut v: Vec<_> = notes.map(|n| (n.start_tick, n.note)).collect();
    v.sort_unstable();
    v
}

/// A one-bar clip with a note on the downbeat and one that rings past the
/// bar line from beat 4, looped and stretched to `bars`.
fn looped(bars: i64) -> Clip {
    let mut clip = Clip::of_notes(0, BAR, vec![note(60, 0, BEAT / 2), note(62, 3 * BEAT + BEAT / 2, BEAT)]);
    clip.controls = vec![cc(BEAT, 64)];
    assert!(clip.toggle_loop());
    clip.set_length(bars * BAR);
    clip
}

/// The repeats are the loop's notes, every bar; the one that rang past the
/// bar line is cut at it each time round, and the controller repeats too.
#[test]
fn a_loop_tiles_its_notes_and_controllers_across_the_span() {
    let clip = looped(3);
    let tiled: Vec<_> = clip.tiled_notes().collect();
    assert_eq!(tiled.len(), 6);
    for bar in 0..3 {
        let crossing = tiled.iter().find(|n| n.note == 62 && n.start_tick == bar * BAR + 3 * BEAT + BEAT / 2).unwrap();
        assert_eq!(crossing.duration_ticks, BEAT / 2, "the note crossing the loop's end was not cut there");
        assert!(tiled.iter().any(|n| n.note == 60 && n.start_tick == bar * BAR));
    }
    let controls: Vec<i64> = clip.tiled_controls().map(|e| e.tick).collect();
    assert_eq!(controls, vec![BEAT, BAR + BEAT, 2 * BAR + BEAT]);
    // The clip itself still holds one time round.
    assert_eq!(clip.notes.len(), 2);
    assert_eq!(clip.content_ticks(), BAR);
    assert_eq!(clip.repeats_words(), "\u{d7}3");
}

/// A span that is not a whole number of loops plays the last one cut short.
#[test]
fn the_last_time_round_is_cut_at_the_clip_end() {
    let mut clip = looped(1);
    clip.set_length(BAR + 2 * BEAT);
    assert_eq!(starts(clip.tiled_notes()), vec![(0, 60), (3 * BEAT + BEAT / 2, 62), (BAR, 60)]);
    assert_eq!(clip.repeats_words(), "\u{d7}1.5");
}

/// The events the engine gets are the repeats, ordered as any clip's are,
/// and every note-off lands inside the clip.
#[test]
fn the_engine_hears_every_repeat() {
    let clip = looped(4);
    let events = clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default());
    assert_eq!(events.iter().filter(|e| e.status == 0x90).count(), 8);
    assert_eq!(events.iter().filter(|e| e.status == 0xB0).count(), 4);
    assert!(events.windows(2).all(|w| (w[0].tick, same_tick_order(w[0].status)) <= (w[1].tick, same_tick_order(w[1].status))));
    assert!(events.iter().all(|e| e.tick < clip.length_ticks));
}

/// A clip that does not loop builds the events it always built.
#[test]
fn a_clip_without_a_loop_plays_as_before() {
    let mut clip = Clip::of_notes(0, BAR, vec![note(60, 0, BEAT), note(64, BEAT, 4 * BAR)]);
    clip.controls = vec![cc(-BEAT, 1), cc(0, 2), cc(BAR, 3), cc(BAR + 1, 4)];
    let mut before = NoteSnapshot::to_clip_events(&clip.notes, BAR);
    before.extend(clip.controls.iter().filter(|e| e.tick >= 0 && e.tick <= BAR).copied());
    before.sort_by_key(|e| (e.tick, same_tick_order(e.status)));
    assert_eq!(clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), before);
    assert_eq!(clip.tiled_notes().collect::<Vec<_>>(), clip.notes);
}

/// Shrink a four-bar clip to its first bar, loop it, stretch it back, turn
/// the loop off: the three bars it hid come back exactly as they went.
#[test]
fn turning_the_loop_off_gives_back_the_hidden_notes_exactly() {
    let original = vec![
        note(60, 0, BEAT),
        NoteSnapshot { chance: 40, ..note(62, BAR, BEAT) },
        NoteSnapshot { muted: true, ..note(64, 2 * BAR, BEAT) },
        note(65, 3 * BAR, BEAT),
    ];
    let mut clip = Clip::of_notes(0, 4 * BAR, original.clone());
    clip.set_length(BAR);
    assert_eq!(clip.hidden_notes.len(), 3);
    clip.toggle_loop();
    clip.set_length(4 * BAR);
    assert_eq!(starts(clip.tiled_notes()), vec![(0, 60), (BAR, 60), (2 * BAR, 60), (3 * BAR, 60)]);
    assert!(!clip.toggle_loop());
    let mut back = clip.notes.clone();
    back.sort_by_key(|n| n.start_tick);
    assert_eq!(back, original, "the hidden notes did not come back as they went");
    assert!(clip.hidden_notes.is_empty());
    assert_eq!(clip.length_ticks, 4 * BAR, "the span did not stay");
}

/// Turning a loop on changes nothing that plays.
#[test]
fn turning_a_loop_on_changes_nothing_heard() {
    let mut clip = Clip::of_notes(0, 2 * BAR, vec![note(60, 0, BEAT), note(67, BAR + BEAT, 2 * BEAT)]);
    // A controller on the clip's very last tick, which a plain clip plays.
    clip.controls = vec![cc(BEAT, 10), cc(2 * BAR, 0)];
    let before = clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default());
    assert!(before.iter().any(|e| e.tick == 2 * BAR && e.status == 0xB0));
    clip.toggle_loop();
    assert_eq!(clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), before);
}

/// Made shorter than one time round, the loop shortens with the clip.
#[test]
fn shrinking_under_the_loop_shortens_it() {
    let mut clip = looped(4);
    clip.set_length(2 * BEAT);
    assert_eq!(clip.loop_ticks, Some(2 * BEAT));
    assert_eq!(starts(clip.tiled_notes()), vec![(0, 60)]);
    assert_eq!(clip.hidden_notes.len(), 1, "the note past the new loop was lost");
}

/// Unrolled, the clip plays the same events and no longer loops.
#[test]
fn unrolling_plays_exactly_the_same() {
    let mut clip = looped(3);
    clip.hidden_notes.push(note(70, 2 * BAR, BEAT));
    clip.hidden_notes.push(note(71, -BEAT, BEAT));
    // One on the loop's last tick: heard once, where the span ends.
    clip.controls.push(cc(BAR, 0));
    let before = clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default());
    assert_eq!(before.iter().filter(|e| e.status == 0xB0 && e.data2 == 0).map(|e| e.tick).collect::<Vec<_>>(), vec![3 * BAR]);
    clip.unroll();
    assert_eq!(clip.loop_ticks, None);
    assert_eq!(clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), before);
    assert_eq!(clip.notes.len(), 6);
    assert_eq!(starts(clip.hidden_notes.iter().cloned()), vec![(-BEAT, 71)], "only what lies outside the span stays hidden");
}

/// A take folds into the loop: a note from the third time round lands
/// where that repeat plays it from, one just before the start is the
/// loop's end, and a strike on one already there keeps the harder.
#[test]
fn a_take_folds_into_the_loop() {
    let mut clip = looped(4);
    clip.fold_in(
        vec![
            note(67, 2 * BAR + BEAT, 3 * BEAT),
            note(69, -BEAT / 2, BEAT / 4),
            NoteSnapshot { velocity: 127, ..note(60, 3 * BAR, BEAT) },
        ],
        vec![cc(3 * BAR + 2 * BEAT, 9)],
    );
    let held: Vec<_> = clip.notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks, n.velocity)).collect();
    assert!(held.contains(&(67, BEAT, 3 * BEAT, 100)));
    assert!(held.contains(&(69, BAR - BEAT / 2, BEAT / 4, 100)));
    assert!(held.contains(&(60, 0, BEAT, 127)), "the harder strike was not kept");
    assert_eq!(clip.notes.iter().filter(|n| n.note == 60).count(), 1);
    assert!(clip.controls.iter().any(|e| e.tick == 2 * BEAT && e.data2 == 9));
    assert!(clip.notes.iter().filter(|n| [67, 69].contains(&n.note)).all(|n| n.end_tick() <= BAR), "a folded note rang past the loop");
}

/// The roll's playhead goes round the loop with the repeats.
#[test]
fn the_playhead_goes_round_the_loop() {
    let mut clip = looped(3);
    clip.start_tick = BAR;
    assert_eq!(clip.content_position(BAR + 2 * BAR + BEAT), Some(BEAT));
    assert_eq!(clip.content_position(0), None);
    assert_eq!(clip.content_position(4 * BAR), None);
}

fn nav_with(clip: Clip) -> NavState {
    let mut nav = NavState::new(Vec::new());
    let mut track = TrackState::new("t", 0, false, TrackKind::Instrument, vec![clip]);
    track.mixer_id = Some(0);
    nav.tracks.push(track);
    nav
}

/// The brace's scissors cut what is heard: a yank holds the repeats, and a
/// cut lays the clip out as notes and takes them from the brace only.
#[test]
fn the_brace_cuts_through_the_repeats() {
    let mut nav = nav_with(looped(4));
    let section = nav.yank_section(BAR, 3 * BAR);
    assert_eq!(starts(section.tracks[0].notes.iter().cloned()), vec![(0, 60), (3 * BEAT + BEAT / 2, 62), (BAR, 60), (BAR + 3 * BEAT + BEAT / 2, 62)]);
    assert_eq!(section.tracks[0].controls.len(), 2);

    let heard = nav.tracks[0].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default());
    let heard_notes: Vec<_> = nav.tracks[0].clips[0].tiled_notes().collect();
    assert_eq!(nav.remove_section(BAR, 3 * BAR), vec![0]);
    let clip = &nav.tracks[0].clips[0];
    assert_eq!(clip.loop_ticks, None, "the cut clip still loops");
    assert_eq!(starts(clip.notes.iter().cloned()), vec![(0, 60), (3 * BEAT + BEAT / 2, 62), (3 * BAR, 60), (3 * BAR + 3 * BEAT + BEAT / 2, 62)]);
    // Outside the brace it plays what it played, note for note.
    let outside = |n: &NoteSnapshot| n.start_tick < BAR || n.start_tick >= 3 * BAR;
    assert_eq!(clip.notes.iter().filter(|n| outside(n)).cloned().collect::<Vec<_>>(), heard_notes.into_iter().filter(outside).collect::<Vec<_>>());

    // Stamped back, it lands as notes in a clip that no longer loops.
    nav.paste_section(&section, BAR, true);
    let clip = &nav.tracks[0].clips[0];
    assert_eq!(clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), heard);
}

/// A take that lands on one looped clip folds in, the clip keeping its
/// start and its loop; one that reaches a second clip lays the loop out.
#[test]
fn recording_onto_a_looped_clip_folds_into_it() {
    let take = |start: i64, len: i64, notes: Vec<NoteSnapshot>| ClipSnapshot {
        track_id: 0,
        clip_index: 0,
        start_tick: start,
        length_ticks: len,
        event_count: 0,
        notes,
        controls: Vec::new(),
        played: true,
    };
    let mut nav = nav_with(looped(4));
    nav.land_take(take(2 * BAR, BAR, vec![note(72, BEAT, BEAT)]));
    let clip = &nav.tracks[0].clips[0];
    assert_eq!(clip.loop_ticks, Some(BAR));
    assert_eq!((clip.start_tick, clip.length_ticks), (0, 4 * BAR));
    assert!(clip.notes.iter().any(|n| n.note == 72 && n.start_tick == BEAT));
    assert_eq!(clip.tiled_notes().filter(|n| n.note == 72).count(), 4, "the overdub is not in every repeat");

    // A take with a lead-in of its own, two bars before a looped clip,
    // lays the loop out rather than folding the lead-in into it.
    let mut ahead = nav_with({
        let mut clip = looped(2);
        clip.start_tick = 2 * BAR;
        clip
    });
    ahead.land_take(take(0, 3 * BAR, vec![note(50, BEAT, BEAT)]));
    let clip = &ahead.tracks[0].clips[0];
    assert_eq!(clip.loop_ticks, None, "a lead-in was folded into the loop");
    assert_eq!(clip.start_tick, 0);
    assert!(clip.notes.iter().any(|n| n.note == 50 && n.start_tick == BEAT));
    assert_eq!(clip.notes.iter().filter(|n| n.note == 60).count(), 2, "the repeats were not laid out");

    // A second clip after it, and a take across both.
    let mut later = Clip::of_notes(5 * BAR, BAR, vec![note(48, 0, BEAT)]);
    later.number = 2;
    nav.tracks[0].clips.push(later);
    nav.land_take(take(3 * BAR, 2 * BAR + BEAT, vec![note(74, 0, BEAT)]));
    let clip = &nav.tracks[0].clips[0];
    assert_eq!(nav.tracks[0].clips.len(), 1);
    assert_eq!(clip.loop_ticks, None);
    assert_eq!(clip.notes.iter().filter(|n| n.note == 72).count(), 4, "the repeats were not laid out");
    assert!(clip.notes.iter().any(|n| n.note == 74 && n.start_tick == 3 * BAR));
}

/// A MIDI file of the song holds every repeat, as the song plays them.
#[test]
fn a_midi_file_holds_the_repeats() {
    use crate::midi_file::{export::song_to_midi, read};
    let mut track = TrackState::new("keys", 0, false, TrackKind::Instrument, vec![looped(3)]);
    track.instrument_type = Some(crate::state::InstrumentType::Rhodes);
    track.synth_params = crate::preset::defaults(crate::state::InstrumentType::Rhodes);
    let mut tracks = vec![track];
    tracks.extend(crate::state::initial_tracks());
    let span = crate::render::Span { start: 0, end: 3 * BAR, tail: true };
    let (bytes, _) = song_to_midi(&tracks, &phosphor_core::tempo_map::TempoMap::default(), &phosphor_core::chord_map::ChordMap::EMPTY, span, "song");
    let file = read::read(&bytes).unwrap();
    let written: Vec<_> = file.parts[0].notes.iter().map(|n| (n.start_tick, n.note, n.duration_ticks)).collect();
    let mut played: Vec<_> = tracks[0].clips[0].tiled_notes().map(|n| (n.start_tick, n.note, n.duration_ticks)).collect();
    played.sort_unstable();
    let mut written = written;
    written.sort_unstable();
    assert_eq!(written.len(), 6);
    assert_eq!(written.iter().map(|w| (w.0, w.1)).collect::<Vec<_>>(), played.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>());
}
