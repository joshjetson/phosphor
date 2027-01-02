use super::*;

const BAR: i64 = crate::transport::Transport::PPQ * 4;

/// Commit against plain 4/4.
fn commit(buf: &mut RecordBuffer, end_tick: i64) -> Option<MidiClip> {
    buf.commit(end_tick, &crate::tempo_map::TempoMap::default())
}

#[test]
fn record_buffer_captures_events() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 100); // note on
    buf.record(200, 0x80, 60, 0);   // note off
    assert!(buf.is_active());

    let clip = commit(&mut buf, 960).unwrap();
    assert_eq!(clip.events.len(), 2);
    assert_eq!(clip.start_tick, 0);
    // The clip is widened to whole bars, so the grid and quantize have
    // something musically true to measure against.
    assert_eq!(clip.length_ticks, BAR);
    assert!(!buf.is_active());
}

#[test]
fn record_buffer_empty_returns_none() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    assert!(commit(&mut buf, 960).is_none());
}

/// A linear take started mid-bar commits a clip floored to the bar
/// line, with every note keeping its absolute position.
#[test]
fn record_buffer_snaps_a_mid_bar_take_to_the_bar() {
    let mut buf = RecordBuffer::new();
    buf.start(1000); // recording starts mid-bar
    buf.record(1500, 0x90, 60, 100);
    buf.record(1700, 0x80, 60, 0);
    let clip = commit(&mut buf, 2000).unwrap();
    assert_eq!(clip.start_tick, 0, "the clip start was not floored to the bar");
    assert_eq!(clip.length_ticks, BAR, "the clip end was not ceiled to the bar");
    // Absolute position preserved: bar start + event tick = 1500.
    assert_eq!(clip.start_tick + clip.events[0].tick, 1500);
}

/// A note still held when the take commits gets its off written at the
/// clip's end — the raw dangling on used to drone on every playback.
#[test]
fn commit_closes_a_note_still_held() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 100); // never released
    let clip = commit(&mut buf, BAR).unwrap();
    let offs: Vec<_> = clip.events.iter().filter(|e| e.status == 0x80).collect();
    assert_eq!(offs.len(), 1, "the held note was left open");
    // One tick shy of the end — an off AT the end sits outside every
    // [from, to) playback window and would never be delivered.
    assert_eq!(offs[0].tick, BAR - 1, "the off did not land at the clip's end");
}

/// A stab whose on and off land in the same block keeps a playable,
/// visible length — never a one-tick sliver.
#[test]
fn commit_floors_the_shortest_note() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 100);
    buf.record(100, 0x80, 60, 0); // same block, same tick
    let clip = commit(&mut buf, BAR).unwrap();
    let on = clip.events.iter().find(|e| e.status == 0x90).unwrap();
    let off = clip.events.iter().find(|e| e.status == 0x80).unwrap();
    assert!(
        off.tick - on.tick >= RecordBuffer::MIN_NOTE_TICKS,
        "a same-block stab became a {}-tick sliver",
        off.tick - on.tick
    );
}

/// Two ons of one pitch on one tick are one note — the harder hit.
#[test]
fn commit_keeps_one_of_a_doubled_note() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 40);
    buf.record(100, 0x90, 60, 110);
    buf.record(300, 0x80, 60, 0);
    buf.record(300, 0x80, 60, 0);
    let clip = commit(&mut buf, BAR).unwrap();
    let ons: Vec<_> = clip.events.iter().filter(|e| e.status == 0x90).collect();
    assert_eq!(ons.len(), 1, "the doubled note survived");
    assert_eq!(ons[0].data2, 110, "the softer hit won");
}

/// One strike heard twice a few ticks apart — a keyboard on two ports —
/// is one note, whether both releases reached the take or only the
/// first: the copy never hangs on to the next release or the clip's end.
#[test]
fn a_strike_heard_twice_is_one_note_whatever_releases_arrive() {
    for both_releases in [true, false] {
        let mut buf = RecordBuffer::new();
        buf.start(0);
        buf.record(1857, 0x90, 25, 115);
        buf.record(1860, 0x90, 25, 115);
        buf.record(2579, 0x80, 25, 0);
        if both_releases {
            buf.record(2582, 0x80, 25, 0);
        }
        buf.record(5725, 0x90, 25, 110);
        buf.record(5727, 0x90, 25, 110);
        buf.record(6400, 0x80, 25, 0);
        let clip = commit(&mut buf, 4 * BAR).unwrap();
        let snap = ClipSnapshot::from_clip(0, 0, &clip);
        let notes: Vec<_> = snap.notes.iter().map(|n| (n.start_tick, n.duration_ticks)).collect();
        assert_eq!(notes, [(1857, 722), (5725, 675)], "both releases: {both_releases}");
    }
}

/// A key struck again while still held — later than one strike heard
/// twice could be — ends the held note at the new strike: one key, one
/// note at a time, as every DAW records it. A release with nothing held
/// is dropped.
#[test]
fn a_held_key_struck_again_ends_its_note_there() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x80, 64, 0); // a release from before the take
    buf.record(960, 0x90, 60, 90);
    buf.record(1440, 0x90, 60, 100); // a quarter of a second later at 120
    buf.record(1900, 0x80, 60, 0);
    buf.record(1950, 0x80, 60, 0);
    let clip = commit(&mut buf, BAR).unwrap();
    let snap = ClipSnapshot::from_clip(0, 0, &clip);
    let notes: Vec<_> = snap.notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks, n.velocity)).collect();
    assert_eq!(notes, [(60, 960, 480, 90), (60, 1440, 460, 100)]);
}

/// A pad that sends no releases: every hit is a note, in the take played
/// early as in the commit that follows — and a hit heard twice, within
/// moments, is still one.
#[test]
fn a_pad_with_no_releases_keeps_every_hit_played_early_and_committed() {
    let bars = crate::tempo_map::TempoMap::default();
    let mut buf = RecordBuffer::new();
    buf.start(0);
    for at in [0, 480, 960] {
        buf.record(at, 0x99, 36, 110);
    }
    buf.record(962, 0x99, 36, 110); // the third hit heard on a second port
    let (_, mut raw) = buf.take_out(Vec::with_capacity(RecordBuffer::CAPACITY));
    let mut copy = raw.clone();
    playable(&mut raw, 0, BAR, &bars).unwrap();
    let played: Vec<(i64, u8)> = raw.iter().map(|e| (e.tick, e.status & 0xF0)).collect();
    assert_eq!(played, [(0, 0x90), (480, 0x80), (480, 0x90), (960, 0x80), (960, 0x90), (BAR - 1, 0x80)]);
    let clip = commit_take(0, &mut copy, BAR, &bars).unwrap();
    let notes: Vec<_> = ClipSnapshot::from_clip(0, 0, &clip).notes.iter().map(|n| (n.start_tick, n.end_tick())).collect();
    assert_eq!(notes, [(0, 480), (480, 960), (960, BAR - 1)]);
}

/// A key still down when the player stops ends where they stopped, not
/// at the bar line the clip is widened to — under the pedal too.
#[test]
fn a_key_held_through_the_stop_ends_at_the_stop() {
    for pedal in [false, true] {
        let mut buf = RecordBuffer::new();
        buf.start(BAR);
        if pedal {
            buf.record(BAR, 0xB0, 64, 127);
            buf.record(BAR + 100, 0x90, 60, 100);
            buf.record(BAR + 300, 0x80, 60, 0);
        } else {
            buf.record(BAR + 100, 0x90, 60, 100);
        }
        let clip = commit(&mut buf, BAR + 1000).unwrap();
        assert_eq!((clip.start_tick, clip.length_ticks), (BAR, BAR), "the clip is still whole bars");
        let snap = ClipSnapshot::from_clip(0, 0, &clip);
        assert_eq!(snap.notes[0].end_tick(), 1000, "pedal {pedal}: the held note ran on past the stop");
    }
}

/// The performance controllers are captured with the notes; anything
/// with no destination is refused at the door. A key's pressure is
/// kept now — instruments and plugins press a voice with it — but only
/// while its note sounds: with the key up it presses nothing.
#[test]
fn record_captures_controllers_and_refuses_the_rest() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(50, 0xB0, 1, 90);   // mod wheel
    buf.record(60, 0xE0, 0, 64);   // pitch bend
    buf.record(70, 0xD0, 80, 0);   // aftertouch
    buf.record(75, 0xA0, 60, 10);  // poly pressure before C4 is down
    buf.record(80, 0x90, 60, 100);
    buf.record(80, 0xA0, 60, 90);  // poly pressure on C4, at its strike
    buf.record(90, 0xC0, 5, 0);    // program change — nothing plays it
    buf.record(300, 0x80, 60, 0);
    buf.record(400, 0xA0, 60, 20); // after the release
    let clip = commit(&mut buf, BAR).unwrap();
    let kinds: Vec<u8> = clip.events.iter().map(|e| e.status & 0xF0).collect();
    assert!(kinds.contains(&0xB0), "the mod wheel was lost");
    assert!(kinds.contains(&0xE0), "the pitch bend was lost");
    assert!(kinds.contains(&0xD0), "the aftertouch was lost");
    assert!(!kinds.contains(&0xC0), "an event with no destination was kept");
    let pressure: Vec<_> = clip.events.iter().filter(|e| is_key_pressure(e.status)).map(|e| (e.tick, e.data2)).collect();
    assert_eq!(pressure, vec![(80, 90)], "pressure with its key up was kept, or pressed C4 lost");
    // Sorted after the strike it presses.
    let on = clip.events.iter().position(|e| e.status == 0x90).unwrap();
    let at = clip.events.iter().position(|e| is_key_pressure(e.status)).unwrap();
    assert!(at > on, "the pressure reached the instrument before its strike");

    // A note-on at velocity zero is a note-off, normalised so offs can
    // sort before ons by status byte alone.
    buf.start(0);
    buf.record(100, 0x90, 60, 100);
    buf.record(200, 0x90, 60, 0); // running-status note-off
    let clip = commit(&mut buf, BAR).unwrap();
    assert_eq!(
        clip.events.iter().filter(|e| e.status == 0x80).count(),
        1,
        "the velocity-zero off was not honoured"
    );
    let off = clip.events.iter().find(|e| e.status == 0x80).unwrap();
    assert_eq!(off.tick, 200, "the off drifted from where it was played");
}

/// A wheel that moved twice inside one block keeps its final value;
/// separate controller streams never thin each other.
#[test]
fn commit_thins_a_controller_to_its_last_word() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0xB0, 1, 40);
    buf.record(100, 0xB0, 1, 90);  // same tick, later word
    buf.record(100, 0xB0, 7, 120); // a different controller, same tick
    let clip = commit(&mut buf, BAR).unwrap();
    let mod_wheel: Vec<_> = clip
        .events
        .iter()
        .filter(|e| e.status & 0xF0 == 0xB0 && e.data1 == 1)
        .collect();
    assert_eq!(mod_wheel.len(), 1, "the doubled wheel value survived");
    assert_eq!(mod_wheel[0].data2, 90, "the earlier word won");
    assert!(
        clip.events.iter().any(|e| e.status & 0xF0 == 0xB0 && e.data1 == 7),
        "a different controller was thinned away"
    );
}

/// A take's key pressure lands on the notes it pressed — each key its
/// own stream, never thinned by another — and the notes lay it out
/// again exactly as the take played it, after each strike.
#[test]
fn a_takes_key_pressure_rides_its_notes_and_plays_back_the_same() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 100);
    buf.record(100, 0x90, 64, 100);
    buf.record(100, 0xA0, 60, 30);
    buf.record(100, 0xA0, 64, 50); // same tick, another key
    buf.record(200, 0xA0, 64, 70);
    buf.record(200, 0xA0, 64, 80); // same tick, same key: the last word
    buf.record(400, 0x80, 60, 0);
    buf.record(400, 0x80, 64, 0);
    let clip = commit(&mut buf, BAR).unwrap();
    let snap = ClipSnapshot::from_clip(0, 0, &clip);
    assert!(snap.controls.is_empty(), "key pressure was left among the clip's controllers");
    let c4 = snap.notes.iter().find(|n| n.note == 60).unwrap();
    let e4 = snap.notes.iter().find(|n| n.note == 64).unwrap();
    assert_eq!(c4.pressure.points(), &[(0, 30)]);
    assert_eq!(e4.pressure.points(), &[(0, 50), (100, 80)]);
    let mut rebuilt = NoteSnapshot::to_clip_events(&snap.notes, clip.length_ticks);
    sort_clip_events(&mut rebuilt);
    assert_eq!(rebuilt, clip.events, "the notes did not play back what the take played");
    assert!(clip_events_sorted(&clip.events));
}

/// Within a 64th a key's pressure moves its newest point rather than
/// adding one; past it, a new point.
#[test]
fn a_keys_pressure_is_thinned_to_one_point_a_64th() {
    let q = RecordBuffer::PRESSURE_QUANTUM;
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(0, 0x90, 60, 100);
    for (i, value) in (10..20).enumerate() {
        buf.record(i as i64 * 5, 0xA0, 60, value); // ten inside one quantum
    }
    buf.record(q, 0xA0, 60, 99);
    buf.record(BAR / 2, 0x80, 60, 0);
    let clip = commit(&mut buf, BAR).unwrap();
    let points: Vec<_> = clip.events.iter().filter(|e| is_key_pressure(e.status)).map(|e| (e.tick, e.data2)).collect();
    assert_eq!(points, vec![(0, 19), (q, 99)], "the quantum kept more than one point, or lost the last word");
}

/// Four keys leant on at 100 Hz for five minutes cannot fill the take:
/// notes struck at the end of it still record, and the pressure is
/// still there, thinned.
#[test]
fn leaning_on_the_keys_never_crowds_out_the_notes() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    for key in 60..64 {
        buf.record(0, 0x90, key, 100);
    }
    // At 120 bpm, 960 ticks a beat: 10 ms is 19.2 ticks.
    let five_minutes = 5 * 60 * 100;
    for step in 0..five_minutes {
        let tick = (step as f64 * 19.2) as i64;
        for key in 60..64 {
            buf.record(tick, 0xA0, key, (step % 128) as u8);
        }
    }
    let end = (five_minutes as f64 * 19.2) as i64;
    for key in 60..64 {
        buf.record(end, 0x80, key, 0);
    }
    for k in 0..200 {
        buf.record(end + 10 + k * 100, 0x90, 72, 100);
        buf.record(end + 60 + k * 100, 0x80, 72, 0);
    }
    let clip = commit(&mut buf, end + 30_000).unwrap();
    let late = clip.events.iter().filter(|e| e.status == 0x90 && e.data1 == 72).count();
    assert_eq!(late, 200, "the pressure crowded out notes played after it");
    assert!(clip.events.iter().filter(|e| is_key_pressure(e.status)).count() > 1000, "the pressure was thinned away");
}

/// A raw take is playable as it stands: held notes released one tick
/// shy of its end, everything in play order, and nothing allocated.
#[test]
fn a_raw_take_is_made_playable_in_place() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(200, 0x90, 64, 100);
    buf.record(100, 0x90, 60, 100); // walked back by its age: out of order
    buf.record(300, 0x80, 64, 0);
    let (start, mut raw) = buf.take_out(Vec::with_capacity(RecordBuffer::CAPACITY));
    assert_eq!(start, 0);
    assert!(!buf.is_active() && buf.has_list());
    let mut from = None;
    let bars = crate::tempo_map::TempoMap::default();
    let allocations = crate::alloc_count::allocations_during(|| from = playable(&mut raw, 0, BAR, &bars));
    assert_eq!(allocations, 0);
    assert_eq!(from, Some(0));
    let seen: Vec<_> = raw.iter().map(|e| (e.tick, e.status, e.data1)).collect();
    assert_eq!(seen, vec![(100, 0x90, 60), (200, 0x90, 64), (300, 0x80, 64), (BAR - 1, 0x80, 60)]);
    assert!(clip_events_sorted(&raw));
}

/// A pedal still down at the end of a raw take is let up there with the
/// held notes, so playing the take early never leaves the pedal stuck.
#[test]
fn a_raw_take_lets_the_pedal_up_at_its_end() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(0, 0xB0, 64, 127);
    buf.record(100, 0x90, 60, 100);
    buf.record(200, 0x80, 60, 0);
    let (_, mut raw) = buf.take_out(Vec::new());
    playable(&mut raw, 0, BAR, &crate::tempo_map::TempoMap::default()).unwrap();
    let last = raw.last().copied().unwrap();
    assert_eq!((last.tick, last.status, last.data1, last.data2), (BAR - 1, 0xB0, 64, 0), "the pedal was left down");
}

/// However far out of order a take is, putting it in order costs a
/// bounded number of moves: past the budget it is left unplayed.
#[test]
fn putting_a_raw_take_in_order_is_bounded() {
    let n = RecordBuffer::CAPACITY - 200;
    let mut raw: Vec<ClipEvent> = Vec::with_capacity(RecordBuffer::CAPACITY);
    raw.extend((0..n).map(|i| ClipEvent::new((n - i) as i64, 0xB0, 1, 0))); // backwards
    assert_eq!(playable(&mut raw, 0, n as i64 + 10, &crate::tempo_map::TempoMap::default()), None, "a backwards take was sorted at quadratic cost");
    // Each move of the sort puts one pair of events in order, so the pairs
    // it put in order are the moves it made: counted, not timed.
    let moved = n * (n - 1) / 2 - pairs_out_of_order(&raw);
    assert!(moved <= n * SORT_BUDGET_PER_EVENT, "the sort made {moved} moves, past its budget");
}

/// How many pairs of events stand in the wrong order, by tick: a merge
/// sort's count, so a list this long is counted in moments.
fn pairs_out_of_order(events: &[ClipEvent]) -> usize {
    fn count(ticks: &mut [i64]) -> usize {
        if ticks.len() < 2 {
            return 0;
        }
        let mid = ticks.len() / 2;
        let mut out = count(&mut ticks[..mid]) + count(&mut ticks[mid..]);
        let (left, right) = (ticks[..mid].to_vec(), ticks[mid..].to_vec());
        let (mut i, mut j) = (0, 0);
        for slot in ticks.iter_mut() {
            if j == right.len() || (i < left.len() && left[i] <= right[j]) {
                *slot = left[i];
                i += 1;
            } else {
                // Every event still on the left is after this one.
                out += left.len() - i;
                *slot = right[j];
                j += 1;
            }
        }
        out
    }
    count(&mut events.iter().map(|e| e.tick).collect::<Vec<_>>())
}

/// A pass carried on past — no spare list at the wrap — lands as takes of
/// its own: a note held across the line ends with its pass, at full
/// length, instead of pairing with the release in the next.
#[test]
fn a_carried_on_take_lands_one_take_a_pass() {
    let bars = crate::tempo_map::TempoMap::default();
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(0, 0x90, 60, 100);
    buf.record(BAR / 2, 0x90, 64, 100); // held across the wrap
    buf.record(BAR / 4, 0x80, 60, 0);
    assert!(buf.carry_on(BAR, 0));
    buf.record(100, 0x80, 64, 0); // the held note let go in the next pass
    buf.record(BAR / 2, 0x90, 67, 90);
    buf.record(BAR / 2 + 200, 0x80, 67, 0);
    let (start, mut raw) = buf.take_out(Vec::new());
    let clips = commit_passes(start, &mut raw, BAR, &bars);
    assert_eq!(clips.len(), 2, "two passes did not land as two takes");
    let first = ClipSnapshot::from_clip(0, 0, &clips[0]);
    let held = first.notes.iter().find(|n| n.note == 64).unwrap();
    // Held to its pass's end, one tick shy as every held note is.
    assert_eq!((held.start_tick, held.end_tick()), (BAR / 2, BAR - 1), "the note held across the wrap lost its length");
    let second = ClipSnapshot::from_clip(0, 0, &clips[1]);
    assert_eq!(second.notes.iter().map(|n| (n.note, n.start_tick)).collect::<Vec<_>>(), vec![(67, BAR / 2)]);

    // Played early, the take is its last pass only, from that pass's start.
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(10, 0x90, 60, 100);
    buf.carry_on(BAR, 0);
    buf.record(20, 0x90, 62, 100);
    let (start, mut raw) = buf.take_out(Vec::new());
    assert_eq!(playable(&mut raw, start, BAR, &crate::tempo_map::TempoMap::default()), Some(0));
    assert!(raw.iter().all(|e| e.data1 != 60), "an earlier pass was played over the last");
}

/// The snapshot hands the controllers to the UI alongside the notes.
#[test]
fn snapshot_carries_the_controllers() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 100);
    buf.record(300, 0x80, 60, 0);
    buf.record(200, 0xB0, 1, 75);
    let clip = commit(&mut buf, BAR).unwrap();
    let snap = ClipSnapshot::from_clip(0, 0, &clip);
    assert_eq!(snap.notes.len(), 1);
    assert_eq!(snap.controls.len(), 1, "the controller missed the snapshot");
    assert_eq!(snap.controls[0].tick, 200);
    assert_eq!(snap.controls[0].data2, 75);
}

/// The sustain pedal becomes note length at commit: a release under the
/// pedal slides to the pedal-up, the pedal events are consumed, and a
/// note released after the pedal lifted keeps its own timing.
#[test]
fn sustain_pedal_resolves_into_note_lengths() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(0, 0xB0, 64, 127);      // pedal down
    buf.record(100, 0x90, 60, 100);    // note on
    buf.record(300, 0x80, 60, 0);      // released under the pedal
    buf.record(2000, 0xB0, 64, 0);     // pedal up
    buf.record(2500, 0x90, 62, 90);    // second note, pedal already up
    buf.record(2700, 0x80, 62, 0);     // its own release stands
    let clip = commit(&mut buf, BAR).unwrap();

    let off_60 = clip.events.iter().find(|e| e.status == 0x80 && e.data1 == 60).unwrap();
    assert_eq!(off_60.tick, 2000, "the pedalled release did not slide to the pedal-up");
    let off_62 = clip.events.iter().find(|e| e.status == 0x80 && e.data1 == 62).unwrap();
    assert_eq!(off_62.tick, 2700, "an unpedalled release was moved");
    assert!(
        !clip.events.iter().any(|e| e.status & 0xF0 == 0xB0 && e.data1 == 64),
        "the consumed pedal events were kept as data"
    );
}

/// A note held under the pedal into the end of the take rings to the
/// clip's end, exactly like a note held by hand.
#[test]
fn sustain_holds_to_the_end_when_never_lifted() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(0, 0xB0, 64, 127);
    buf.record(100, 0x90, 60, 100);
    buf.record(200, 0x80, 60, 0);
    // pedal never lifts
    let clip = commit(&mut buf, BAR).unwrap();
    let off = clip.events.iter().find(|e| e.status == 0x80 && e.data1 == 60).unwrap();
    // BAR - 1: held to the end, placed where playback can deliver it.
    assert_eq!(off.tick, BAR - 1, "the never-lifted pedal did not hold to the end");
}

/// A downbeat played a hair before the wrap comes out of the old pass
/// and re-strikes at the top of the new one.
#[test]
fn anticipated_downbeats_move_to_the_next_pass() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 100);   // an ordinary note...
    buf.record(300, 0x80, 60, 0);     // ...released long before the wrap
    buf.record(BAR - 50, 0x90, 72, 90); // the anticipated downbeat, still held
    let (carried, count) = buf.take_anticipated(BAR, crate::transport::Transport::PPQ / 8);
    assert_eq!(count, 1, "the anticipated note was not carried");
    assert_eq!(carried[0], (72, 90));

    let clip = commit(&mut buf, BAR).unwrap();
    assert!(
        clip.events.iter().all(|e| e.data1 != 72),
        "the carried note also stayed in the old pass"
    );
    assert_eq!(
        clip.events.iter().filter(|e| e.data1 == 60).count(),
        2,
        "the ordinary note was disturbed"
    );
}

#[test]
fn clip_events_in_range() {
    let clip = MidiClip::new(0, 960, vec![
        ClipEvent::new(0, 0x90, 60, 100),
        ClipEvent::new(240, 0x80, 60, 0),
        ClipEvent::new(480, 0x90, 64, 100),
        ClipEvent::new(720, 0x80, 64, 0),
    ]);

    // First quarter
    let events = clip.events_in_range(0, 240);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].1.data1, 60); // note 60

    // Second quarter
    let events = clip.events_in_range(240, 480);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].1.status, 0x80); // note off

    // Full clip
    let events = clip.events_in_range(0, 960);
    assert_eq!(events.len(), 4);
}

#[test]
fn clip_events_outside_range_excluded() {
    let clip = MidiClip::new(1000, 960, vec![
        ClipEvent::new(100, 0x90, 60, 100),
    ]);

    // Before clip
    let events = clip.events_in_range(0, 500);
    assert_eq!(events.len(), 0);

    // During clip (tick 1100 = local tick 100)
    let events = clip.events_in_range(1000, 1200);
    assert_eq!(events.len(), 1);
}

#[test]
fn clip_snapshot_pairs_notes() {
    let clip = MidiClip::new(0, 960, vec![
        ClipEvent::new(0, 0x90, 60, 100),
        ClipEvent::new(240, 0x80, 60, 0),
        ClipEvent::new(480, 0x90, 64, 80),
        ClipEvent::new(720, 0x80, 64, 0),
    ]);

    let snap = ClipSnapshot::from_clip(0, 0, &clip);
    assert_eq!(snap.notes.len(), 2);
    assert_eq!(snap.notes[0].note, 60);
    assert_eq!(snap.notes[0].start_tick, 0);
    assert_eq!(snap.notes[0].duration_ticks, 240);
    assert_eq!(snap.notes[1].note, 64);
}

#[test]
fn clip_snapshot_closes_pending_notes() {
    let clip = MidiClip::new(0, 960, vec![
        ClipEvent::new(0, 0x90, 60, 100),
        // No note-off — should close at clip end
    ]);

    let snap = ClipSnapshot::from_clip(0, 0, &clip);
    assert_eq!(snap.notes.len(), 1);
    assert_eq!(snap.notes[0].duration_ticks, 960, "the pending note did not close at clip end");
}

#[test]
fn discard_clears_buffer() {
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(100, 0x90, 60, 100);
    buf.discard();
    assert!(!buf.is_active());
    assert!(commit(&mut buf, 960).is_none());
}

#[test]
fn note_snapshot_to_clip_events_round_trip() {
    // Record a clip
    let clip = MidiClip::new(0, 960, vec![
        ClipEvent::new(0, 0x90, 60, 100),
        ClipEvent::new(240, 0x80, 60, 0),
        ClipEvent::new(480, 0x90, 64, 80),
        ClipEvent::new(720, 0x80, 64, 0),
    ]);

    // Convert to snapshots (like the UI receives)
    let snap = ClipSnapshot::from_clip(0, 0, &clip);
    assert_eq!(snap.notes.len(), 2);

    // Convert back to events (like the UI sends after editing)
    let events = NoteSnapshot::to_clip_events(&snap.notes, 960);
    assert_eq!(events.len(), 4); // 2 notes × 2 events each

    // Verify the events are correct
    let note_ons: Vec<_> = events.iter().filter(|e| e.status == 0x90).collect();
    let note_offs: Vec<_> = events.iter().filter(|e| e.status == 0x80).collect();
    assert_eq!(note_ons.len(), 2);
    assert_eq!(note_offs.len(), 2);

    // First note: tick 0, note 60
    assert_eq!(note_ons[0].data1, 60);
    assert_eq!(note_ons[0].tick, 0);
    // Second note: tick 480 exactly — ticks in, ticks out, no rounding.
    assert_eq!(note_ons[1].data1, 64);
    assert_eq!(note_ons[1].tick, 480);
}

#[test]
fn edited_snapshot_produces_different_events() {
    let mut notes = vec![
        NoteSnapshot::new(60, 100, 0, 240),
    ];

    let original = NoteSnapshot::to_clip_events(&notes, 960);
    assert_eq!(original[0].tick, 0); // note on at tick 0

    // Edit: move start to tick 480
    notes[0].start_tick = 480;
    let edited = NoteSnapshot::to_clip_events(&notes, 960);
    assert_eq!(edited[0].tick, 480); // note on at tick 480 now

    // Edit: make it shorter
    notes[0].duration_ticks = 96;
    let shorter = NoteSnapshot::to_clip_events(&notes, 960);
    let off_tick = shorter.iter().find(|e| e.status == 0x80).unwrap().tick;
    assert_eq!(off_tick, 576); // 480 + 96 = 576
}

/// An off at the clip's exact end tick falls outside every [from, to)
/// playback window and is never delivered. Both creation paths — the
/// editor's and the recorder's — must land it one tick shy.
#[test]
fn note_offs_never_sit_on_the_clip_end() {
    // The editor path: a note running to the very end.
    let notes = vec![NoteSnapshot::new(60, 100, 0, 960)];
    let events = NoteSnapshot::to_clip_events(&notes, 960);
    let off = events.iter().find(|e| e.status == 0x80).unwrap();
    assert_eq!(off.tick, 959, "the editor placed an undeliverable off");

    // The recorder path: a key held straight through the stop.
    let mut buf = RecordBuffer::new();
    buf.start(0);
    buf.record(0, 0x90, 64, 100);
    let clip = commit(&mut buf, 960).unwrap();
    let off = clip.events.iter().find(|e| e.status == 0x80).unwrap();
    assert!(
        off.tick < clip.length_ticks,
        "the recorder placed an off at the end: {} of {}",
        off.tick,
        clip.length_ticks
    );
}

/// The window search finds what the full walk found, in a long clip.
#[test]
fn events_between_finds_the_window_by_search() {
    let events: Vec<ClipEvent> = (0..1000).map(|i| ClipEvent::new(i * 10, 0xB0, 1, (i % 128) as u8)).collect();
    let clip = MidiClip::new(500, 10_000, events);
    let got: Vec<i64> = clip.events_between(2_005, 2_055).map(|(t, _)| t).collect();
    assert_eq!(got, vec![2_010, 2_020, 2_030, 2_040, 2_050]);
    assert_eq!(clip.events_between(0, 500).count(), 0);
    assert_eq!(clip.events_between(10_485, 20_000).count(), 1);
}
