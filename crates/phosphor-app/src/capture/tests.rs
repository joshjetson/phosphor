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
    assert_eq!(c.phrase(SEC), Err(Empty::NothingPlayed));
    // A pedal alone is not something to keep.
    c.push(SEC, 0, 0xB0, 64, 127);
    assert_eq!(c.phrase(SEC), Err(Empty::NothingPlayed));
    on(&mut c, SEC, 0, 60);
    off(&mut c, SEC + BEAT_US, 0, 60);
    assert!(c.phrase(2 * SEC).is_ok());
    assert!(c.waiting(2 * SEC).is_some(), "the keep cell should light");
    c.mark_kept();
    assert_eq!(c.phrase(2 * SEC), Err(Empty::AlreadyKept));
    assert!(c.waiting(2 * SEC).is_none());
    // Ten minutes on, the notes are past reach.
    assert_eq!(c.phrase(SEC + MAX_AGE_MICROS + 2 * SEC), Err(Empty::NothingPlayed));
}

#[test]
fn a_new_song_forgets_what_was_played() {
    let mut c = keys();
    on(&mut c, SEC, 0, 60);
    c.clear();
    assert_eq!(c.phrase(2 * SEC), Err(Empty::NothingPlayed));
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
    let phrase = c.phrase(4 * SEC).unwrap();
    assert_eq!(phrase.track, KEYS);
    let pitches: Vec<u8> = phrase.events.iter().map(|e| e.data1).collect();
    assert_eq!(pitches, vec![60, 60], "only the newest stretch on Keys");
}

#[test]
fn a_rolling_phrase_is_its_own_run() {
    let mut c = keys();
    c.follow_transport(true);
    on(&mut c, SEC, 0, 50);
    off(&mut c, SEC + 1, 10, 50);
    c.follow_transport(false);
    c.follow_transport(true);
    on(&mut c, 2 * SEC, BAR, 60);
    off(&mut c, 2 * SEC + 1, BAR + 10, 60);
    // A pedal let up after the stop is not this run's, and does not end it.
    c.follow_transport(false);
    c.push(3 * SEC, 0, 0xB0, 64, 0);
    let phrase = c.phrase(4 * SEC).unwrap();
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
    assert_eq!(c.phrase(2 * SEC), Err(Empty::NothingPlayed));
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
    let take = take(&c.phrase(s.now).unwrap(), &s).unwrap();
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
    let take = take(&c.phrase(s.now).unwrap(), &s).unwrap();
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
    let take = take(&c.phrase(s.now).unwrap(), &s).unwrap();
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
    let take = take(&c.phrase(s.now).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Trimmed);
    assert_eq!(take.clip.length_ticks, 64 * BAR);
    assert_eq!(notes(&take).len(), 64);
}

#[test]
fn rolling_notes_land_where_they_were_played() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true);
    on(&mut c, SEC, 8 * BAR + BEAT, 60);
    off(&mut c, SEC + BEAT_US, 8 * BAR + 2 * BEAT, 60);
    on(&mut c, 2 * SEC, 10 * BAR, 62);
    let mut s = song(&map, &[], 3 * SEC);
    s.now_tick = 10 * BAR + BEAT;
    let take = take(&c.phrase(s.now).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Played);
    assert_eq!((take.clip.start_tick, take.clip.length_ticks), (8 * BAR, 3 * BAR));
    // The held D closes at Space+K's place on the song.
    assert_eq!(notes(&take), vec![(60, BEAT, BEAT), (62, 2 * BAR, BEAT)]);
}

#[test]
fn rolling_a_long_run_keeps_64_bars_back_from_the_newest() {
    let mut c = keys();
    let map = map();
    c.follow_transport(true);
    for bar in 0..80i64 {
        let t = SEC + bar as u64 * 2 * SEC;
        on(&mut c, t, bar * BAR, 60);
        off(&mut c, t + BEAT_US, bar * BAR + BEAT, 60);
    }
    let s = song(&map, &[], 200 * SEC);
    let take = take(&c.phrase(s.now).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Trimmed);
    assert_eq!(take.clip.start_tick, 16 * BAR);
    assert_eq!(take.clip.length_ticks, 64 * BAR);
}

#[test]
fn looping_keeps_the_newest_lap_folded_onto_the_brace() {
    let mut c = keys();
    let map = map();
    let brace = (4 * BAR, 6 * BAR); // two bars: four seconds a lap
    c.follow_transport(true);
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
    let take = take(&c.phrase(s.now).unwrap(), &s).unwrap();
    assert_eq!(take.how, How::Lap);
    assert_eq!((take.clip.start_tick, take.clip.length_ticks), (4 * BAR, 2 * BAR));
    let kept = notes(&take);
    let pitches: Vec<u8> = kept.iter().map(|n| n.0).collect();
    assert_eq!(pitches, vec![64, 60, 67], "only the newest lap: {kept:?}");
    let held = kept.iter().find(|n| n.0 == 67).unwrap();
    assert_eq!(held.1 + held.2, 2 * BAR - 1, "the seam note ends with the brace");
}

#[test]
fn played_tick_walks_back_by_age_and_delay_and_folds_into_the_loop() {
    let map = map();
    // 44.1k: a frame is 1/44100 s; at 120 BPM a second is 1920 ticks.
    let heard = Heard { position: 2 * BAR, now: 10 * SEC, map: &map, delay_frames: 0, sample_rate: 44_100, looped: None };
    // Within a tick: the recorder's arithmetic truncates, and half a
    // second at 44.1k is 959.99… ticks in floating point.
    let near = |got: i64, want: i64, what: &str| assert!((got - want).abs() <= 1, "{what}: {got} vs {want}");
    near(played_tick(&heard, 10 * SEC), 2 * BAR, "now");
    near(played_tick(&heard, 10 * SEC - BEAT_US), 2 * BAR - BEAT, "a beat ago");
    let late = Heard { delay_frames: 22_050, ..heard };
    near(played_tick(&late, 10 * SEC), 2 * BAR - BEAT, "half a second of plugin delay");
    let looped = Heard { position: BAR + 10, looped: Some((BAR, 3 * BAR)), ..heard };
    near(played_tick(&looped, 10 * SEC - BEAT_US), 3 * BAR - BEAT + 10, "round the seam");
    let start = Heard { position: 10, ..heard };
    assert_eq!(played_tick(&start, 10 * SEC - BEAT_US), 0, "never before the song");
}
