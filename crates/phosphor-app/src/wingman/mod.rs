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

pub use pitch::{carried, heard, moved, Heard};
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
}

/// The wingman's memory between frames.
#[derive(Debug, Default)]
pub struct Wingman {
    built: Option<Built>,
    steps: Steps,
    /// How the source is heard, and how far the roll's track carries the
    /// keys pressed on it, this frame.
    heard: Option<Heard>,
    carry: i32,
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

    /// The keys to press to match the source at `tick` — its clips only,
    /// for the roll's cells away from the playhead.
    #[must_use]
    pub fn keys_at(&self, tick: i64) -> u128 {
        self.heard.map_or(0, |heard| self.keys_of(heard, self.steps.sounding(tick)))
    }

    fn keys_of(&self, heard: Heard, sounding: u128) -> u128 {
        moved(heard.of(sounding), -self.carry)
    }

    /// Read the song again for the frame about to be drawn: the roll's
    /// track, its wingman and that wingman's source, at the playhead — or,
    /// stopped, at the roll's cursor while the roll has the keys.
    pub fn follow(&mut self, nav: &NavState, snap: &TransportSnapshot, sample_rate: u32) {
        let Some((dest, source)) = lit_pair(nav) else {
            self.heard = None;
            if self.view.lit {
                self.view = View::default();
                (self.named, self.next_named) = (0, 0);
            }
            return;
        };
        let built = Built { source, edit: nav.undo_stack.edit_id(), cleared: crate::state::note_order::history_cleared(), rate: sample_rate };
        if self.built != Some(built) {
            self.steps = build_steps(nav, source, sample_rate as f32);
            self.built = Some(built);
        }
        let tracks = &nav.tracks;
        let heard = pitch::heard(tracks, &tracks[source]);
        self.heard = Some(heard);
        self.carry = pitch::carried(tracks, &tracks[dest]);

        let tick = reading_tick(nav, snap);
        let (next, written) = self.steps.at(tick);
        // A player at the source's keys is heard too, with its clips.
        let live = if tracks[source].is_midi_target() { nav.live_keys.bits() } else { 0 };
        let sounding = heard.of(written | live);
        self.view.lit = true;
        self.view.keys = moved(sounding, -self.carry);
        self.view.classes = classes(sounding);
        if sounding != self.named {
            self.named = sounding;
            self.view.chord = name(sounding);
        }
        let coming = self.next_set(snap, next, written, tick).map_or(0, |set| heard.of(set));
        if coming != self.next_named {
            self.next_named = coming;
            self.view.next = name(coming);
        }
    }

    /// The next set of pitches the source's clips sound within a beat of
    /// `tick` — round the loop when the playhead is about to go round it.
    fn next_set(&self, snap: &TransportSnapshot, next: usize, now: u128, tick: i64) -> Option<u128> {
        let until = tick + LOOK_AHEAD;
        let wraps = snap.playing && snap.looping && snap.loop_end_ticks > tick && snap.loop_end_ticks < until;
        if !wraps {
            return self.steps.next_after(next, now, until).map(|(_, set)| set);
        }
        if let Some((_, set)) = self.steps.next_after(next, now, snap.loop_end_ticks) {
            return Some(set);
        }
        let first = self.steps.sounding(snap.loop_start_ticks);
        (first != 0 && first != now).then_some(first)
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

/// The source's notes through the song, as it plays them, unmuted.
fn build_steps(nav: &NavState, source: usize, sample_rate: f32) -> Steps {
    let mut notes = Vec::new();
    for clip in nav.tracks[source].clips.iter().filter(|c| c.audio.is_none() && c.sounds()) {
        let end = clip.end_tick();
        for n in nav.played_notes(source, clip, sample_rate).iter().filter(|n| !n.muted) {
            let start = clip.start_tick + n.start_tick;
            notes.push((start, (start + n.duration_ticks).min(end), n.note));
        }
    }
    Steps::build(notes)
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
