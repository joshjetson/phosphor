//! The ring, the phrase and the take, at 120 BPM in 4/4: a beat is half a
//! second and 960 ticks, a bar two seconds and 3840.

use super::*;
use crate::state::Clip;
use phosphor_core::clip::{ClipSnapshot, NoteSnapshot};

const BEAT: i64 = Transport::PPQ;
const BAR: i64 = BEAT * 4;
const SEC: u64 = 1_000_000;
/// Half a second: one beat.
const BEAT_US: u64 = SEC / 2;
const KEYS: Option<usize> = Some(3);

fn map() -> TempoMap {
    TempoMap::default()
}

fn on(c: &mut Capture, stamp: u64, tick: i64, note: u8) {
    c.push(stamp, tick, 0x90, note, 100);
}

fn off(c: &mut Capture, stamp: u64, tick: i64, note: u8) {
    c.push(stamp, tick, 0x80, note, 0);
}

/// Every undo step still in the song: nothing undone.
fn held(_: u64) -> bool {
    true
}

fn keys() -> Capture {
    let mut c = Capture::new();
    c.set_track(KEYS);
    c
}

fn song<'a>(map: &'a TempoMap, clips: &'a [Clip], now: u64) -> Song<'a> {
    Song { map, clips, playhead: 0, looped: None, now, now_tick: 0 }
}

/// The notes of a take, as the roll would show them: (note, start, length)
/// in ticks from the clip's start.
fn notes(take: &Take) -> Vec<(u8, i64, i64)> {
    let snap = ClipSnapshot::from_clip(0, 0, &take.clip);
    let mut out: Vec<_> = snap.notes.iter().map(|n: &NoteSnapshot| (n.note, n.start_tick, n.duration_ticks)).collect();
    out.sort_by_key(|&(note, start, _)| (start, note));
    out
}

#[test]
fn nothing_played_and_already_kept_are_told_apart() {
    let mut c = keys();
    assert_eq!(c.phrase(SEC, held), Err(Empty::NothingPlayed));
    // A pedal alone is not something to keep.
    c.push(SEC, 0, 0xB0, 64, 127);
    assert_eq!(c.phrase(SEC, held), Err(Empty::NothingPlayed));
    on(&mut c, SEC, 0, 60);
    off(&mut c, SEC + BEAT_US, 0, 60);
    assert!(c.phrase(2 * SEC, held).is_ok());
    assert!(c.waiting(2 * SEC, held).is_some(), "the keep cell should light");
    c.mark_kept(1, held);
    assert_eq!(c.phrase(2 * SEC, held), Err(Empty::AlreadyKept));
    assert!(c.waiting(2 * SEC, held).is_none());
    // Ten minutes on, the notes are past reach.
    assert_eq!(c.phrase(SEC + MAX_AGE_MICROS + 2 * SEC, held), Err(Empty::NothingPlayed));
}

#[test]
fn a_new_song_forgets_what_was_played() {
    let mut c = keys();
    on(&mut c, SEC, 0, 60);
    c.clear();
    assert_eq!(c.phrase(2 * SEC, held), Err(Empty::NothingPlayed));
}

#[test]
fn messages_nothing_records_are_refused_at_the_door() {
    let mut c = keys();
    // Program change, clock: nothing a take keeps.
    c.push(SEC, 0, 0xC0, 5, 0);
    c.push(SEC, 0, 0xF8, 0, 0);
    assert_eq!(c.next, 0);
}

#[test]
fn the_phrase_is_the_newest_note_s_track_back_to_where_it_changed() {
    let mut c = keys();
    on(&mut c, SEC, 0, 50);
    off(&mut c, SEC + 1, 0, 50);
    c.set_track(Some(9));
    on(&mut c, 2 * SEC, 0, 55);
    off(&mut c, 2 * SEC + 1, 0, 55);
    c.set_track(KEYS);
    on(&mut c, 3 * SEC, 0, 60);
    off(&mut c, 3 * SEC + 1, 0, 60);
    // A wheel moved on another track after the newest note neither joins
    // the phrase nor ends it.
    c.set_track(Some(9));
    c.push(3 * SEC + 2, 0, 0xB0, 1, 64);
    let phrase = c.phrase(4 * SEC, held).unwrap();
    assert_eq!(phrase.track, KEYS);
    let pitches: Vec<u8> = phrase.events.iter().map(|e| e.data1).collect();
    assert_eq!(pitches, vec![60, 60], "only the newest stretch on Keys");
}

#[test]
fn a_rolling_phrase_is_its_own_run() {
    let mut c = keys();
    c.follow_transport(true, (0, 0));
    on(&mut c, SEC, 0, 50);
    off(&mut c, SEC + 1, 10, 50);
    c.follow_transport(false, (0, 0));
    c.follow_transport(true, (0, 0));
    on(&mut c, 2 * SEC, BAR, 60);
    off(&mut c, 2 * SEC + 1, BAR + 10, 60);
    // A pedal let up after the stop is not this run's, and does not end it.
    c.follow_transport(false, (0, 0));
    c.push(3 * SEC, 0, 0xB0, 64, 0);
    let phrase = c.phrase(4 * SEC, held).unwrap();
    assert_eq!(phrase.run, 2);
    assert!(phrase.events.iter().all(|e| e.data1 == 60), "{phrase:?}");
}

#[test]
fn a_full_ring_overwrites_its_oldest() {
    let mut c = keys();
    on(&mut c, SEC, 0, 40);
    for i in 0..CAPACITY as u64 {
        c.push(SEC + i, 0, 0xB0, 1, 64);
    }
    // The note was the oldest event: gone.
    assert_eq!(c.phrase(2 * SEC, held), Err(Empty::NothingPlayed));
}

#[test]
fn stopped_the_first_note_lands_on_the_playhead_s_downbeat() {
    let mut c = keys();
    let map = map();
    // Two beats of noodling, three and a half seconds of nothing, then the
    // phrase: C on a beat, E a beat later, held.
    on(&mut c, SEC, 0, 40);
    off(&mut c, SEC + BEAT_US, 0, 40);
    let t = 5 * SEC;
    on(&mut c, t, 0, 60);
    off(&mut c, t + BEAT_US, 0, 60);
    on(&mut c, t + BEAT_US, 0, 64);
    let mut s = song(&map, &[], t + 3 * BEAT_US);
    s.playhead = 2 * BAR + 100; // inside bar 3
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Placed);
    assert_eq!(take.clip.start_tick, 2 * BAR, "the playhead's bar");
    assert_eq!(take.clip.length_ticks, BAR, "rounded up to whole bars");
    // The held E is closed at Space+K, two beats after it began.
    assert_eq!(notes(&take), vec![(60, 0, BEAT), (64, BEAT, 2 * BEAT)]);
}

#[test]
fn stopped_a_taken_bar_moves_the_phrase_to_the_next_free_one() {
    let mut c = keys();
    let map = map();
    on(&mut c, SEC, 0, 60);
    off(&mut c, SEC + BEAT_US, 0, 60);
    let there = [Clip::of_notes(0, 2 * BAR, Vec::new())];
    let s = song(&map, &there, 2 * SEC);
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.clip.start_tick, 2 * BAR, "past the clip already there");
}

#[test]
fn stopped_the_pedal_holds_a_phrase_together_across_a_gap() {
    let mut c = keys();
    let map = map();
    c.push(SEC - 1, 0, 0xB0, 64, 127);
    on(&mut c, SEC, 0, 48);
    off(&mut c, SEC + 1, 0, 48);
    // Four seconds with no key down, but the pedal down: one phrase.
    on(&mut c, 5 * SEC, 0, 60);
    off(&mut c, 5 * SEC + 1, 0, 60);
    c.push(5 * SEC + 2, 0, 0xB0, 64, 0);
    let s = song(&map, &[], 6 * SEC);
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    let kept = notes(&take);
    assert_eq!(kept.first().map(|n| (n.0, n.1)), Some((48, 0)));
    assert_eq!(kept.len(), 2);
    // The pedal became length: the low note rings to the pedal-up.
    assert!(kept[0].2 >= 4 * BEAT * 2, "{kept:?}");
}

#[test]
fn stopped_a_phrase_past_64_bars_keeps_the_newest_64() {
    let mut c = keys();
    let map = map();
    // A note every bar for 70 bars, never a 3-second gap.
    for bar in 0..70u64 {
        let t = SEC + bar * 2 * SEC;
        on(&mut c, t, 0, 60);
        off(&mut c, t + BEAT_US, 0, 60);
    }
    let s = song(&map, &[], SEC + 140 * SEC);
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Trimmed);
    assert_eq!(take.clip.length_ticks, 64 * BAR);
    assert_eq!(notes(&take).len(), 64);
}

#[test]
fn rolling_notes_land_where_they_were_played() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true, (0, 0));
    on(&mut c, SEC, 8 * BAR + BEAT, 60);
    off(&mut c, SEC + BEAT_US, 8 * BAR + 2 * BEAT, 60);
    on(&mut c, 2 * SEC, 10 * BAR, 62);
    let mut s = song(&map, &[], 3 * SEC);
    s.now_tick = 10 * BAR + BEAT;
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Played);
    assert_eq!((take.clip.start_tick, take.clip.length_ticks), (8 * BAR, 3 * BAR));
    // The held D closes at Space+K's place on the song.
    assert_eq!(notes(&take), vec![(60, BEAT, BEAT), (62, 2 * BAR, BEAT)]);
}

#[test]
fn rolling_a_long_run_keeps_64_bars_back_from_the_newest() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true, (0, 0));
    for bar in 0..80i64 {
        let t = SEC + bar as u64 * 2 * SEC;
        on(&mut c, t, bar * BAR, 60);
        off(&mut c, t + BEAT_US, bar * BAR + BEAT, 60);
    }
    let s = song(&map, &[], 200 * SEC);
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Trimmed);
    assert_eq!(take.clip.start_tick, 16 * BAR);
    assert_eq!(take.clip.length_ticks, 64 * BAR);
}

#[test]
fn looping_keeps_the_newest_lap_folded_onto_the_brace() {
    let mut c = keys();
    let map = map();
    let brace = (4 * BAR, 6 * BAR); // two bars: four seconds a lap
    c.follow_transport(true, (0, 0));
    // Lap one: a note on every bar line. Lap two, starting at its second
    // bar and running on round the seam: different pitches.
    on(&mut c, SEC, 4 * BAR, 40);
    off(&mut c, SEC + BEAT_US, 4 * BAR + BEAT, 40);
    on(&mut c, 3 * SEC, 5 * BAR, 41);
    off(&mut c, 3 * SEC + BEAT_US, 5 * BAR + BEAT, 41);
    on(&mut c, 7 * SEC, 5 * BAR, 60);
    // Held over the loop's end: closed at the brace's end.
    off(&mut c, 8 * SEC, 5 * BAR + 2 * BEAT, 60);
    on(&mut c, 8 * SEC, 5 * BAR + 2 * BEAT, 67);
    off(&mut c, 9 * SEC + BEAT_US, 4 * BAR + BEAT, 67);
    on(&mut c, 10 * SEC, 4 * BAR + 2 * BEAT, 64);
    off(&mut c, 10 * SEC + BEAT_US, 4 * BAR + 3 * BEAT, 64);
    let mut s = song(&map, &[], 11 * SEC);
    s.looped = Some(brace);
    s.now_tick = 4 * BAR + 3 * BEAT;
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Lap);
    assert_eq!((take.clip.start_tick, take.clip.length_ticks), (4 * BAR, 2 * BAR));
    let kept = notes(&take);
    let pitches: Vec<u8> = kept.iter().map(|n| n.0).collect();
    assert_eq!(pitches, vec![64, 60, 67], "only the newest lap: {kept:?}");
    let held = kept.iter().find(|n| n.0 == 67).unwrap();
    assert_eq!(held.1 + held.2, 2 * BAR - 1, "the seam note ends with the brace");
}

/// Within a tick: the recorder's arithmetic truncates, and half a second at
/// 44.1k is 959.99… ticks in floating point.
fn near(got: i64, want: i64, what: &str) {
    assert!((got - want).abs() <= 1, "{what}: {got} vs {want}");
}

#[test]
fn played_tick_walks_from_the_anchor_and_folds_into_the_loop() {
    let map = map();
    let heard = Heard { at: (2 * BAR, 10 * SEC), map: &map, delay_frames: 0, sample_rate: 44_100, looped: None };
    near(played_tick(&heard, 10 * SEC), 2 * BAR, "at the anchor");
    near(played_tick(&heard, 10 * SEC - BEAT_US), 2 * BAR - BEAT, "a beat before it");
    near(played_tick(&heard, 10 * SEC + BEAT_US), 2 * BAR + BEAT, "a beat after it");
    let late = Heard { delay_frames: 22_050, ..heard };
    near(played_tick(&late, 10 * SEC), 2 * BAR - BEAT, "half a second of plugin delay");
    let looped = Heard { at: (BAR + 10, 10 * SEC), looped: Some((BAR, 3 * BAR)), ..heard };
    near(played_tick(&looped, 10 * SEC - BEAT_US), 3 * BAR - BEAT + 10, "back round the seam");
    let ahead = Heard { at: (3 * BAR - 10, 10 * SEC), looped: Some((BAR, 3 * BAR)), ..heard };
    near(played_tick(&ahead, 10 * SEC + BEAT_US), BAR + BEAT - 10, "on round the seam");
    let start = Heard { at: (10, 10 * SEC), ..heard };
    assert_eq!(played_tick(&start, 10 * SEC - BEAT_US), 0, "never before the song");
}

/// The anchor moves on a block at a time and the screen reads it whenever
/// it gets round to it; where a note lands must not care which block the
/// read caught.
#[test]
fn two_notes_land_as_far_apart_as_they_were_played_whenever_they_are_read() {
    let map = map();
    let first = 20 * SEC + 3_000;
    let second = first + 250_000; // a 16th note later: 480 ticks
    for block in [0u64, 5_805, 11_610, 23_220] {
        // A playhead rolling at 120 BPM: 1920 ticks a second.
        let anchor = (4 * BAR + (block as f64 * 1920.0 / 1e6) as i64, 20 * SEC + block);
        let heard = Heard { at: anchor, map: &map, delay_frames: 0, sample_rate: 44_100, looped: None };
        let (a, b) = (played_tick(&heard, first), played_tick(&heard, second));
        near(b - a, 480, "the gap between them");
        assert!((a - (4 * BAR + 5)).abs() <= 2, "read at block {block}: landed at {a}");
    }
}

#[test]
fn looping_an_early_downbeat_moves_to_the_top_of_the_loop() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true, (0, 0));
    // Struck a 64th before the loop comes round, let go a beat into it.
    on(&mut c, SEC, 2 * BAR - 60, 60);
    off(&mut c, SEC + BEAT_US, BEAT - 60, 60);
    on(&mut c, 2 * SEC, 2 * BEAT, 64);
    off(&mut c, 2 * SEC + 100_000, 2 * BEAT + 192, 64);
    let mut s = song(&map, &[], 3 * SEC);
    s.looped = Some((0, 2 * BAR));
    s.now_tick = 3 * BEAT;
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Lap);
    assert_eq!(notes(&take), vec![(60, 0, BEAT - 60), (64, 2 * BEAT, 192)], "the downbeat was not moved");
}

#[test]
fn looping_ignores_what_was_played_before_the_playhead_reached_the_loop() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true, (0, 0));
    on(&mut c, SEC, BAR, 50);
    off(&mut c, SEC + BEAT_US, BAR + BEAT, 50);
    on(&mut c, 3 * SEC, 2 * BAR + BEAT, 60);
    off(&mut c, 3 * SEC + BEAT_US, 2 * BAR + 2 * BEAT, 60);
    let mut s = song(&map, &[], 4 * SEC);
    s.looped = Some((2 * BAR, 4 * BAR));
    s.now_tick = 2 * BAR + 3 * BEAT;
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    assert_eq!(take.clip.start_tick, 2 * BAR);
    assert_eq!(notes(&take), vec![(60, BEAT, BEAT)]);
}

#[test]
fn looping_a_pedal_pressed_before_the_lap_still_holds_it() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true, (0, 0));
    c.push(SEC, 0, 0xB0, 64, 127);
    on(&mut c, 6 * SEC, BAR, 60);
    off(&mut c, 6 * SEC + 100_000, BAR + 192, 60);
    on(&mut c, 7 * SEC, BAR + 2 * BEAT, 62);
    off(&mut c, 7 * SEC + 100_000, BAR + 2 * BEAT + 192, 62);
    let mut s = song(&map, &[], 8 * SEC);
    s.looped = Some((0, 2 * BAR));
    s.now_tick = BAR + 3 * BEAT;
    let take = take(&c.phrase(s.now, held).unwrap(), &s).unwrap();
    let kept = notes(&take);
    assert!(kept[0].2 > BEAT, "the pedal was lost with the lap before: {kept:?}");
}

#[test]
fn rolling_a_chord_let_go_after_the_stop_ends_at_the_stop() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true, (0, SEC));
    on(&mut c, SEC, 0, 60);
    on(&mut c, SEC, 0, 64);
    // The playhead reached beat 3; then the stop, and the playhead home.
    c.follow_transport(true, (2 * BEAT, 2 * SEC));
    c.follow_transport(false, (0, 2 * SEC + 1));
    off(&mut c, 3 * SEC, 0, 60);
    off(&mut c, 3 * SEC, 0, 64);
    let phrase = c.phrase(4 * SEC, held).unwrap();
    assert_eq!(phrase.end, Some((2 * SEC, 2 * BEAT)));
    let take = take(&phrase, &song(&map, &[], 4 * SEC)).unwrap();
    assert_eq!(notes(&take), vec![(60, 0, 2 * BEAT), (64, 0, 2 * BEAT)]);
}

#[test]
fn stopped_a_wheel_moved_after_the_last_note_does_not_lengthen_the_clip() {
    let mut c = keys();
    let map = map();
    on(&mut c, SEC, 0, 60);
    off(&mut c, SEC + BEAT_US, 0, 60);
    c.push(5 * SEC, 0, 0xB0, 1, 90);
    let take = take(&c.phrase(6 * SEC, held).unwrap(), &song(&map, &[], 6 * SEC)).unwrap();
    assert_eq!(take.clip.length_ticks, BAR);
}

#[test]
fn an_undone_keep_can_be_kept_again() {
    let mut c = keys();
    on(&mut c, SEC, 0, 60);
    off(&mut c, SEC + BEAT_US, 0, 60);
    c.mark_kept(7, held);
    assert_eq!(c.phrase(2 * SEC, held), Err(Empty::AlreadyKept));
    // Step 7 undone: the notes are there to keep again, and the cell lit.
    let undone = |id: u64| id != 7;
    assert!(c.phrase(2 * SEC, undone).is_ok());
    assert!(c.waiting(2 * SEC, undone).is_some());
    // Kept again, as step 8: kept.
    c.mark_kept(8, undone);
    assert_eq!(c.phrase(2 * SEC, undone), Err(Empty::AlreadyKept));
    assert!(c.waiting(2 * SEC, undone).is_none());
}

#[test]
fn what_the_recorder_took_is_not_kept_again() {
    let mut c = keys();
    on(&mut c, SEC, 0, 60);
    off(&mut c, SEC + BEAT_US, 0, 60);
    c.mark_recorded();
    assert_eq!(c.phrase(2 * SEC, |_| false), Err(Empty::AlreadyKept));
    assert!(c.waiting(2 * SEC, |_| false).is_none());
}
