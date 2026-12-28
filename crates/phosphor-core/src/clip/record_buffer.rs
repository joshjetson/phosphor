//! The recorder: a take's raw events as they are played, on the audio
//! thread, and the commit that turns them into a clip — off it.
//!
//! The audio thread only ever pushes into room made in advance and, at the
//! end of a pass, swaps the full list out for an empty one
//! ([`RecordBuffer::take_out`]). Everything that sorts, pairs or allocates
//! — [`commit_take`] — runs on the thread that receives the take.

use super::{control_stream, is_key_pressure, same_tick_order, ClipEvent, MidiClip};
use crate::tempo_map::TempoMap;

/// The end of a pass a take carried on past: `tick` is the song tick the
/// pass ended at. See [`RecordBuffer::carry_on`].
const PASS_END: u8 = 0xF0;
/// The start of the pass after it: `tick` is the song tick it starts at,
/// and the events after it count from there.
const PASS_START: u8 = 0xF1;

/// Accumulates MIDI events during recording, then commits to a MidiClip.
pub struct RecordBuffer {
    /// Where the pass being recorded started; the events since its marker
    /// (or all of them) count from here.
    start_tick: i64,
    /// Where the take's first pass started.
    take_start: i64,
    events: Vec<ClipEvent>,
    /// Where in `events` the pass being recorded begins: after the marks
    /// of any pass the take carried on past.
    pass_from: usize,
    active: bool,
    /// Per key, where its newest pressure point sits in `events`, plus one
    /// (zero: none since its strike). See [`RecordBuffer::record`].
    /// Sixteen bits: a take's whole room fits, and a track — which carries
    /// this — travels to the audio thread by value.
    last_pressure: [u16; 128],
    /// How many of `events` are a key's pressure.
    pressure_count: usize,
}

impl Default for RecordBuffer {
    fn default() -> Self { Self::new() }
}

impl RecordBuffer {
    /// The shortest note a take keeps, in ticks — a 64th at 960 PPQ. A stab
    /// whose on and off land in the same audio block would otherwise become
    /// a one-tick note: inaudible on some patches and invisible in the
    /// roll, which reads as a note that vanished.
    pub const MIN_NOTE_TICKS: i64 = 60;

    /// Room for one pass of hard playing *and* a continuous controller
    /// sweep — a held mod-wheel ride lands one event per audio block. The
    /// buffer never grows on the audio thread: allocated once when the
    /// track is built (`AddTrack` is already charged for allocation), full
    /// means the event is dropped.
    pub const CAPACITY: usize = 16384;

    /// The last of [`Self::CAPACITY`] kept for what the end of a pass
    /// writes: [`playable`]'s releases for notes still held (one per key)
    /// and its pedal-up, and [`Self::carry_on`]'s two marks.
    const HELD_ROOM: usize = 160;

    /// The most of a take a key's pressure may fill: half. Past it a key's
    /// pressure only moves its newest point, so however long the keys are
    /// leant on, the other half is always there for notes.
    const PRESSURE_ROOM: usize = Self::CAPACITY / 2;

    /// How close two of a key's pressure points may be, in ticks: a 64th
    /// (31 ms at 120 bpm), under what a hand can change on purpose and
    /// finer than the smoothing every instrument with a pressure input
    /// puts on it. A point inside it moves the newest one instead — the
    /// last word wins, as a controller that moved twice in one block does.
    pub const PRESSURE_QUANTUM: i64 = crate::transport::Transport::PPQ / 16;

    pub fn new() -> Self {
        Self::with_events(Vec::with_capacity(Self::CAPACITY))
    }

    /// A recorder writing into `events` — cleared, its room kept.
    fn with_events(mut events: Vec<ClipEvent>) -> Self {
        events.clear();
        Self { start_tick: 0, take_start: 0, events, pass_from: 0, active: false, last_pressure: [0; 128], pressure_count: 0 }
    }

    /// Begin recording at the given tick position.
    pub fn start(&mut self, tick: i64) {
        self.start_tick = tick;
        self.take_start = tick;
        self.pass_from = 0;
        self.events.clear();
        self.forget_pressure();
        self.active = true;
    }

    fn forget_pressure(&mut self) {
        self.last_pressure = [0; 128];
        self.pressure_count = 0;
    }

    /// Record a MIDI event at the given absolute tick.
    ///
    /// Notes, and the performance controllers an instrument can hear —
    /// control change, pitch bend, channel pressure and a key's own
    /// pressure. The controllers travel with the clip from here on: through
    /// the snapshot, through every edit, into the session file; a key's
    /// pressure travels on its note (see [`crate::note_pressure`]).
    /// Anything else has no destination and is refused at the door.
    ///
    /// A note-on at velocity zero is a note-off — every controller that
    /// runs notes together sends them that way — and it is normalised to
    /// `0x80` so that everything downstream can put offs before ons by
    /// status byte alone.
    ///
    /// A key's pressure is the densest stream there is — every key held,
    /// every block — so it is thinned as it arrives: one point a
    /// [`Self::PRESSURE_QUANTUM`] per key, and never past
    /// [`Self::PRESSURE_ROOM`]; past either, the newest point takes the
    /// value. O(1) per event.
    pub fn record(&mut self, tick: i64, status: u8, data1: u8, data2: u8) {
        if !self.active || !Self::keeps(status) { return; }
        let kind = status & 0xF0;
        let (status, data2) = if kind == 0x90 && data2 == 0 { (0x80, 0) } else { (status, data2) };
        let key = usize::from(data1 & 0x7F);
        let tick = tick - self.start_tick; // stored relative to the take's start
        if kind == 0xA0 {
            // Stored on the first channel: the take rebuilds every note
            // there, and a plugin that knows a note by its channel and key
            // must find the pressure on the same one.
            let newest = self.last_pressure[key] as usize;
            let point = newest.checked_sub(1).filter(|&i| {
                self.events.get(i).is_some_and(|e| is_key_pressure(e.status) && usize::from(e.data1) == key)
            });
            if let Some(i) = point {
                let full = self.pressure_count >= Self::PRESSURE_ROOM;
                if full || tick - self.events[i].tick < Self::PRESSURE_QUANTUM {
                    self.events[i].data2 = data2;
                    return;
                }
            } else if self.pressure_count >= Self::PRESSURE_ROOM {
                return;
            }
            if self.has_room() {
                self.last_pressure[key] = u16::try_from(self.events.len() + 1).unwrap_or(0);
                self.pressure_count += 1;
                self.events.push(ClipEvent::new(tick, 0xA0, data1, data2));
            }
            return;
        }
        if matches!(kind, 0x80 | 0x90) {
            // A strike or a release starts the key's pressure afresh: what
            // came before was its last note's.
            self.last_pressure[key] = 0;
        }
        if self.has_room() {
            self.events.push(ClipEvent::new(tick, status, data1, data2));
        }
    }

    /// Whether one more event fits. Growing here is a heap allocation on
    /// the audio thread, so a full take drops the event — the cap is far
    /// past human playing, and hitting it means something is spraying.
    fn has_room(&self) -> bool {
        self.events.len() < self.events.capacity().saturating_sub(Self::HELD_ROOM)
    }

    /// Whether a take keeps a message with this status: notes, control
    /// change, pitch bend, channel and key pressure — see [`Self::record`].
    #[must_use]
    pub fn keeps(status: u8) -> bool {
        matches!(status & 0xF0, 0x90 | 0x80 | 0xA0 | 0xB0 | 0xE0 | 0xD0)
    }

    /// The sustain pedal: `Some(true)` when this message puts it down,
    /// `Some(false)` up, `None` when it is not the pedal.
    #[must_use]
    pub fn sustain(status: u8, data1: u8, data2: u8) -> Option<bool> {
        (status & 0xF0 == 0xB0 && data1 == 64).then_some(data2 >= 64)
    }

    /// How close together two strikes of one held key are one strike
    /// arriving twice, in seconds: a keyboard heard on two ports delivers
    /// its copy a millisecond or so late, and no hand plays a key again
    /// inside 25 ms. Seconds, not ticks: a 64th is 62 ms at 60 BPM, long
    /// enough to swallow a real trill. See [`commit_take`].
    pub const SAME_STRIKE_SECONDS: f64 = 0.025;

    /// How early a downbeat can be played and still belong to the pass it
    /// was aimed at: a 32nd. See [`Self::take_anticipated`].
    pub const ANTICIPATION: i64 = crate::transport::Transport::PPQ / 8;

    pub fn is_active(&self) -> bool { self.active }
    pub fn start_tick(&self) -> i64 { self.start_tick }

    /// Whether the take holds anything.
    pub fn is_empty(&self) -> bool { self.events.is_empty() }

    /// Whether the recorder has room to record into: none after a take was
    /// handed on with no spare list to take its place.
    pub fn has_list(&self) -> bool { self.events.capacity() > 0 }

    /// How many anticipated notes a wrap can carry over — all ten fingers,
    /// with room to spare. An array, not a `Vec`: this runs on the audio
    /// thread at the loop wrap, where allocating is forbidden.
    pub const MAX_ANTICIPATED: usize = 16;

    /// Take out the note-ons still held within `window` ticks of `end_rel`
    /// — the downbeats a player anticipated. A human leads a downbeat by
    /// ten to thirty milliseconds as a matter of course, and without this
    /// the note lands at the far right edge of the *previous* pass instead
    /// of on beat one of the next. Returns the (note, velocity) pairs and
    /// how many are real, so the caller can re-strike them at the top of
    /// the new pass.
    pub fn take_anticipated(
        &mut self,
        end_rel: i64,
        window: i64,
    ) -> ([(u8, u8); Self::MAX_ANTICIPATED], usize) {
        let mut out = [(0u8, 0u8); Self::MAX_ANTICIPATED];
        let mut count = 0;
        // The pass ending now only: one carried on past is done with.
        let mut i = self.pass_from;
        while i < self.events.len() {
            let e = self.events[i];
            let is_held_on = e.status & 0xF0 == 0x90
                && e.tick >= end_rel - window
                && !self.events[i + 1..]
                    .iter()
                    .any(|o| o.status & 0xF0 == 0x80 && o.data1 == e.data1);
            if is_held_on && count < Self::MAX_ANTICIPATED {
                out[count] = (e.data1, e.data2);
                count += 1;
                self.events.remove(i);
            } else {
                i += 1;
            }
        }
        // Removing shifted the newest points' places; the pass is ending,
        // so they are simply forgotten.
        self.last_pressure = [0; 128];
        (out, count)
    }

    /// Hand the take on: its first pass's start and its raw events, as
    /// recorded, with `spare` — an empty list with room — put in their
    /// place. The recorder stops. O(1): the audio thread's whole share of a
    /// commit.
    pub fn take_out(&mut self, spare: Vec<ClipEvent>) -> (i64, Vec<ClipEvent>) {
        let start = self.take_start;
        let events = std::mem::replace(self, Self::with_events(spare)).events;
        (start, events)
    }

    /// Give a recorder with no list a new one to record into: its place in
    /// the song and whether it is recording are kept.
    pub fn adopt(&mut self, spare: Vec<ClipEvent>) {
        let (start, take_start, active) = (self.start_tick, self.take_start, self.active);
        *self = Self { start_tick: start, take_start, active, ..Self::with_events(spare) };
    }

    /// End the pass at song tick `end_tick` without handing the take on —
    /// there is no spare list to go on into — and record the next pass,
    /// from `next_start`, into the same list. Two marks between them say
    /// where one ends and the next starts, so [`commit_passes`] lands them
    /// as the separate takes they are: a note held across the line ends
    /// with its pass, and each pass is its own undo step. O(1).
    ///
    /// Returns `false`, and carries on unmarked, only when the take is so
    /// full the marks have no room — two passes then land as one.
    pub fn carry_on(&mut self, end_tick: i64, next_start: i64) -> bool {
        let marked = self.events.len() + 2 <= self.events.capacity().saturating_sub(Self::HELD_ROOM / 2);
        if marked {
            self.events.push(ClipEvent::new(end_tick, PASS_END, 0, 0));
            self.events.push(ClipEvent::new(next_start, PASS_START, 0, 0));
            self.start_tick = next_start;
            self.pass_from = self.events.len();
        }
        self.last_pressure = [0; 128];
        marked
    }

    /// Stop recording and return the completed clip — [`commit_take`] on
    /// what the recorder holds. Off the audio thread only: the capture of
    /// what was just played (Space+K) commits this way.
    pub fn commit(&mut self, end_tick: i64, bars: &TempoMap) -> Option<MidiClip> {
        self.active = false;
        self.forget_pressure();
        commit_take(self.take_start, &mut self.events, end_tick, bars)
    }

    /// Discard without committing.
    pub fn discard(&mut self) {
        self.active = false;
        self.events.clear();
        self.pass_from = 0;
        self.forget_pressure();
    }
}

/// Whether a key struck at `at` (ticks from song tick `origin`) while its
/// note struck at `held` still sounds is that same strike arriving again:
/// within [`RecordBuffer::SAME_STRIKE_SECONDS`]. The one rule the commit
/// and the early-played take both keep. Two lookups in the tempo map,
/// nothing allocated.
fn same_strike(bars: &TempoMap, origin: i64, held: i64, at: i64) -> bool {
    bars.seconds_at(origin + at) - bars.seconds_at(origin + held) <= RecordBuffer::SAME_STRIKE_SECONDS
}

/// How far the sort in [`playable`] may move events, per event, before it
/// gives up: far past the few an event is ever walked back over.
pub const SORT_BUDGET_PER_EVENT: usize = 32;

/// A raw take made playable where it stands, for the moments before its
/// commit arrives: its last pass only — a take that carried on past
/// earlier passes plays the one just recorded, from where it started —
/// a release one tick shy of the end for every note still held and a
/// pedal-up if the pedal is still down, and the events in play order.
/// Allocation free — the releases go in the room [`RecordBuffer`] keeps
/// for them — so the audio thread can play a pass it has just recorded
/// from its first tick on.
///
/// Returns where the pass starts, or `None` when it could not be put in
/// order within [`SORT_BUDGET_PER_EVENT`]: then it is not played, and the
/// front end's commit brings it in a moment later.
///
/// The sort is an insertion sort, and short: events are recorded in time
/// order but for the age each one is walked back by, which is never more
/// than `live_midi::MAX_EVENT_AGE_MICROS`, so an event moves past at most
/// the few played inside that window. The budget bounds it whatever the
/// list holds: O(n) in the worst case.
pub fn playable(events: &mut Vec<ClipEvent>, start_tick: i64, end_tick: i64, bars: &TempoMap) -> Option<i64> {
    // The last pass only, its marks and everything before them gone: a
    // move of the events down the list, nothing allocated.
    let mut start = start_tick;
    if let Some(mark) = events.iter().rposition(|e| e.status == PASS_START) {
        start = events[mark].tick;
        events.drain(..=mark);
    }
    let length = (end_tick - start).max(1);
    // One key, one note at a time, by the commit's own rule (see
    // `same_strike`): a key struck again while it is held, within moments,
    // is the same strike heard twice and is dropped; struck later, it ends
    // the held note where it lands — a release written there — and sounds
    // afresh, so a pad that sends no releases keeps every hit. In place,
    // the releases in the room the recorder keeps: nothing allocated.
    let mut held: [Option<i64>; 128] = [None; 128];
    events.retain(|e| {
        let key = usize::from(e.data1 & 0x7F);
        match (e.status & 0xF0, held[key]) {
            (0x90, Some(on)) if same_strike(bars, start, on, e.tick) => false,
            (0x90, _) => {
                held[key] = Some(e.tick);
                true
            }
            (0x80, _) => {
                held[key] = None;
                true
            }
            _ => true,
        }
    });
    let mut down = [false; 128];
    for i in 0..events.len() {
        let e = events[i];
        let key = usize::from(e.data1 & 0x7F);
        match e.status & 0xF0 {
            0x90 => {
                if down[key] && events.len() < events.capacity() {
                    events.push(ClipEvent::note_off(e.tick, e.data1));
                }
                down[key] = true;
            }
            0x80 => down[key] = false,
            _ => {}
        }
    }
    let mut pedal: Option<(i64, bool)> = None;
    for e in events.iter() {
        if let Some(down) = RecordBuffer::sustain(e.status, e.data1, e.data2) {
            if pedal.is_none_or(|(t, _)| e.tick >= t) {
                pedal = Some((e.tick, down));
            }
        }
    }
    // One tick shy of the end: a release at the end itself falls outside
    // every playback window. The wrap has already carried over the notes
    // struck in the last 32nd, so none starts after it.
    let off = (length - 1).max(0);
    for (key, &down) in down.iter().enumerate() {
        if down && events.len() < events.capacity() {
            events.push(ClipEvent::note_off(off, key as u8));
        }
    }
    // A pedal left down would hold every note after the pass too.
    if pedal.is_some_and(|(_, down)| down) && events.len() < events.capacity() {
        events.push(ClipEvent::new(off, 0xB0, 64, 0));
    }
    let order = |e: &ClipEvent| (e.tick, same_tick_order(e.status));
    let mut budget = events.len().saturating_mul(SORT_BUDGET_PER_EVENT);
    for i in 1..events.len() {
        let mut j = i;
        while j > 0 && order(&events[j - 1]) > order(&events[j]) {
            if budget == 0 {
                return None;
            }
            budget -= 1;
            events.swap(j - 1, j);
            j -= 1;
        }
    }
    Some(start)
}

/// A raw take, as [`RecordBuffer::take_out`] hands it on, made the clips
/// of the passes in it: one for a take that ended at its pass's end, one
/// per pass for a take that carried on past some (see
/// [`RecordBuffer::carry_on`]). Passes that recorded nothing make no clip.
pub fn commit_passes(start_tick: i64, events: &mut Vec<ClipEvent>, end_tick: i64, bars: &TempoMap) -> Vec<MidiClip> {
    if !events.iter().any(|e| e.status == PASS_END) {
        return commit_take(start_tick, events, end_tick, bars).into_iter().collect();
    }
    let mut clips = Vec::new();
    let mut pass: Vec<ClipEvent> = Vec::new();
    let mut start = start_tick;
    for e in events.drain(..) {
        match e.status {
            PASS_END => clips.extend(commit_take(start, &mut pass, e.tick, bars)),
            PASS_START => start = e.tick,
            _ => pass.push(e),
        }
    }
    clips.extend(commit_take(start, &mut pass, end_tick, bars));
    clips
}

/// A raw take — `events` in ticks from `start_tick`, as recorded — made a
/// clip, the list left empty with its room. `None` when nothing was
/// recorded.
///
/// The commit is where a raw performance becomes a clip that keeps its
/// promises:
///
/// * **Bars.** The clip is widened to whole bars of the song's map —
///   start floored, end ceiled. A loop take is bar-aligned already, so
///   this only moves a linear take recorded from mid-bar; without it
///   the piano roll's grid and the quantize are both stretched against
///   a fractional length and land every note somewhere musically wrong.
/// * **No held note is left open.** A note still down at the wrap or at
///   stop gets its off written where the take ended — the wrap, or the
///   moment of the stop, not the bar line the clip is widened to: a key
///   held as the player stopped a beat into a bar was not held to the
///   bar's end. The audio clip used to keep the raw dangling on and
///   drone it on every playback until the next panic.
/// * **One key, one note at a time.** A key struck again while it is
///   still held ends its held note there, as every DAW records it; struck
///   again within [`RecordBuffer::SAME_STRIKE_SECONDS`] it is the same
///   strike arriving twice — a keyboard heard on two ports — and stays one
///   note, the harder hit. A release with no note held is dropped.
/// * **No note shorter than a 64th**, and no doubled note: two ons of
///   one pitch on one tick keep the harder hit.
pub fn commit_take(start_tick: i64, events: &mut Vec<ClipEvent>, end_tick: i64, bars: &TempoMap) -> Option<MidiClip> {
    if events.is_empty() {
        return None;
    }

    let snapped_start = bars.bar_start(bars.bar_at(start_tick));
    let shift = start_tick - snapped_start;
    let raw_end = shift + (end_tick - start_tick).max(1);
    let length = bars.bar_at_or_after(snapped_start + raw_end) - snapped_start;

    // Pair the raw stream into notes, one held note a key, held notes
    // closed where the take ended. Controllers ride alongside, untouched
    // but for the shift onto the bar-snapped timeline.
    let mut notes: Vec<(u8, u8, i64, i64)> = Vec::new(); // note, vel, on, off
    let mut pending: Vec<(u8, u8, i64)> = Vec::new();
    let mut controls: Vec<ClipEvent> = Vec::new();
    for e in events.drain(..) {
        let tick = e.tick + shift;
        let held = pending.iter().position(|(n, _, _)| *n == e.data1);
        match (e.status & 0xF0, held) {
            (0x90, Some(pos)) if same_strike(bars, snapped_start, pending[pos].2, tick) => {
                pending[pos].1 = pending[pos].1.max(e.data2);
            }
            (0x90, Some(pos)) => {
                let (note, vel, on) = pending.remove(pos);
                notes.push((note, vel, on, tick));
                pending.push((e.data1, e.data2, tick));
            }
            (0x90, None) => pending.push((e.data1, e.data2, tick)),
            (0x80, Some(pos)) => {
                let (note, vel, on) = pending.remove(pos);
                notes.push((note, vel, on, tick));
            }
            (0x80, None) => {}
            _ => controls.push(ClipEvent { tick, ..e }),
        }
    }
    for (note, vel, on) in pending {
        notes.push((note, vel, on, raw_end));
    }

    // The sustain pedal becomes note length. A pianist's take reads
    // staccato and sounds sustained if the pedal is left as data the
    // roll cannot show; resolving it at commit makes the notes say what
    // the performance meant. Every release that lands while the pedal
    // is down slides to the next pedal-up — or to where the take ended,
    // the pedal still down — and the pedal events themselves are consumed.
    let mut pedal: Vec<(i64, bool)> = controls
        .iter()
        .filter_map(|e| Some((e.tick, RecordBuffer::sustain(e.status, e.data1, e.data2)?)))
        .collect();
    if !pedal.is_empty() {
        pedal.sort_by_key(|&(tick, _)| tick);
        let down_at = |t: i64| -> bool {
            pedal.iter().rev().find(|&&(pt, _)| pt <= t).map(|&(_, d)| d).unwrap_or(false)
        };
        let next_up_after = |t: i64| -> i64 {
            pedal
                .iter()
                .find(|&&(pt, d)| pt > t && !d)
                .map(|&(pt, _)| pt)
                .unwrap_or(raw_end)
        };
        for (_, _, _, off) in &mut notes {
            if *off < length && down_at(*off) {
                *off = next_up_after(*off);
            }
        }
        controls.retain(|e| RecordBuffer::sustain(e.status, e.data1, e.data2).is_none());
    }

    for (_, _, on, off) in &mut notes {
        // `length - 1`, not `length`: an off at the clip's exact end
        // falls outside every [from, to) playback window and is never
        // delivered — see the same rule in `to_clip_events`.
        *off = (*on + RecordBuffer::MIN_NOTE_TICKS).max(*off).min(length - 1).max(*on + 1);
    }

    // Same pitch, same tick: one note, the harder hit.
    notes.sort_by_key(|&(note, vel, on, _)| (on, note, std::cmp::Reverse(vel)));
    notes.dedup_by_key(|&mut (note, _, on, _)| (note, on));

    // Same controller, same tick: the last word wins — a wheel that
    // moved twice inside one block is at its final value. Reversed
    // before the stable sort so that within a tick the newest event
    // leads, which is the one dedup keeps.
    controls.reverse();
    controls.sort_by_key(|e| (control_stream(e), e.tick));
    controls.dedup_by(|a, b| control_stream(a) == control_stream(b) && a.tick == b.tick);

    // A key's pressure belongs to the note it pressed. With no note
    // under it — before the strike, after the release — it presses
    // nothing, and the clip read back onto its notes would drop it, so
    // the take drops it now and plays what its notes will.
    let spans = crate::note_pressure::KeySpans::new(notes.iter().map(|&(note, _, on, off)| (note, on, off)));
    controls.retain(|e| !is_key_pressure(e.status) || spans.owner(e.data1 & 0x7F, e.tick).is_some());

    let mut out = Vec::with_capacity(notes.len() * 2 + controls.len());
    for (note, vel, on, off) in notes {
        out.push(ClipEvent::note_on(on, note, vel, crate::chance::ALWAYS));
        out.push(ClipEvent::note_off(off, note));
    }
    out.extend(controls);
    Some(MidiClip::new(snapped_start, length, out))
}
