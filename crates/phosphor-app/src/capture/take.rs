//! A phrase into a clip: where it goes, by the state of the transport when
//! it was played, and through the recorder's own commit.
//!
//! * **Rolling, loop off** — at the bars it was played over, everything
//!   since the transport last started, up to 64 bars back from the newest.
//! * **Rolling, loop on** — the newest whole lap, folded onto the brace.
//! * **Stopped** — everything since the last three seconds of silence, as a
//!   new clip at the playhead's bar or the next free one, its first note on
//!   the downbeat, at the tempo there.
//!
//! Whatever the case, the events go through [`RecordBuffer`]'s commit: whole
//! bars, the sustain pedal into note length, no note left open, none
//! shorter than a 64th. Record quantize and the merge are the app's, on the
//! way in, as for a recorded pass.
//!
//! A key still down when the phrase ends is let go where it ends: at Space+K
//! for a phrase still being played, at the stop for a rolling phrase whose
//! transport has stopped since — where the recorder would have closed it.

use phosphor_core::clip::{MidiClip, RecordBuffer};
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;

use super::{Phrase, Played};
use crate::state::Clip;
use crate::timeline::place_in_bars;

/// Silence this long — no key down, the pedal up — ends a stopped phrase.
const GAP_MICROS: u64 = 3_000_000;

/// The most bars one capture keeps.
pub const MAX_BARS: i64 = 64;

/// What the song looks like at the moment of Space+K.
#[derive(Debug, Clone, Copy)]
pub struct Song<'a> {
    pub map: &'a TempoMap,
    /// The clips already on the phrase's track.
    pub clips: &'a [Clip],
    pub playhead: i64,
    /// The brace, when the loop is on.
    pub looped: Option<(i64, i64)>,
    /// The clock now, which closes a key still held...
    pub now: u64,
    /// ...and where on the song that is ([`super::played_tick`] of now).
    pub now_tick: i64,
}

/// How the phrase was placed, for the message that says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// At the bars it was played over.
    Played,
    /// The newest lap, into the loop.
    Lap,
    /// A new clip at a bar of its own.
    Placed,
    /// The newest [`MAX_BARS`] of a longer phrase.
    Trimmed,
}

/// A phrase made into a clip, ready to land.
#[derive(Debug, Clone)]
pub struct Take {
    pub clip: MidiClip,
    pub how: How,
}

/// The phrase as a clip, or `None` when nothing in it makes a note.
#[must_use]
pub fn take(phrase: &Phrase, song: &Song<'_>) -> Option<Take> {
    let events = phrase.events.clone();
    if phrase.run == 0 {
        return stopped(events, song);
    }
    let ends = phrase.end.unwrap_or((song.now, song.now_tick));
    // A lap only when the newest note was played inside the brace: a
    // playhead that had not reached the loop yet was playing the song.
    let newest = events.iter().rev().find(|e| e.is_note_on())?.tick;
    match song.looped {
        Some((start, end)) if (start..end).contains(&newest) => lap(events, song.map, ends, (start, end)),
        _ => rolling(events, song.map, ends),
    }
}

fn rolling(mut events: Vec<Played>, map: &TempoMap, (stamp, tick): (u64, i64)) -> Option<Take> {
    close_held(&mut events, stamp, tick);
    let newest = events.last()?.tick;
    let cap = map.bar_start(map.bar_at(newest) - (MAX_BARS - 1));
    let trimmed = events.iter().any(|e| e.is_note_on() && e.tick < cap);
    retain_carrying_pedal(&mut events, |e| e.tick >= cap);
    let start = events.iter().map(|e| e.tick).min()?;
    let end = events.iter().map(|e| e.tick).max()?;
    let clip = commit(start, end, events.iter().map(|e| (e.tick, e)), map)?;
    Some(Take { clip, how: if trimmed { How::Trimmed } else { How::Played } })
}

fn lap(mut events: Vec<Played>, map: &TempoMap, (stamp, tick): (u64, i64), (start, end): (i64, i64)) -> Option<Take> {
    close_held(&mut events, stamp, tick);
    // One brace's length of time back from the last thing played, and only
    // what was played inside the brace — a playhead that ran into the loop
    // from before it played the song first.
    let lap_micros = ((map.seconds_at(end) - map.seconds_at(start)) * 1e6) as u64;
    let last = events.last()?.stamp;
    retain_carrying_pedal(&mut events, |e| e.stamp + lap_micros > last && (start..end).contains(&e.tick));

    // The lap usually starts partway round the brace, so the loop's end
    // passes inside it, and there it is treated as the recorder treats its
    // wrap: a downbeat struck a hair early moves to the top of the loop
    // with its own release ([`RecordBuffer::take_anticipated`]); any other
    // key held over the seam is let go at the brace's end, and the pedal
    // lets go there and goes down again at its start.
    let len = end - start;
    let mut buffer = RecordBuffer::new();
    buffer.start(start);
    let mut hand = Hand::default();
    // Keys let go at the seam, whose own release, after it, is dropped.
    let mut cut = [false; 128];
    let mut prev: Option<i64> = None;
    for e in events {
        if prev.is_some_and(|p| e.tick < p - len / 2) {
            let (early, count) = buffer.take_anticipated(len, RecordBuffer::ANTICIPATION);
            let early = &early[..count];
            for note in hand.down().collect::<Vec<_>>() {
                if let Some(&(_, velocity)) = early.iter().find(|(n, _)| *n == note) {
                    buffer.record(start, 0x90, note, velocity);
                } else {
                    buffer.record(end, 0x80, note, 0);
                    cut[usize::from(note)] = true;
                    hand.lift(note);
                }
            }
            if hand.pedal {
                buffer.record(end, 0xB0, 64, 0);
                buffer.record(start, 0xB0, 64, 127);
            }
        }
        prev = Some(e.tick);
        let note = usize::from(e.data1 & 0x7F);
        if e.is_note_on() {
            cut[note] = false;
        } else if is_off(&e) && std::mem::take(&mut cut[note]) {
            continue;
        }
        hand.play(&e);
        buffer.record(e.tick, e.status, e.data1, e.data2);
    }
    let clip = finish(buffer, end, map)?;
    Some(Take { clip, how: How::Lap })
}

fn stopped(mut events: Vec<Played>, song: &Song<'_>) -> Option<Take> {
    let map = song.map;
    // Where the phrase began: after the last stretch of silence long enough
    // to end one, at or before its newest note.
    let newest = events.iter().rposition(Played::is_note_on)?;
    let mut begin = 0;
    let mut hand = Hand::default();
    let mut quiet_since: Option<u64> = None;
    for (i, e) in events.iter().enumerate().take(newest + 1) {
        if quiet_since.is_some_and(|q| e.stamp.saturating_sub(q) >= GAP_MICROS) {
            begin = i;
        }
        hand.play(e);
        quiet_since = if hand.is_quiet() { quiet_since.or(Some(e.stamp)) } else { None };
    }
    events.drain(..begin);
    close_held(&mut events, song.now, 0);
    let first = events.iter().find(|e| e.is_note_on())?.stamp;

    // The playhead's bar, or the next free one for the phrase's length —
    // measured at the tempo there, then again at the tempo where it lands.
    let here = map.bar_start(map.bar_at(song.playhead.max(0)));
    let (_, span, _) = at_tempo(&events, first, map, here);
    let (at, _) = place_in_bars(song.clips, here, span, map);
    let (ticks, span, cut) = at_tempo(&events, first, map, at);
    let mut placed: Vec<Played> = events.iter().zip(ticks).map(|(e, t)| Played { tick: at + t, ..*e }).collect();
    // What the trim cut off the front, and a wheel turned after the last
    // note was let go, are not the clip's.
    retain_carrying_pedal(&mut placed, |e| (at..=at + span).contains(&e.tick));
    let clip = commit(at, at + span, placed.iter().map(|e| (e.tick, e)), map)?;
    Some(Take { clip, how: if cut { How::Trimmed } else { How::Placed } })
}

/// The phrase in ticks from its first note, at the tempo at `at` — the
/// newest [`MAX_BARS`] of it when it is longer, whole bars cut from the
/// front. Returns each event's tick (negative: cut), the span — to the last
/// note or pedal release, not to a controller moved after them — and
/// whether anything was cut.
fn at_tempo(events: &[Played], first: u64, map: &TempoMap, at: i64) -> (Vec<i64>, i64, bool) {
    let per_micro = map.bpm_at(at) * Transport::PPQ as f64 / 60e6;
    let mut ticks: Vec<i64> =
        events.iter().map(|e| (e.stamp.saturating_sub(first) as f64 * per_micro).round() as i64).collect();
    let end = events
        .iter()
        .zip(&ticks)
        .filter(|(e, _)| matches!(e.status & 0xF0, 0x80 | 0x90) || pedal_of(e).is_some())
        .map(|(_, &t)| t)
        .max()
        .unwrap_or(0);
    let bar = map.bar_at(at);
    let longest = map.bar_start(bar + MAX_BARS) - at;
    let one_bar = (map.bar_start(bar + 1) - at).max(1);
    let cut = if end > longest { (end - longest + one_bar - 1) / one_bar * one_bar } else { 0 };
    for t in &mut ticks {
        *t -= cut;
    }
    (ticks, end - cut, cut > 0)
}

/// The recorder's commit, over `events` placed at their ticks. `None` when
/// what comes out holds no note.
///
/// The clip reaches past its last note-on, whatever `end` says: a note
/// struck on a bar line is that bar's, and a clip that ended on the line
/// would crush it to nothing at its edge.
fn commit<'a>(
    start: i64,
    end: i64,
    events: impl Iterator<Item = (i64, &'a Played)>,
    map: &TempoMap,
) -> Option<MidiClip> {
    let mut buffer = RecordBuffer::new();
    buffer.start(start);
    let mut end = end;
    for (tick, e) in events {
        if e.is_note_on() {
            end = end.max(tick + 1);
        }
        buffer.record(tick, e.status, e.data1, e.data2);
    }
    finish(buffer, end, map)
}

/// A filled buffer committed, kept only when it holds a note.
fn finish(mut buffer: RecordBuffer, end: i64, map: &TempoMap) -> Option<MidiClip> {
    buffer.commit(end, map).filter(|clip| clip.events.iter().any(|e| e.status & 0xF0 == 0x90))
}

/// Close every key still down at the end of the phrase, at `stamp` and
/// `tick`.
fn close_held(events: &mut Vec<Played>, stamp: u64, tick: i64) {
    let mut hand = Hand::default();
    events.iter().for_each(|e| hand.play(e));
    for note in hand.down() {
        events.push(event(stamp, tick, 0x80, note, 0));
    }
}

/// Keep what `keep` says, and if the pedal was down where the kept part
/// begins — pressed in what was cut off — put it down there again, or every
/// note under it would lose its length.
fn retain_carrying_pedal(events: &mut Vec<Played>, keep: impl Fn(&Played) -> bool) {
    let mut pedal = false;
    let first = events.iter().position(|e| {
        let kept = keep(e);
        if !kept {
            pedal = pedal_of(e).unwrap_or(pedal);
        }
        kept
    });
    events.retain(&keep);
    if let (true, Some(at)) = (pedal, first.and(events.first().copied())) {
        events.insert(0, event(at.stamp, at.tick, 0xB0, 64, 127));
    }
}

fn event(stamp: u64, tick: i64, status: u8, data1: u8, data2: u8) -> Played {
    Played { stamp, tick, status, data1, data2, ..Played::default() }
}

/// A note-off, or a note-on at velocity zero, which is one.
fn is_off(e: &Played) -> bool {
    match e.status & 0xF0 {
        0x80 => true,
        0x90 => e.data2 == 0,
        _ => false,
    }
}

/// The sustain pedal, by the recorder's own test.
fn pedal_of(e: &Played) -> Option<bool> {
    RecordBuffer::sustain(e.status, e.data1, e.data2)
}

/// The keys down and the sustain pedal, followed through a phrase. A
/// release for a key not seen going down — struck before the phrase — is
/// passed over.
#[derive(Debug, Clone, Copy)]
struct Hand {
    keys: [bool; 128],
    count: usize,
    pedal: bool,
}

impl Default for Hand {
    fn default() -> Self {
        Self { keys: [false; 128], count: 0, pedal: false }
    }
}

impl Hand {
    fn play(&mut self, e: &Played) {
        if e.is_note_on() && !self.keys[usize::from(e.data1 & 0x7F)] {
            self.keys[usize::from(e.data1 & 0x7F)] = true;
            self.count += 1;
        } else if is_off(e) {
            self.lift(e.data1);
        } else if let Some(down) = pedal_of(e) {
            self.pedal = down;
        }
    }

    fn lift(&mut self, note: u8) {
        let key = &mut self.keys[usize::from(note & 0x7F)];
        if std::mem::take(key) {
            self.count -= 1;
        }
    }

    /// No key down and the pedal up: silence, as far as the hand goes.
    fn is_quiet(&self) -> bool {
        self.count == 0 && !self.pedal
    }

    /// The keys still down, lowest first.
    fn down(&self) -> impl Iterator<Item = u8> + '_ {
        (0..=127u8).filter(|&note| self.keys[usize::from(note)])
    }
}
