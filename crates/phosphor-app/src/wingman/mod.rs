//! The wingman: another track's keys, lit on this track's piano roll.
//!
//! Laying a bass line over chords recorded earlier, the player has to
//! remember what those chords were — and with a pitch shifter on the
//! chord track, the key they hear is not the key that was written. The
//! wingman sits in the MIDI rack of the track being played and watches
//! another, its source: the roll's side keyboard lights the keys that
//! track is sounding, as heard, in a colour of their own, with the chord
//! they make named and the next one named a beat before it comes.
//!
//! It makes no sound and never reaches the audio thread. What the source
//! sounds is worked out here, on the screen's thread: once whenever the
//! song changes, as a step function of the song's ticks over every clip
//! the track plays (through its MIDI rack and chord follow, as playback
//! hears them — see [`steps`]), then read each frame at the playhead by a
//! binary search, the heard pitch shift laid over by a few bit shifts.
//! A frame that changes nothing allocates nothing: the chord is named
//! again only when the notes change.

mod pitch;
pub mod sources;
mod steps;

pub use pitch::{carried, heard, moved, At, Heard};
pub use steps::Steps;

use phosphor_core::transport::{Transport, TransportSnapshot};

use crate::state::{MidiFxType, NavState};

/// The track a wingman lights, by its identity, and what it was called
/// when chosen — so a source that has been deleted can still say which
/// track it was, and be found again if an undo brings it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The track's mixer id.
    pub id: usize,
    /// Its name when chosen: a label, never the key.
    pub name: String,
}

/// How far ahead the next chord is named: a beat, enough to plan the
/// fingering for a change that comes quickly.
pub const LOOK_AHEAD: i64 = Transport::PPQ;

/// What the roll draws this frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    /// A wingman on the roll's track is on and its source is there.
    pub lit: bool,
    /// The keys to press to match what the source sounds, a bit a key.
    pub keys: u128,
    /// What it sounds, as pitch classes in every octave, bit 0 = C.
    pub classes: u16,
    /// The chord it sounds, by name; `None` when nothing sounds.
    pub chord: Option<String>,
    /// The next chord, when it comes within [`LOOK_AHEAD`].
    pub next: Option<String>,
}

/// What the steps were built from: the source, and the song as it stood.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Built {
    source: usize,
    edit: u64,
    cleared: u64,
    rate: u32,
    /// The source's step sequencer, playing, and its live pattern: a
    /// pattern started, stopped or switched is no edit, and changes what
    /// sounds.
    sequencer: Option<(bool, u8)>,
}

/// The wingman's memory between frames.
#[derive(Debug, Default)]
pub struct Wingman {
    built: Option<Built>,
    /// What the source sounds, note for note: the keys lit bright.
    steps: Steps,
    /// The chords it plays, where an arpeggiator turns them into a run of
    /// single notes — the same notes with the arp left out of the rack —
    /// for the name, the soft tones and the rows' tint, so the player sees
    /// the chord while hearing the arp. `None` without an arp: the notes
    /// are the chords.
    harmony: Option<Steps>,
    /// The roll's track and the source, by their places, this frame.
    pair: Option<(usize, usize)>,
    /// This frame's hearing, when nothing automated or swung can change
    /// it along the song: the roll's cells then ask nothing further.
    fixed: Option<(Heard, i32)>,
    view: View,
    /// The notes the names were last made for.
    named: u128,
    next_named: u128,
}

impl Wingman {
    /// This frame's reading.
    #[must_use]
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The chords, as steps: the arp-free reading where there is one.
    fn harmony(&self) -> &Steps {
        self.harmony.as_ref().unwrap_or(&self.steps)
    }

    /// The pitch classes of the chord the source plays at `tick`, as keys
    /// to press — its clips only, heard as the song has its shifters there
    /// — for the roll's cells away from the playhead.
    #[must_use]
    pub fn tones_at(&self, nav: &NavState, tick: i64) -> u16 {
        self.pair.map_or(0, |pair| {
            // Read again at each place only where something moves the
            // shift as the song plays; else this frame's reading holds.
            let hears = match self.fixed {
                Some(fixed) => fixed,
                None => hearing(nav, pair, tick),
            };
            classes(to_press(hears, self.harmony().sounding(tick)))
        })
    }

    /// Read the song again for the frame about to be drawn: the roll's
    /// track, its wingman and that wingman's source, at the playhead — or,
    /// stopped, at the roll's cursor while the roll has the keys.
    pub fn follow(&mut self, nav: &NavState, snap: &TransportSnapshot, sample_rate: u32) {
        self.pair = lit_pair(nav);
        let Some((dest, source)) = self.pair else {
            if self.view.lit {
                self.view = View::default();
                (self.named, self.next_named) = (0, 0);
            }
            return;
        };
        let built = Built {
            source,
            edit: nav.undo_stack.edit_id(),
            cleared: crate::state::note_order::history_cleared(),
            rate: sample_rate,
            sequencer: nav.tracks[source].sequencer.as_deref().map(|s| (s.is_playing(), s.live_slot())),
        };
        if self.built != Some(built) {
            let rack = &nav.tracks[source].midi_fx;
            self.steps = build_steps(nav, source, sample_rate as f32, rack);
            let arped = rack.iter().any(|s| s.is_active() && s.fx_type == MidiFxType::Arp);
            self.harmony = arped.then(|| {
                let unarped: Vec<_> = rack.iter().filter(|s| s.fx_type != MidiFxType::Arp).cloned().collect();
                build_steps(nav, source, sample_rate as f32, &unarped)
            });
            self.built = Some(built);
        }
        let tick = reading_tick(nav, snap);
        let (heard, carry) = hearing(nav, (dest, source), tick);
        let moving = [dest, source].iter().any(|&i| {
            let t = &nav.tracks[i];
            t.automation.any_points() || !t.lfos.is_empty() || t.group.is_some()
        });
        self.fixed = (!moving).then_some((heard, carry));
        // A player at the source's keys is heard too, with its clips.
        let live = if nav.tracks[source].is_midi_target() { nav.live_keys.bits() } else { 0 };
        let notes = self.steps.sounding(tick) | live;
        let (next, chord) = self.harmony().at(tick);
        let chord_heard = heard.of(chord | live);
        self.view.lit = true;
        self.view.keys = to_press((heard, carry), notes);
        self.view.classes = classes(moved(chord_heard, -carry));
        if chord_heard != self.named {
            self.named = chord_heard;
            self.view.chord = name(chord_heard);
        }
        // The next chord as it will be heard when it comes: automation can
        // move a shifter at the change.
        let coming = self.next_set(snap, next, chord, tick).map_or(0, |(at, set)| hearing(nav, (dest, source), at).0.of(set));
        if coming != self.next_named {
            self.next_named = coming;
            self.view.next = name(coming);
        }
    }

    /// The next chord the source's clips play within a beat of `tick`, and
    /// where it begins — round the loop when the playhead is about to go
    /// round it.
    fn next_set(&self, snap: &TransportSnapshot, next: usize, now: u128, tick: i64) -> Option<(i64, u128)> {
        let steps = self.harmony();
        let until = tick + LOOK_AHEAD;
        let wraps = snap.playing && snap.looping && snap.loop_end_ticks > tick && snap.loop_end_ticks < until;
        if !wraps {
            return steps.next_after(next, now, until);
        }
        if let Some(found) = steps.next_after(next, now, snap.loop_end_ticks) {
            return Some(found);
        }
        let first = steps.sounding(snap.loop_start_ticks);
        (first != 0 && first != now).then_some((snap.loop_start_ticks, first))
    }
}

/// The keys to press to match `written`, heard and carried as `hears`
/// says ([`hearing`]).
fn to_press((heard, carry): (Heard, i32), written: u128) -> u128 {
    moved(heard.of(written), -carry)
}

/// How the source of `pair` (the roll's track, the source) is heard at
/// `tick`, and how far the roll's track carries a key pressed on it there:
/// both read as the engine plays their controls at that place in the song.
fn hearing(nav: &NavState, (dest, source): (usize, usize), tick: i64) -> (Heard, i32) {
    let at = pitch::At { tick, seconds: nav.tempo.seconds_at(tick) };
    (pitch::heard(&nav.tracks, &nav.tracks[source], at), pitch::carried(&nav.tracks, &nav.tracks[dest], at))
}

impl NavState {
    /// Frame the roll on the keys the wingman on `tracks[track_idx]` will
    /// light — its source's notes as heard, as the keys to press — so an
    /// empty track opens looking where the chords are rather than at the
    /// octave the roll last sat on. Nothing without a lit wingman there.
    pub fn frame_on_wingman(&mut self, track_idx: usize) {
        let Some(slot) = self.tracks.get(track_idx).and_then(sources::wingman_slot) else { return };
        let Some(source) = self.tracks[track_idx].midi_fx[slot].source.as_ref().filter(|_| !self.tracks[track_idx].midi_fx[slot].bypass) else { return };
        let Some(source) = sources::find(&self.tracks, source).filter(|&s| s != track_idx) else { return };
        let written = self.tracks[source].clips.iter().filter(|c| c.audio.is_none()).flat_map(|c| c.notes.iter()).fold(0u128, |b, n| b | 1u128 << (n.note & 0x7F));
        let keys = to_press(hearing(self, (track_idx, source), 0), written);
        self.clip_view.piano_roll.frame_notes((0..128u8).filter(|&p| keys & 1u128 << p != 0));
    }
}

/// The roll's track and its wingman's live source, by their places, when
/// the roll's track has a wingman switched on and its source is there.
#[must_use]
pub fn lit_pair(nav: &NavState) -> Option<(usize, usize)> {
    let (dest, _) = nav.clip_view_target?;
    let wingman = nav.tracks.get(dest)?.midi_fx.iter().find(|s| s.fx_type == MidiFxType::Wingman && !s.bypass)?;
    let source = sources::find(&nav.tracks, wingman.source.as_ref()?)?;
    (source != dest).then_some((dest, source))
}

/// Where the source is read this frame: the playhead while the song
/// plays; stopped, the roll's cursor while the roll has the keys — what
/// sounds under the note about to be written — else the playhead.
fn reading_tick(nav: &NavState, snap: &TransportSnapshot) -> i64 {
    use crate::state::{ClipViewFocus, Pane};
    let roll = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll;
    match nav.active_clip().filter(|_| roll && !snap.playing) {
        Some(clip) => {
            let pr = &nav.clip_view.piano_roll;
            let count = pr.column_count.max(1) as i64;
            clip.start_tick + pr.column as i64 * clip.content_ticks().max(1) / count
        }
        None => snap.position_ticks,
    }
}

/// The source's notes through the song, as it plays them through `rack`
/// (its own, or its own less a device), unmuted: its clips, and its step
/// sequencer's pattern while it plays.
fn build_steps(nav: &NavState, source: usize, sample_rate: f32, rack: &[crate::state::MidiFxInstance]) -> Steps {
    let mut notes = Vec::new();
    let pattern = sequencer_clip(nav, source);
    for clip in nav.tracks[source].clips.iter().chain(&pattern).filter(|c| c.audio.is_none() && c.sounds()) {
        let end = clip.end_tick();
        for n in nav.played_notes_through(source, clip, sample_rate, rack).iter().filter(|n| !n.muted) {
            let start = clip.start_tick + n.start_tick;
            notes.push((start, (start + n.duration_ticks).min(end), n.note));
        }
    }
    Steps::build(notes)
}

/// The bars past the song's last clip a playing pattern is laid out for:
/// a pattern loops for ever, and the playhead seldom goes far past the
/// music.
const PATTERN_TAIL_BARS: i64 = 16;

/// What a playing step sequencer on `tracks[source]` plays, laid out as
/// one clip from the top of the song — the way the engine anchors it, and
/// the way a MIDI file writes it ([`crate::sequencer::compile::compile_pass`])
/// — over the song's clips and the loop, and a few bars more; each time
/// through compiled where it plays. `None` without one playing.
fn sequencer_clip(nav: &NavState, source: usize) -> Option<crate::state::Clip> {
    use crate::sequencer::compile::compile_pass;
    let sequencer = nav.tracks[source].sequencer.as_deref().filter(|s| s.is_playing())?;
    let (_, length) = compile_pass(sequencer, 0, None);
    if length <= 0 {
        return None;
    }
    let last = nav.tracks.iter().flat_map(|t| t.clips.iter()).map(crate::state::Clip::end_tick).max().unwrap_or(0);
    let end = last.max(nav.loop_editor.end) + PATTERN_TAIL_BARS * 4 * Transport::PPQ;
    let mut events = Vec::new();
    let mut origin = 0;
    while origin < end {
        events.extend(compile_pass(sequencer, origin, None).0);
        origin += length;
    }
    let mut events: Vec<phosphor_core::clip::ClipEvent> = events.into_iter().map(phosphor_core::pattern::PatternEvent::to_clip_event).collect();
    events.sort_by_key(|e| (e.tick, phosphor_core::clip::same_tick_order(e.status)));
    let notes = crate::state::rendered_events_to_notes(events, origin);
    Some(crate::state::Clip::of_notes(0, origin, notes))
}

/// The pitch classes of `pitches`, bit 0 = C.
#[must_use]
pub fn classes(pitches: u128) -> u16 {
    let mut mask = 0u16;
    let mut rest = pitches;
    while rest != 0 {
        mask |= (rest & 0x0FFF) as u16;
        rest >>= 12;
    }
    mask
}

/// The chord `pitches` make, named the house way — `Am7`, `C/E` — or, for
/// fewer than three pitch classes or a shape no name fits, its notes:
/// `A E`. `None` for silence.
#[must_use]
pub fn name(pitches: u128) -> Option<String> {
    use phosphor_core::midi_fx::Heard as Shape;
    if pitches == 0 {
        return None;
    }
    let held = classes(pitches);
    let bass = pitches.trailing_zeros() as u8 % 12;
    let shape = if held.count_ones() >= 3 {
        Shape::recognise(held, bass)
    } else {
        Shape { root: bass, bass, quality: None, tones: held, scale: held }
    };
    Some(crate::chords::heard_name(&shape))
}

#[cfg(test)]
mod tests;
