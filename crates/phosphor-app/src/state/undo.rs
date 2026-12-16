//! Undo/redo — every change is a step holding the state it replaced.
//!
//! A step stores the touched slice of the project twice: as it was before
//! the change and as it was after. Undo puts `before` back, redo puts
//! `after` back, and the code that applies a slice cannot tell which
//! direction it is working in. That symmetry is the whole design: a change
//! that can be undone can always be redone, and a new kind of change is
//! mapped by capturing its slice — never by writing its inverse by hand,
//! which is how three kinds of redo quietly went missing from the first
//! version of this file.
//!
//! Mapping a mutation is two lines around it:
//!
//! ```ignore
//! let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx });
//! /* ...mutate clips however you like... */
//! nav.commit_undo(before, "move note");
//! ```
//!
//! `commit_undo` captures the same scope again as `after`, drops the step
//! when nothing actually changed — so a gesture that hit a wall does not
//! eat a press of `u` — and pushes it. Steps the recorder commits go
//! through [`NavState::commit_undo_take`] instead, which marks them as
//! takes: the ones undo may peel while the transport is still recording.

use super::{Clip, FxInstance, InstrumentType, NavState, TrackState};

/// Addresses one slice of undoable state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoScope {
    /// A track's entire clip list — notes, positions, lengths, existence.
    ///
    /// The whole list rather than one clip, because the operations that
    /// need more than one are real: a recorded take can absorb every clip
    /// it covers, and undo has to put all of them back at once.
    TrackClips { track_idx: usize },
    /// A whole track, existence included.
    Track { track_idx: usize },
    /// A strip's insert chain — slots, order, bypass switches, parameters.
    /// The bus strips are rows in the same list, so one scope covers a
    /// track's inserts and a bus's alike.
    TrackFx { track_idx: usize },
    /// A track's pre-instrument MIDI effects, and how it follows the chord
    /// track — the stage in front of them.
    TrackMidiFx { track_idx: usize },
    /// Every instrument track's clips at once, and the chord track — the
    /// section clipboard's scope, whose cut and paste land on all tracks
    /// and the chords in one gesture and must come back the same way.
    Song,
    /// A track's clips and its MIDI rack together — the commit gesture,
    /// which prints the rack's output into a clip and bypasses the rack in
    /// the same breath, and must come back the same way.
    ClipsAndMidiFx { track_idx: usize },
    /// An instrument panel's parameter block, patch selectors included.
    SynthParams { track_idx: usize },
    /// A strip's mix position: fader, pan, sends, mute. Not solo — solo is
    /// audition state, like a selection, and undoing an edit should never
    /// un-audition a track. Not arm — that is the transport's business.
    TrackMix { track_idx: usize },
    /// A step sequencer's music — patterns, chain, switch quantize, and the
    /// editing cursors, but never its run state. See
    /// [`crate::sequencer::SeqContent`].
    Sequencer { track_idx: usize },
    /// A sampler's pads, whole: every pad's settings and every layer on
    /// them. See [`StateSlice::Sampler`] for why the whole kit rather than
    /// the one pad being edited.
    Sampler { track_idx: usize },
    /// A sampler's kit and its track's clips together — a chop that lands
    /// its slices and writes the clip that replays them in the same breath,
    /// and must come back the same way: one `u` for both, never a kit
    /// without its clip or a clip playing keys that are empty.
    SamplerAndClips { track_idx: usize },
    /// A sequencer track's child instrument, whole: which instrument sits
    /// in the plugin slot, its entire panel, and the sequencer content —
    /// because swapping a drum machine for a keyboard re-lays the lanes,
    /// and undoing the swap has to bring the lanes back with it.
    SeqChild { track_idx: usize },
    /// A track's name — the one field of a track that renames without
    /// touching anything the audio thread holds.
    TrackName { track_idx: usize },
    /// The song's tempo and signature map, whole — the tempo the `+`/`-`
    /// keys ride and every point on the ruler. Captured as the `Arc` the
    /// screen holds, so a step costs a reference, not a copy.
    Tempo,
    /// Every instrument track's clips, the tempo map and the chord track
    /// together — a section moved or stamped, which carries its notes, its
    /// tempo changes, its signatures, its chords and its name in one
    /// gesture and must come back the same way.
    Arrangement,
    /// Whether a track is frozen, and with what audio. Freezing and
    /// unfreezing are each other's undo; the audio rides along by `Arc`,
    /// so a redo plays it again without rendering anything.
    Frozen { track_idx: usize },
    /// The loop brace's *range*. Its on/off switch is transport state and
    /// stays off the stack: undoing an edit must not stop the loop.
    LoopRange,
    /// The chord track, whole — every chord on the ruler's chord row.
    Chords,
}

/// A captured slice: the scope plus everything that was in it.
#[derive(Debug, Clone)]
pub enum StateSlice {
    TrackClips { track_idx: usize, clips: Vec<Clip> },
    /// `None` means no track lived at this index — which is how one slice
    /// type captures delete (before: some, after: none) and create
    /// (before: none, after: some) without either being a special case.
    Track { track_idx: usize, track: Option<Box<TrackState>> },
    TrackFx { track_idx: usize, chain: Vec<FxInstance> },
    TrackMidiFx {
        track_idx: usize,
        chain: Vec<super::MidiFxInstance>,
        follow: phosphor_core::midi_fx::Follow,
    },
    ClipsAndMidiFx {
        track_idx: usize,
        clips: Vec<Clip>,
        chain: Vec<super::MidiFxInstance>,
        follow: phosphor_core::midi_fx::Follow,
    },
    Song {
        tracks: Vec<(usize, Vec<Clip>)>,
        chords: crate::chords::ChordTrack,
    },
    /// The panel, and the user drum kit a Drum Rack is playing: the kit
    /// knob walks from the machines into the player's own kits, so one turn
    /// of it can change either, and undoing it has to put back both.
    SynthParams {
        track_idx: usize,
        params: Vec<f32>,
        kit: Option<std::sync::Arc<crate::kits::UserKit>>,
    },
    TrackMix {
        track_idx: usize,
        volume: f32,
        pan: f32,
        sends: [f32; 2],
        muted: bool,
        /// An audio track's input: where its signal comes from is as much
        /// the mix as where it goes.
        input: phosphor_core::audio_input::InputChoice,
    },
    /// `None` when the track had no sequencer — captured for completeness,
    /// applied as a no-op, and never produced by the capture sites in
    /// practice: only sequencer edits checkpoint this scope.
    Sequencer { track_idx: usize, content: Option<Box<crate::sequencer::SeqContent>> },
    /// A whole sampler, or `None` when the track had none.
    ///
    /// The whole kit rather than one pad, and it costs almost nothing: the
    /// audio is behind `Arc`s, so a capture clones 88 pads of small numbers
    /// and a handful of pointers, never a sample. Holding the whole kit is
    /// also what makes the buffer-lifetime contract hold — a deleted
    /// layer's buffer stays referenced by this step for as long as the step
    /// lives, so the audio thread's own drop can never be the last one.
    Sampler { track_idx: usize, sampler: Option<Box<crate::sampler::SamplerState>> },
    SamplerAndClips {
        track_idx: usize,
        sampler: Option<Box<crate::sampler::SamplerState>>,
        clips: Vec<Clip>,
    },
    SeqChild {
        track_idx: usize,
        instrument: Option<InstrumentType>,
        params: Vec<f32>,
        content: Option<Box<crate::sequencer::SeqContent>>,
    },
    TrackName { track_idx: usize, name: String },
    Tempo { map: std::sync::Arc<phosphor_core::tempo_map::TempoMap> },
    Arrangement {
        tracks: Vec<(usize, Vec<Clip>)>,
        map: std::sync::Arc<phosphor_core::tempo_map::TempoMap>,
        chords: crate::chords::ChordTrack,
    },
    /// `None` when no group stands at `at`. Its tracks are the `held` rows
    /// right under it — a count, not identities, because a group that
    /// comes back comes back with a new mixer id.
    TrackGroup { at: usize, strip: Option<Box<TrackState>>, held: usize },
    /// A track's frozen audio, and its arm: freezing disarms a track (a
    /// frozen track records nothing), so undoing the freeze arms it again.
    Frozen { track_idx: usize, frozen: Option<crate::freeze::Frozen>, armed: bool },
    LoopRange { start: i64, end: i64 },
    Chords { track: crate::chords::ChordTrack },
    /// Several slices that change together, applied in order — a gesture
    /// that makes many tracks at once (a MIDI file's import) and must come
    /// back as one press of `u`. Built by hand for
    /// [`NavState::push_undo_step`], never captured: removals go highest
    /// index first so that taking one track out does not move the next.
    Group(Vec<StateSlice>),
}

impl StateSlice {
    /// Clone the current contents of `scope` out of the navigation state.
    ///
    /// A track or a chain is taken with its plugins' state read from the
    /// live plugins, here, in the one place every step is captured: undoing
    /// it rebuilds those plugins from what it kept, and a knob turned since
    /// the last save must come back turned. It is taken without the renders
    /// the loops in it follow the tempo with: those are rebuilt from the
    /// settings a step does keep, and held here they would pile up a buffer
    /// per tempo change in history (see [`crate::stretch::follow::forget`]).
    pub fn capture(nav: &NavState, scope: UndoScope) -> Self {
        let mut slice = Self::capture_whole(nav, scope);
        slice.forget_follows();
        slice
    }

    fn forget_follows(&mut self) {
        use crate::stretch::follow::{forget, forget_in_clips, forget_in_sampler};
        match self {
            Self::TrackClips { clips, .. } | Self::ClipsAndMidiFx { clips, .. } => forget_in_clips(clips),
            Self::Song { tracks, .. } | Self::Arrangement { tracks, .. } => {
                tracks.iter_mut().for_each(|(_, clips)| forget_in_clips(clips));
            }
            Self::Track { track: Some(track), .. } | Self::TrackGroup { strip: Some(track), .. } => forget(track),
            Self::Sampler { sampler: Some(sampler), .. } => forget_in_sampler(sampler),
            Self::SamplerAndClips { sampler, clips, .. } => {
                if let Some(sampler) = sampler {
                    forget_in_sampler(sampler);
                }
                forget_in_clips(clips);
            }
            Self::Group(slices) => slices.iter_mut().for_each(Self::forget_follows),
            _ => {}
        }
    }

    fn capture_whole(nav: &NavState, scope: UndoScope) -> Self {
        match scope {
            UndoScope::TrackClips { track_idx } => Self::TrackClips {
                track_idx,
                clips: nav.tracks.get(track_idx).map(|t| t.clips.clone()).unwrap_or_default(),
            },
            UndoScope::Track { track_idx } => Self::Track {
                track_idx,
                track: nav.tracks.get(track_idx).map(|t| Box::new(t.with_plugins_read())),
            },
            UndoScope::TrackFx { track_idx } => Self::TrackFx {
                track_idx,
                chain: nav
                    .tracks
                    .get(track_idx)
                    .map(|t| {
                        let mut chain = t.fx_chain.clone();
                        super::track::refresh_chain(&mut chain);
                        chain
                    })
                    .unwrap_or_default(),
            },
            UndoScope::TrackMidiFx { track_idx } => Self::TrackMidiFx {
                track_idx,
                chain: nav.tracks.get(track_idx).map(|t| t.midi_fx.clone()).unwrap_or_default(),
                follow: nav.tracks.get(track_idx).map(|t| t.follow).unwrap_or_default(),
            },
            UndoScope::Song => Self::Song { tracks: song_clips(nav), chords: nav.chords.clone() },
            UndoScope::Arrangement => Self::Arrangement {
                tracks: song_clips(nav),
                map: std::sync::Arc::clone(&nav.tempo),
                chords: nav.chords.clone(),
            },
            UndoScope::Frozen { track_idx } => Self::Frozen {
                track_idx,
                frozen: nav.tracks.get(track_idx).and_then(|t| t.frozen.clone()),
                armed: nav.tracks.get(track_idx).is_some_and(|t| t.armed),
            },
            UndoScope::ClipsAndMidiFx { track_idx } => Self::ClipsAndMidiFx {
                track_idx,
                clips: nav.tracks.get(track_idx).map(|t| t.clips.clone()).unwrap_or_default(),
                chain: nav.tracks.get(track_idx).map(|t| t.midi_fx.clone()).unwrap_or_default(),
                follow: nav.tracks.get(track_idx).map(|t| t.follow).unwrap_or_default(),
            },
            UndoScope::SynthParams { track_idx } => Self::SynthParams {
                track_idx,
                params: nav.tracks.get(track_idx).map(|t| t.synth_params.clone()).unwrap_or_default(),
                kit: nav.tracks.get(track_idx).and_then(|t| t.kit.clone()),
            },
            UndoScope::TrackMix { track_idx } => {
                let track = nav.tracks.get(track_idx);
                Self::TrackMix {
                    track_idx,
                    volume: track.map(|t| t.volume).unwrap_or(1.0),
                    pan: track.map(|t| t.pan).unwrap_or(0.0),
                    sends: track.map(|t| t.sends).unwrap_or([0.0; 2]),
                    muted: track.map(|t| t.muted).unwrap_or(false),
                    input: track.map(|t| t.input).unwrap_or_default(),
                }
            }
            UndoScope::Sequencer { track_idx } => Self::Sequencer {
                track_idx,
                content: nav
                    .tracks
                    .get(track_idx)
                    .and_then(|t| t.sequencer.as_ref())
                    .map(|s| Box::new(s.content())),
            },
            UndoScope::Sampler { track_idx } => Self::Sampler {
                track_idx,
                sampler: nav
                    .tracks
                    .get(track_idx)
                    .and_then(|t| t.sampler.clone()),
            },
            UndoScope::SamplerAndClips { track_idx } => Self::SamplerAndClips {
                track_idx,
                sampler: nav.tracks.get(track_idx).and_then(|t| t.sampler.clone()),
                clips: nav.tracks.get(track_idx).map(|t| t.clips.clone()).unwrap_or_default(),
            },
            UndoScope::SeqChild { track_idx } => {
                let track = nav.tracks.get(track_idx);
                Self::SeqChild {
                    track_idx,
                    instrument: track.and_then(|t| t.instrument_type),
                    params: track.map(|t| t.synth_params.clone()).unwrap_or_default(),
                    content: track
                        .and_then(|t| t.sequencer.as_ref())
                        .map(|s| Box::new(s.content())),
                }
            }
            UndoScope::TrackName { track_idx } => Self::TrackName {
                track_idx,
                name: nav.tracks.get(track_idx).map(|t| t.name.clone()).unwrap_or_default(),
            },
            UndoScope::Tempo => Self::Tempo { map: std::sync::Arc::clone(&nav.tempo) },
            UndoScope::LoopRange => Self::LoopRange {
                start: nav.loop_editor.start,
                end: nav.loop_editor.end,
            },
            UndoScope::Chords => Self::Chords { track: nav.chords.clone() },
        }
    }

    pub fn scope(&self) -> UndoScope {
        match self {
            Self::TrackClips { track_idx, .. } => UndoScope::TrackClips { track_idx: *track_idx },
            Self::Track { track_idx, .. } => UndoScope::Track { track_idx: *track_idx },
            Self::TrackFx { track_idx, .. } => UndoScope::TrackFx { track_idx: *track_idx },
            Self::TrackMidiFx { track_idx, .. } => {
                UndoScope::TrackMidiFx { track_idx: *track_idx }
            }
            Self::ClipsAndMidiFx { track_idx, .. } => {
                UndoScope::ClipsAndMidiFx { track_idx: *track_idx }
            }
            Self::Song { .. } => UndoScope::Song,
            Self::SynthParams { track_idx, .. } => UndoScope::SynthParams { track_idx: *track_idx },
            Self::TrackMix { track_idx, .. } => UndoScope::TrackMix { track_idx: *track_idx },
            Self::Sequencer { track_idx, .. } => UndoScope::Sequencer { track_idx: *track_idx },
            Self::Sampler { track_idx, .. } => UndoScope::Sampler { track_idx: *track_idx },
            Self::SamplerAndClips { track_idx, .. } => {
                UndoScope::SamplerAndClips { track_idx: *track_idx }
            }
            Self::SeqChild { track_idx, .. } => UndoScope::SeqChild { track_idx: *track_idx },
            Self::TrackName { track_idx, .. } => UndoScope::TrackName { track_idx: *track_idx },
            Self::Tempo { .. } => UndoScope::Tempo,
            Self::Arrangement { .. } => UndoScope::Arrangement,
            Self::Frozen { track_idx, .. } => UndoScope::Frozen { track_idx: *track_idx },
            Self::LoopRange { .. } => UndoScope::LoopRange,
            Self::Chords { .. } => UndoScope::Chords,
            // A group is never re-captured, so its scope is only ever asked
            // by the fold check, which a hand-built step never reaches. Its
            // first member's is the honest answer to give.
            Self::Group(slices) => slices.first().map_or(UndoScope::Song, Self::scope),
            // Grouping and ungrouping are hand-built steps, each the other's
            // undo, never captured by scope and never folded: the song is
            // the scope they touch.
            Self::TrackGroup { .. } => UndoScope::Song,
        }
    }

    /// Whether two captures of the same scope hold the same state.
    ///
    /// Clip and insert slices can answer: they are plain data (an
    /// [`FxInstance`]'s equality already knows to ignore its meter). A track
    /// slice says "changed" unconditionally — every operation that captures
    /// one really does create or delete a track, and a false "changed" costs
    /// one harmless step where a false "unchanged" would eat one.
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::TrackClips { track_idx: a, clips: ca },
                Self::TrackClips { track_idx: b, clips: cb },
            ) => a == b && ca == cb,
            (
                Self::TrackFx { track_idx: a, chain: ca },
                Self::TrackFx { track_idx: b, chain: cb },
            ) => a == b && ca == cb,
            (
                Self::TrackMidiFx { track_idx: a, chain: ca, follow: fa },
                Self::TrackMidiFx { track_idx: b, chain: cb, follow: fb },
            ) => a == b && ca == cb && fa == fb,
            (
                Self::ClipsAndMidiFx { track_idx: a, clips: la, chain: ca, follow: fa },
                Self::ClipsAndMidiFx { track_idx: b, clips: lb, chain: cb, follow: fb },
            ) => a == b && la == lb && ca == cb && fa == fb,
            (Self::Song { tracks: a, chords: ca }, Self::Song { tracks: b, chords: cb }) => a == b && ca == cb,
            (Self::Chords { track: a }, Self::Chords { track: b }) => a == b,
            // A kit by its identity: two captures of one kit are the same
            // kit, and its pads are never walked to find that out.
            (
                Self::SynthParams { track_idx: a, params: pa, kit: ka },
                Self::SynthParams { track_idx: b, params: pb, kit: kb },
            ) => a == b && pa == pb && ka.as_ref().map(|k| k.id) == kb.as_ref().map(|k| k.id),
            (
                Self::TrackMix {
                    track_idx: a, volume: va, pan: pa, sends: sa, muted: ma, input: ia,
                },
                Self::TrackMix {
                    track_idx: b, volume: vb, pan: pb, sends: sb, muted: mb, input: ib,
                },
            ) => a == b && va == vb && pa == pb && sa == sb && ma == mb && ia == ib,
            (
                Self::Sequencer { track_idx: a, content: ca },
                Self::Sequencer { track_idx: b, content: cb },
            ) => a == b && ca == cb,
            (
                Self::Sampler { track_idx: a, sampler: sa },
                Self::Sampler { track_idx: b, sampler: sb },
            ) => a == b && sa == sb,
            (
                Self::SamplerAndClips { track_idx: a, sampler: sa, clips: ca },
                Self::SamplerAndClips { track_idx: b, sampler: sb, clips: cb },
            ) => a == b && sa == sb && ca == cb,
            (
                Self::SeqChild { track_idx: a, instrument: ia, params: pa, content: ca },
                Self::SeqChild { track_idx: b, instrument: ib, params: pb, content: cb },
            ) => a == b && ia == ib && pa == pb && ca == cb,
            (
                Self::TrackName { track_idx: a, name: na },
                Self::TrackName { track_idx: b, name: nb },
            ) => a == b && na == nb,
            (Self::Tempo { map: a }, Self::Tempo { map: b }) => a == b,
            (
                Self::Arrangement { tracks: ta, map: ma, chords: ca },
                Self::Arrangement { tracks: tb, map: mb, chords: cb },
            ) => ta == tb && ma == mb && ca == cb,
            (Self::TrackGroup { at: a, strip: sa, held: ha }, Self::TrackGroup { at: b, strip: sb, held: hb }) => {
                a == b && sa.is_some() == sb.is_some() && ha == hb
            }
            (
                Self::Frozen { track_idx: a, frozen: fa, armed: ra },
                Self::Frozen { track_idx: b, frozen: fb, armed: rb },
            ) => a == b && fa == fb && ra == rb,
            (
                Self::LoopRange { start: sa, end: ea },
                Self::LoopRange { start: sb, end: eb },
            ) => sa == sb && ea == eb,
            (Self::Group(a), Self::Group(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same_as(b))
            }
            _ => false,
        }
    }
}

/// Every instrument track's clips, by index — what the section clipboard
/// and the arranging moves land on.
fn song_clips(nav: &NavState) -> Vec<(usize, Vec<Clip>)> {
    nav.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.mixer_id.is_some())
        .map(|(i, t)| (i, t.clips.clone()))
        .collect()
}

/// Names the continuous control a step came from, so that a sweep — forty
/// presses of `l` on one knob — folds into one step instead of forty.
///
/// The grain is the *panel or control group*, not the single parameter, on
/// purpose: some single gestures write two parameters at once (switching a
/// compressor off auto-makeup seeds the manual makeup from it), and two
/// steps for one keypress means undo lands on a state the player never saw.
/// The cost is that two different knobs on the same slot touched within the
/// window merge too, which reads as "undo my last burst of tweaking".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoGesture {
    /// One effect slot's controls.
    FxSlot { track_idx: usize, slot: usize },
    /// One MIDI-effect slot's controls.
    MidiFxSlot { track_idx: usize, slot: usize },
    /// An instrument panel's controls.
    SynthPanel { track_idx: usize },
    /// A strip's fader.
    Fader { track_idx: usize },
    /// A strip's pan or one of its sends.
    Routing { track_idx: usize },
    /// A sequencer's grid and knobs.
    Sequencer { track_idx: usize },
    /// A pad's controls, and the controls of the layers on it. The whole
    /// panel is one gesture, the way an effect slot's is: a player nudging
    /// the decay and then the level has made one adjustment to one pad, and
    /// one `u` should put both back.
    SamplerPad { track_idx: usize, pad: usize },
    /// A zone's brace. Anchored on the edge that is *not* moving, so a run
    /// of presses on one edge folds into one step and a run on the other
    /// one does not join it — two edges are two decisions.
    SamplerZone { track_idx: usize, anchor: usize },
    /// The knob that walks a sequencer's child instrument list. Its own
    /// gesture, so a flick through five instruments is one step back to
    /// the one the player left — and never folds into a pattern sweep.
    ChildSwap { track_idx: usize },
    /// Drawing on an automation lane — a whole sweep across columns folds
    /// into one step, so one `u` lifts the curve back to where it began.
    Automation { track_idx: usize },
    /// Riding note velocities in the editor — held presses fold, so one
    /// `u` puts the dynamics back where the ride began.
    Velocity { track_idx: usize },
    /// The transport's tempo.
    Tempo,
    /// The loop brace.
    LoopRange,
    /// One audio clip's gain.
    ClipGain { track_idx: usize, clip_idx: usize },
    /// One audio clip's own tempo, nudged.
    ClipTempo { track_idx: usize, clip_idx: usize },
}

/// How long a gesture stays open: a commit with the same gesture inside
/// this window folds into the step before it.
const GESTURE_WINDOW: std::time::Duration = std::time::Duration::from_millis(500);

/// One undoable change.
#[derive(Debug, Clone)]
pub struct UndoStep {
    pub before: StateSlice,
    pub after: StateSlice,
    /// What the status bar calls this change — "draw note", "delete clip",
    /// "take". Named at the call site, printed by undo and redo alike.
    pub label: &'static str,
    /// True when the recorder committed this step. While the transport is
    /// recording, `u` peels takes and only takes — it must not reach past
    /// the recording and eat an edit made before it.
    pub is_take: bool,
    /// The continuous control this step came from, for steps that are part
    /// of a sweep. `None` for discrete edits, which never fold into
    /// anything — and for a step undo or redo has passed over, whose sweep
    /// is over: see [`UndoStack::pop_undo`].
    gesture: Option<UndoGesture>,
    /// When the step was made, or last moved by the sweep folding into it:
    /// the gesture window's clock, and the age the undo history shows.
    pub at: std::time::Instant,
    /// Which state of the song this step leaves it in, unique for the life
    /// of the stack — see [`UndoStack::is_changed`]. Given by the stack.
    id: u64,
}

impl NavState {
    /// Capture `scope` before mutating it. Pair with [`Self::commit_undo`].
    #[must_use]
    pub fn undo_checkpoint(&self, scope: UndoScope) -> StateSlice {
        StateSlice::capture(self, scope)
    }

    /// Push the step for a mutation that already happened. A no-op when the
    /// scope holds exactly what the checkpoint saw.
    pub fn commit_undo(&mut self, before: StateSlice, label: &'static str) {
        self.commit_step(before, label, false);
    }

    /// [`Self::commit_undo`], marked as a recorded take.
    pub fn commit_undo_take(&mut self, before: StateSlice) {
        self.commit_step(before, "take", true);
    }

    fn commit_step(&mut self, before: StateSlice, label: &'static str, is_take: bool) {
        let after = StateSlice::capture(self, before.scope());
        if before.same_as(&after) {
            return;
        }
        self.undo_stack.push(UndoStep::new(before, after, label, is_take, None));
    }

    /// [`Self::commit_undo`] for a continuous control: successive commits
    /// with the same gesture inside [`GESTURE_WINDOW`] fold into one step,
    /// so a sweep is one press of `u`, not one per tick of the knob.
    ///
    /// The fold keeps the first commit's `before` — the state the sweep
    /// started from — and takes the newest `after`. A sweep that comes all
    /// the way back to where it began dissolves: the step is dropped rather
    /// than left as a change that changes nothing.
    pub fn commit_undo_coalesced(
        &mut self,
        before: StateSlice,
        label: &'static str,
        gesture: UndoGesture,
    ) {
        let after = StateSlice::capture(self, before.scope());
        if before.same_as(&after) {
            return;
        }
        let now = std::time::Instant::now();
        if let Some(top) = self.undo_stack.top_mut() {
            if let Some(key) = top.gesture {
                // The scope check is belt and braces: gesture keys carry
                // their scope in practice, but a fold across two different
                // slices would weld half of one change onto half of another.
                if key == gesture
                    && now.duration_since(top.at) <= GESTURE_WINDOW
                    && top.before.scope() == before.scope()
                {
                    top.after = after;
                    top.at = now;
                    if top.before.same_as(&top.after) {
                        self.undo_stack.drop_top();
                    } else {
                        // A different state from the one the step left
                        // before the fold — which a save may have marked.
                        self.undo_stack.renew_top();
                    }
                    return;
                }
            }
        }
        self.undo_stack.push(UndoStep::new(before, after, label, false, Some(gesture)));
    }

    /// Push a step whose two sides the caller built by hand.
    ///
    /// For changes to a track's *existence*. The checkpoint/commit pair
    /// cannot capture those: after a delete, re-capturing the same index
    /// would photograph whichever track slid into the gap, and the step
    /// would redo into the wrong track. Deleting and creating construct
    /// their `Some`/`None` sides explicitly instead.
    pub fn push_undo_step(&mut self, before: StateSlice, after: StateSlice, label: &'static str) {
        self.undo_stack.push(UndoStep::new(before, after, label, false, None));
    }
}

impl UndoStep {
    /// A step made now. Its id is the stack's to give.
    fn new(
        before: StateSlice,
        after: StateSlice,
        label: &'static str,
        is_take: bool,
        gesture: Option<UndoGesture>,
    ) -> Self {
        Self { before, after, label, is_take, gesture, at: std::time::Instant::now(), id: 0 }
    }
}

/// Undo/redo stack.
///
/// It also answers whether the song has changed since it was last saved
/// or opened: every step pushed gets an id of its own, the song's state is
/// the id of the step on top (none, after a load), and a save remembers
/// that id. Undoing back to the saved state is "unchanged" again; a new
/// edit after an undo is a new id, so a different song with the same
/// number of steps never passes for the saved one. Only what is on the
/// stack counts — solo, arm and the like are audition, not the song.
#[derive(Debug, Default)]
pub struct UndoStack {
    undo: Vec<UndoStep>,
    redo: Vec<UndoStep>,
    /// The id the next step gets; ids start at 1, so 0 is "no step".
    last_id: u64,
    /// The state that was saved or opened.
    saved: u64,
    /// Whether steps have fallen off the far end since the song was opened:
    /// the bottom of the undo history is then not the song as opened.
    trimmed: bool,
}

impl UndoStack {
    /// How much history is kept. Old steps fall off the far end.
    const MAX: usize = 100;

    pub fn new() -> Self {
        Self::default()
    }

    /// Push a new step. Clears the redo stack (new timeline branch).
    pub fn push(&mut self, mut step: UndoStep) {
        self.last_id += 1;
        step.id = self.last_id;
        self.undo.push(step);
        self.redo.clear();
        self.trim();
    }

    /// Push to undo stack WITHOUT clearing redo (used during redo). A
    /// redone step's sweep is over, as an undone one's is.
    pub fn push_undo_only(&mut self, mut step: UndoStep) {
        step.gesture = None;
        self.undo.push(step);
        self.trim();
    }

    /// Let the oldest step fall off the far end once there are too many.
    fn trim(&mut self) {
        if self.undo.len() > Self::MAX {
            self.undo.remove(0);
            self.trimmed = true;
        }
    }

    /// Pop the last step (for undoing).
    ///
    /// The step it uncovers is closed to folding: a knob touched right
    /// after an undo is a new change, not more of the sweep underneath. A
    /// fold never clears redo, so folding into the uncovered step would
    /// leave a redo that puts back a song which no longer exists.
    pub fn pop_undo(&mut self) -> Option<UndoStep> {
        let step = self.undo.pop();
        if let Some(top) = self.undo.last_mut() {
            top.gesture = None;
        }
        step
    }

    /// The newest step, for a gesture deciding whether to fold into it.
    fn top_mut(&mut self) -> Option<&mut UndoStep> {
        self.undo.last_mut()
    }

    /// Drop the newest step without touching redo — for a sweep that came
    /// all the way back to its own starting point.
    fn drop_top(&mut self) {
        self.undo.pop();
    }

    /// Give the newest step a fresh id: a fold changed where it leaves
    /// the song.
    fn renew_top(&mut self) {
        self.last_id += 1;
        if let Some(top) = self.undo.last_mut() {
            top.id = self.last_id;
        }
    }

    /// The song's state, as the id of the step that made it.
    fn state(&self) -> u64 {
        self.undo.last().map_or(0, |s| s.id)
    }

    /// Remember the song as it is now as the saved one.
    pub fn mark_saved(&mut self) {
        self.saved = self.state();
    }

    /// Remember the song as one that has never been saved as it is — a
    /// saved version brought back, which the song file does not hold yet.
    pub fn mark_changed(&mut self) {
        self.saved = u64::MAX;
    }

    /// The song's state as a number that moves with every edit, undo and
    /// redo, and comes back to the same number when the song does: what
    /// the saved versions' clock compares (`crate::versions::Keeper`).
    #[must_use]
    pub fn edit_id(&self) -> u64 {
        self.state()
    }

    /// Whether the song has changed since it was saved or opened.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.state() != self.saved
    }

    /// Push a step to the redo stack (after undoing it).
    pub fn push_redo(&mut self, step: UndoStep) {
        self.redo.push(step);
    }

    /// Pop from redo stack (for redoing).
    pub fn pop_redo(&mut self) -> Option<UndoStep> {
        self.redo.pop()
    }

    /// Drop all history, both directions. For the moments the steps' world
    /// stops existing: a session load rebuilds every track, and a step that
    /// remembers the old ones would restore them into the new session.
    /// A save is not such a moment — undoing past a save point is normal.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.saved = 0;
        self.trimmed = false;
    }

    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }

    /// The id of the newest step on the stack; 0 when there is none.
    #[must_use]
    pub fn newest_id(&self) -> u64 {
        self.state()
    }

    /// Whether what step `id` did is still in the song: the step is on the
    /// stack, or has fallen off its far end. Undone, it is neither. The
    /// stack's ids rise from bottom to top — a push takes the next id, a
    /// redo puts a step back where it was — so this is a binary search.
    #[must_use]
    pub fn holds(&self, id: u64) -> bool {
        self.undo.binary_search_by_key(&id, |s| s.id).is_ok()
            || (self.undo.len() >= Self::MAX && self.undo.first().is_some_and(|s| s.id > id))
    }

    /// Whether the next undo would peel a recorded take.
    pub fn top_is_take(&self) -> bool {
        self.undo.last().is_some_and(|s| s.is_take)
    }

    /// The steps in the song, oldest first — for the undo history.
    #[must_use]
    pub fn done(&self) -> &[UndoStep] {
        &self.undo
    }

    /// The steps undone and waiting for a redo, the furthest forward first.
    #[must_use]
    pub fn undone(&self) -> &[UndoStep] {
        &self.redo
    }

    /// Whether `step` leaves the song as it was last saved or opened.
    #[must_use]
    pub fn is_saved(&self, step: &UndoStep) -> bool {
        step.id == self.saved
    }

    /// Whether old steps have fallen off the far end.
    #[must_use]
    pub fn trimmed(&self) -> bool {
        self.trimmed
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::initial_tracks;

    pub(crate) fn nav_with_clip() -> NavState {
        let mut nav = NavState::new(initial_tracks());
        let mut track = TrackState::new(
            "synth", 0, true, phosphor_core::project::TrackKind::Instrument, vec![],
        );
        track.clips.push(Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: 0,
            length_ticks: 3840,
            notes: vec![phosphor_core::clip::NoteSnapshot {
                note: 60, velocity: 100, start_tick: 0, duration_ticks: 960, muted: false
            }],
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
        });
        nav.tracks.insert(0, track);
        nav
    }

    /// "Changed since saved" follows the song, not the count of steps: an
    /// undo back to the saved state is unchanged, a different edit in its
    /// place is not, and a load starts unchanged.
    #[test]
    fn the_saved_state_is_known_through_undo_and_redo() {
        let mut nav = nav_with_clip();
        let edit = |nav: &mut NavState, note: u8| {
            let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
            nav.tracks[0].clips[0].notes[0].note = note;
            nav.commit_undo(before, "edit");
        };
        assert!(!nav.undo_stack.is_changed());
        edit(&mut nav, 61);
        assert!(nav.undo_stack.is_changed());
        nav.undo_stack.mark_saved();
        assert!(!nav.undo_stack.is_changed());
        edit(&mut nav, 62);
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        assert!(!nav.undo_stack.is_changed(), "undone back to what was saved");
        edit(&mut nav, 63);
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        assert!(nav.undo_stack.is_changed(), "undone past the save");
        edit(&mut nav, 64);
        assert!(nav.undo_stack.is_changed(), "a new edit in the saved one's place");
        nav.undo_stack.clear();
        assert!(!nav.undo_stack.is_changed(), "a load starts unchanged");
    }

    /// A step is held while it is on the stack — undone it is not, redone
    /// it is again, and one that fell off the far end still is.
    #[test]
    fn a_step_is_held_until_it_is_undone() {
        let mut nav = nav_with_clip();
        let edit = |nav: &mut NavState, note: u8| {
            let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
            nav.tracks[0].clips[0].notes[0].note = note;
            nav.commit_undo(before, "nudge");
            nav.undo_stack.newest_id()
        };
        let first = edit(&mut nav, 61);
        let second = edit(&mut nav, 62);
        assert!(nav.undo_stack.holds(first) && nav.undo_stack.holds(second));
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        assert!(nav.undo_stack.holds(first) && !nav.undo_stack.holds(second), "the undone step is not held, the one under it is");
        let step = nav.undo_stack.pop_redo().unwrap();
        nav.undo_stack.push_undo_only(step);
        assert!(nav.undo_stack.holds(second), "redone, it is held again");
        for note in 0..UndoStack::MAX as u8 + 5 {
            edit(&mut nav, note % 100);
        }
        assert!(nav.undo_stack.holds(first), "fallen off the end is not undone");
    }

    /// The capture/commit pair records exactly the states either side of
    /// the mutation, and both survive on the step.
    #[test]
    fn a_step_holds_both_sides_of_the_change() {
        let mut nav = nav_with_clip();
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes.clear();
        nav.commit_undo(before, "delete notes");

        let step = nav.undo_stack.pop_undo().expect("a step was pushed");
        let StateSlice::TrackClips { clips: before_clips, .. } = &step.before else {
            panic!("wrong slice kind");
        };
        let StateSlice::TrackClips { clips: after_clips, .. } = &step.after else {
            panic!("wrong slice kind");
        };
        assert_eq!(before_clips[0].notes.len(), 1);
        assert_eq!(after_clips[0].notes.len(), 0);
        assert_eq!(step.label, "delete notes");
        assert!(!step.is_take);
    }

    /// A mutation that changed nothing pushes nothing — a gesture that hit
    /// a wall must not eat a press of `u`, and must not clear redo.
    #[test]
    fn an_unchanged_scope_pushes_no_step() {
        let mut nav = nav_with_clip();

        // Seed one real step, undo it, so the redo stack holds something.
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes.clear();
        nav.commit_undo(before, "delete notes");
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        assert!(nav.undo_stack.can_redo());

        // A checkpoint committed with no mutation between.
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.commit_undo(before, "nothing");

        assert!(!nav.undo_stack.can_undo(), "a no-op change was pushed");
        assert!(nav.undo_stack.can_redo(), "a no-op change cleared redo");
    }

    /// A real push is a new timeline branch: redo dies.
    #[test]
    fn a_real_change_clears_redo() {
        let mut nav = nav_with_clip();
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes.clear();
        nav.commit_undo(before, "delete notes");
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);

        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].start_tick = 960;
        nav.commit_undo(before, "move clip");

        assert!(!nav.undo_stack.can_redo(), "new work left a stale redo branch");
    }

    /// Takes are marked, and the mark is visible from the top of the stack
    /// — that is what lets `u` refuse to reach past the recording.
    #[test]
    fn takes_are_marked_and_visible() {
        let mut nav = nav_with_clip();
        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes.push(phosphor_core::clip::NoteSnapshot {
            note: 62, velocity: 100, start_tick: 1920, duration_ticks: 960, muted: false
        });
        nav.commit_undo_take(before);
        assert!(nav.undo_stack.top_is_take());

        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes.clear();
        nav.commit_undo(before, "delete notes");
        assert!(!nav.undo_stack.top_is_take());
    }

    /// A sampler slice notices a pad edit, and does not notice a buffer
    /// being handed round: the audio is compared by identity, because a
    /// slice that walked the samples to answer would walk megabytes on
    /// every keypress — and because two layers pointing at one buffer is
    /// the whole point of the `Arc`.
    #[test]
    fn a_sampler_slice_compares_pads_and_not_audio() {
        use crate::sampler::SamplerState;
        use std::sync::Arc;

        let mut nav = nav_with_clip();
        let pcm = Arc::new(phosphor_plugin::sample::SamplePcm {
            data: vec![0.25; 1_000],
            channels: 1,
            sample_rate: 44_100.0,
        });
        let mut state = SamplerState::new();
        state.add_wav_layer(0, "kick.wav".into(), Arc::clone(&pcm)).unwrap();
        nav.tracks[0].sampler = Some(Box::new(state));

        // Nothing touched: no step.
        let before = nav.undo_checkpoint(UndoScope::Sampler { track_idx: 0 });
        nav.commit_undo(before, "adjust pad");
        assert!(!nav.undo_stack.can_undo(), "an untouched kit pushed a step");

        // One knob: one step, holding both sides.
        let before = nav.undo_checkpoint(UndoScope::Sampler { track_idx: 0 });
        nav.tracks[0].sampler.as_mut().unwrap().pads[0].config.poly = 4;
        nav.commit_undo(before, "adjust pad");
        let step = nav.undo_stack.pop_undo().expect("the edit left no step");
        let StateSlice::Sampler { sampler: Some(was), .. } = &step.before else { panic!() };
        let StateSlice::Sampler { sampler: Some(now), .. } = &step.after else { panic!() };
        assert_eq!(was.pads[0].config.poly, 1);
        assert_eq!(now.pads[0].config.poly, 4);

        // And the captured side still holds the audio — which is what keeps
        // the buffer alive when the pad lets go of it.
        assert!(Arc::ptr_eq(was.pads[0].layers[0].pcm.as_ref().unwrap(), &pcm));

        // A layer rebuilt around the same buffer is the same layer.
        let before = nav.undo_checkpoint(UndoScope::Sampler { track_idx: 0 });
        let copy = nav.tracks[0].sampler.as_ref().unwrap().pads[0].layers[0].clone();
        nav.tracks[0].sampler.as_mut().unwrap().pads[0].layers[0] = copy;
        nav.commit_undo(before, "adjust pad");
        assert!(!nav.undo_stack.can_undo(), "re-cloning a layer looked like an edit");
    }

    // ── Gestures ──

    fn nav_with_fx() -> NavState {
        let mut nav = nav_with_clip();
        nav.tracks[0].fx_chain.push(FxInstance::new(crate::state::FxType::Eq, vec![0.0, 1.0, 2.0]));
        nav
    }

    fn turn_knob(nav: &mut NavState, value: f32) {
        let before = nav.undo_checkpoint(UndoScope::TrackFx { track_idx: 0 });
        nav.tracks[0].fx_chain[0].params[0] = value;
        nav.commit_undo_coalesced(
            before,
            "adjust effect",
            UndoGesture::FxSlot { track_idx: 0, slot: 0 },
        );
    }

    /// A sweep is one step: the first commit's `before`, the last one's
    /// `after`, and one press of `u` between the player and where they
    /// started.
    #[test]
    fn a_sweep_folds_into_one_step() {
        let mut nav = nav_with_fx();
        turn_knob(&mut nav, 1.0);
        turn_knob(&mut nav, 2.0);
        turn_knob(&mut nav, 3.0);

        let step = nav.undo_stack.pop_undo().expect("the sweep left a step");
        assert!(nav.undo_stack.pop_undo().is_none(), "the sweep left more than one step");
        let StateSlice::TrackFx { chain: before, .. } = &step.before else { panic!() };
        let StateSlice::TrackFx { chain: after, .. } = &step.after else { panic!() };
        assert_eq!(before[0].params[0], 0.0, "the fold lost the sweep's starting point");
        assert_eq!(after[0].params[0], 3.0, "the fold lost the sweep's end");
    }

    /// A sweep that returns to its own starting point never happened.
    #[test]
    fn a_sweep_back_to_the_start_dissolves() {
        let mut nav = nav_with_fx();
        turn_knob(&mut nav, 5.0);
        turn_knob(&mut nav, 0.0);
        assert!(
            !nav.undo_stack.can_undo(),
            "a round trip left a step that changes nothing"
        );
    }

    /// Two different controls are two different steps, however fast the
    /// player moves between them.
    #[test]
    fn different_gestures_do_not_fold() {
        let mut nav = nav_with_fx();
        turn_knob(&mut nav, 1.0);
        let before = nav.undo_checkpoint(UndoScope::TrackFx { track_idx: 0 });
        nav.tracks[0].fx_chain[0].params[1] = 9.0;
        nav.commit_undo_coalesced(
            before,
            "adjust effect",
            UndoGesture::FxSlot { track_idx: 0, slot: 1 },
        );
        assert!(nav.undo_stack.pop_undo().is_some());
        assert!(nav.undo_stack.pop_undo().is_some(), "two gestures folded into one step");
    }

    /// A gesture goes stale: the same knob touched again after the window
    /// is a new thought and a new step.
    #[test]
    fn a_stale_gesture_starts_a_new_step() {
        let mut nav = nav_with_fx();
        turn_knob(&mut nav, 1.0);
        std::thread::sleep(GESTURE_WINDOW + std::time::Duration::from_millis(100));
        turn_knob(&mut nav, 2.0);
        assert!(nav.undo_stack.pop_undo().is_some());
        assert!(
            nav.undo_stack.pop_undo().is_some(),
            "a touch after the window folded into the old sweep"
        );
    }

    /// A discrete edit landing mid-sweep breaks the fold — the sweep's two
    /// halves must not merge across it, or undoing would reorder history.
    #[test]
    fn a_discrete_step_between_breaks_the_fold() {
        let mut nav = nav_with_fx();
        turn_knob(&mut nav, 1.0);

        let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
        nav.tracks[0].clips[0].notes.clear();
        nav.commit_undo(before, "delete notes");

        turn_knob(&mut nav, 2.0);
        let mut depth = 0;
        while nav.undo_stack.pop_undo().is_some() {
            depth += 1;
        }
        assert_eq!(depth, 3, "the sweep folded across a discrete edit");
    }

    /// A knob turned right after an undo starts a new step. The step the
    /// undo uncovered may be a sweep of that same knob still inside its
    /// window, but folding into it would leave the redo standing — a redo
    /// that puts back the other knob's whole chain over this change.
    #[test]
    fn a_sweep_after_an_undo_does_not_fold_under_the_redo() {
        let mut nav = nav_with_fx();
        turn_knob(&mut nav, 1.0);
        let before = nav.undo_checkpoint(UndoScope::TrackFx { track_idx: 0 });
        nav.tracks[0].fx_chain[0].params[1] = 9.0;
        nav.commit_undo_coalesced(before, "adjust effect", UndoGesture::FxSlot { track_idx: 0, slot: 1 });

        let undone = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(undone);
        nav.tracks[0].fx_chain[0].params[1] = 0.0;
        turn_knob(&mut nav, 2.0);

        assert!(!nav.undo_stack.can_redo(), "a change after an undo left the redo standing");
        assert_eq!(nav.undo_stack.done().len(), 2, "the knob folded into the step the undo uncovered");
    }

    /// A redone sweep is over too: the same knob touched straight after is
    /// a step of its own.
    #[test]
    fn a_redone_sweep_is_closed() {
        let mut nav = nav_with_fx();
        turn_knob(&mut nav, 1.0);
        let step = nav.undo_stack.pop_undo().unwrap();
        nav.undo_stack.push_redo(step);
        let step = nav.undo_stack.pop_redo().unwrap();
        nav.undo_stack.push_undo_only(step);
        turn_knob(&mut nav, 2.0);
        assert_eq!(nav.undo_stack.done().len(), 2, "a touch after a redo folded into the redone step");
    }

    /// History is bounded; the far end falls off first.
    #[test]
    fn the_stack_is_bounded() {
        let mut nav = nav_with_clip();
        for i in 0..(UndoStack::MAX + 10) {
            let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx: 0 });
            nav.tracks[0].clips[0].start_tick = i as i64 + 1;
            nav.commit_undo(before, "move clip");
        }
        let mut count = 0;
        while nav.undo_stack.pop_undo().is_some() {
            count += 1;
        }
        assert_eq!(count, UndoStack::MAX);
    }
}
