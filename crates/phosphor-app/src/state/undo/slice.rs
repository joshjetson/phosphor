//! What a step holds: the address of a slice of undoable state, and the
//! slice itself, captured and compared.

use crate::state::{Clip, FxInstance, InstrumentType, NavState, TrackState};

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
    /// A strip's insert chain — slots, order, bypass switches, parameters —
    /// and the LFOs listed under it: an LFO on an effect moves and goes
    /// with its effect, so one undo has to bring both back together. The
    /// bus strips are rows in the same list, so one scope covers a track's
    /// inserts and a bus's alike. The sidechain key rides with them: it is
    /// set on the compressor's panel, so it is that panel's undo.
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
    /// An external synth's settings: its port, channel, program and
    /// latency. See [`crate::midi_out`].
    External { track_idx: usize },
    /// A Dream track's patch — the song's copy — and the library on this
    /// computer with it: an edit made while the two are in step writes
    /// both, and a bank or patch made, renamed or deleted is the
    /// library's, so one undo has to put both back. See [`crate::dream`].
    Dream { track_idx: usize },
    /// A track's automation lanes, whole: every point on every lane. The
    /// lanes are a few numbers a point, so a step copies them all, and an
    /// edit to one lane never has to know what the others hold.
    TrackAutomation { track_idx: usize },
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
    /// The playground's circles and its two settings, the quantum and the
    /// mix length — never what its decks are playing. See
    /// [`crate::playground::edit`].
    Playground,
}

impl UndoScope {
    /// Whether the slice holds automation lanes: an edit under it can move
    /// or replace them, so knob moves being recorded are closed into a
    /// step of their own before it is taken (see `envelope::record`).
    #[must_use]
    pub fn holds_lanes(self) -> bool {
        matches!(
            self,
            Self::TrackFx { .. } | Self::TrackAutomation { .. } | Self::Song | Self::Arrangement | Self::Track { .. }
        )
    }
}

/// A captured slice: the scope plus everything that was in it.
#[derive(Debug, Clone)]
pub enum StateSlice {
    TrackClips { track_idx: usize, clips: Vec<Clip> },
    /// `None` means no track lived at this index — which is how one slice
    /// type captures delete (before: some, after: none) and create
    /// (before: none, after: some) without either being a special case.
    Track { track_idx: usize, track: Option<Box<TrackState>> },
    /// The chain with what follows its effects about: the LFOs and the
    /// automation lanes on them, which move and go with their effects. Each
    /// slot's sidechain key is in the chain, the slot's own.
    TrackFx {
        track_idx: usize,
        chain: Vec<FxInstance>,
        lfos: Box<crate::lfo::Lfos>,
        lanes: Box<crate::envelope::Lanes>,
    },
    TrackAutomation { track_idx: usize, lanes: Box<crate::envelope::Lanes> },
    TrackMidiFx {
        track_idx: usize,
        chain: Vec<crate::state::MidiFxInstance>,
        follow: phosphor_core::midi_fx::Follow,
    },
    ClipsAndMidiFx {
        track_idx: usize,
        clips: Vec<Clip>,
        chain: Vec<crate::state::MidiFxInstance>,
        follow: phosphor_core::midi_fx::Follow,
    },
    /// With every track's automation lanes, which a section's cut and paste
    /// carry with the music.
    Song {
        tracks: Vec<(usize, Vec<Clip>)>,
        chords: crate::chords::ChordTrack,
        lanes: Vec<(usize, crate::envelope::Lanes)>,
    },
    /// The panel, and the user drum kit a Drum Rack is playing: the kit
    /// knob walks from the machines into the player's own kits, so one turn
    /// of it can change either, and undoing it has to put back both.
    SynthParams {
        track_idx: usize,
        params: Vec<f32>,
        kit: Option<std::sync::Arc<crate::kits::UserKit>>,
        /// The user preset the panel reads as: a preset loaded is undone
        /// back to the patch it replaced, name and all.
        preset: Option<String>,
        /// A wavetable synth's drawn LFO curves.
        curves: Option<std::sync::Arc<[phosphor_plugin::curve::Curve]>>,
        /// A wavetable synth's own tables.
        tables: crate::wavetable::user::UserTables,
    },
    /// A plugin's whole sound — its own state, its panel, the preset it
    /// reads as — put back by building the plugin again from that state in
    /// the same track's slot. Hand-built by a plugin preset's load, never
    /// captured: a knob's undo is [`Self::SynthParams`], which never
    /// rebuilds a plugin.
    PluginSound {
        track_idx: usize,
        params: Vec<f32>,
        preset: Option<String>,
        plugin: crate::plugins::PluginSlot,
    },
    TrackMix {
        track_idx: usize,
        volume: f32,
        pan: f32,
        sends: [f32; phosphor_core::fx::MAX_RETURNS],
        /// A return's pre/post switch: where it takes its sends from is
        /// as much the mix as how much it takes.
        pre_fader: bool,
        muted: bool,
        /// An audio track's input: where its signal comes from is as much
        /// the mix as where it goes.
        input: phosphor_core::audio_input::InputChoice,
        /// What of the computer it records, with the input it belongs to.
        computer: phosphor_core::computer_audio::Target,
        /// The channel EQ: the strip's tone is the mix too.
        eq: phosphor_dsp::fx::channel_eq::EqSettings,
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
    External { track_idx: usize, external: Option<crate::midi_out::External> },
    Dream {
        track_idx: usize,
        dream: Option<Box<crate::dream::snapshot::DreamTrack>>,
        banks: Vec<crate::dream::library::Bank>,
    },
    Tempo { map: std::sync::Arc<phosphor_core::tempo_map::TempoMap> },
    Arrangement {
        tracks: Vec<(usize, Vec<Clip>)>,
        map: std::sync::Arc<phosphor_core::tempo_map::TempoMap>,
        chords: crate::chords::ChordTrack,
        lanes: Vec<(usize, crate::envelope::Lanes)>,
    },
    /// `None` when no group stands at `at`. Its tracks are the `held` rows
    /// right under it — a count, not identities, because a group that
    /// comes back comes back with a new mixer id.
    TrackGroup { at: usize, strip: Option<Box<TrackState>>, held: usize },
    /// The return in `slot`: its row at `at` and its strip — `None` when
    /// there is no such return — and every track's send into it, by row.
    /// Adding a return and deleting one are this before and after, so one
    /// `u` brings a deleted reverb back with every send that fed it. Hand
    /// built (see [`NavState::return_slice`]), never captured by scope.
    Return {
        slot: phosphor_core::fx::ReturnSlot,
        at: usize,
        strip: Option<Box<TrackState>>,
        sends: Vec<(usize, f32)>,
        /// The LFOs of every track with one on a send into it, as they
        /// were: deleting a return takes those LFOs with it, and an undo
        /// brings them back.
        lfos: Vec<(usize, crate::lfo::Lfos)>,
        /// The automation lanes of every track with one on a send into
        /// it, as they were, for the same reason.
        lanes: Vec<(usize, crate::envelope::Lanes)>,
    },
    /// A track's frozen audio, and its arm: freezing disarms a track (a
    /// frozen track records nothing), so undoing the freeze arms it again.
    Frozen { track_idx: usize, frozen: Option<crate::freeze::Frozen>, armed: bool },
    LoopRange { start: i64, end: i64 },
    Chords { track: crate::chords::ChordTrack },
    Playground { circles: Box<crate::playground::edit::Circles> },
    /// Several slices that change together, applied in order — a gesture
    /// that makes many tracks at once (a MIDI file's import) and must come
    /// back as one press of `u`. Built by hand for
    /// [`NavState::push_undo_step`], never captured: removals go highest
    /// index first so that taking one track out does not move the next.
    Group(Vec<StateSlice>),
}

impl StateSlice {
    /// A plugin that putting this slice back would load: a track brought
    /// back playing one, or carrying one in its inserts. The undo history
    /// keeps a version before a jump that does, as picking a plugin does.
    #[must_use]
    pub fn plugin_brought_back(&self) -> Option<crate::plugins::PluginId> {
        match self {
            Self::Track { track: Some(track), .. } => track
                .instrument_type
                .and_then(InstrumentType::plugin)
                .or_else(|| track.fx_chain.iter().find_map(|fx| fx.fx_type.plugin())),
            Self::Return { strip: Some(strip), .. } => strip.fx_chain.iter().find_map(|fx| fx.fx_type.plugin()),
            Self::Group(slices) => slices.iter().find_map(Self::plugin_brought_back),
            _ => None,
        }
    }

    /// Track `track_idx`'s automation lanes in the slice, when it holds them.
    #[must_use]
    pub fn lanes(&self, track_idx: usize) -> Option<&crate::envelope::Lanes> {
        match self {
            Self::TrackFx { track_idx: at, lanes, .. } | Self::TrackAutomation { track_idx: at, lanes } => {
                (*at == track_idx).then_some(&**lanes)
            }
            Self::Song { lanes, .. } | Self::Arrangement { lanes, .. } => {
                lanes.iter().find(|(at, _)| *at == track_idx).map(|(_, l)| l)
            }
            Self::Track { track_idx: at, track: Some(track) } => (*at == track_idx).then_some(&track.automation),
            _ => None,
        }
    }

    /// [`Self::lanes`], to change.
    pub fn lanes_mut(&mut self, track_idx: usize) -> Option<&mut crate::envelope::Lanes> {
        match self {
            Self::TrackFx { track_idx: at, lanes, .. } | Self::TrackAutomation { track_idx: at, lanes } => {
                (*at == track_idx).then_some(&mut **lanes)
            }
            Self::Song { lanes, .. } | Self::Arrangement { lanes, .. } => {
                lanes.iter_mut().find(|(at, _)| *at == track_idx).map(|(_, l)| l)
            }
            Self::Track { track_idx: at, track: Some(track) } => (*at == track_idx).then_some(&mut track.automation),
            _ => None,
        }
    }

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
            Self::Track { track: Some(track), .. }
            | Self::TrackGroup { strip: Some(track), .. }
            | Self::Return { strip: Some(track), .. } => forget(track),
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
                        crate::state::track::refresh_chain(&mut chain);
                        chain
                    })
                    .unwrap_or_default(),
                lfos: Box::new(nav.tracks.get(track_idx).map(|t| t.lfos).unwrap_or_default()),
                lanes: Box::new(nav.tracks.get(track_idx).map(|t| t.automation.clone()).unwrap_or_default()),
            },
            UndoScope::TrackAutomation { track_idx } => Self::TrackAutomation {
                track_idx,
                lanes: Box::new(nav.tracks.get(track_idx).map(|t| t.automation.clone()).unwrap_or_default()),
            },
            UndoScope::TrackMidiFx { track_idx } => Self::TrackMidiFx {
                track_idx,
                chain: nav.tracks.get(track_idx).map(|t| t.midi_fx.clone()).unwrap_or_default(),
                follow: nav.tracks.get(track_idx).map(|t| t.follow).unwrap_or_default(),
            },
            UndoScope::Song => Self::Song { tracks: song_clips(nav), chords: nav.chords.clone(), lanes: song_lanes(nav) },
            UndoScope::Arrangement => Self::Arrangement {
                tracks: song_clips(nav),
                map: std::sync::Arc::clone(&nav.tempo),
                chords: nav.chords.clone(),
                lanes: song_lanes(nav),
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
                preset: nav.tracks.get(track_idx).and_then(|t| t.preset.clone()),
                curves: nav.tracks.get(track_idx).and_then(|t| t.lfo_curves.clone()),
                tables: nav.tracks.get(track_idx).map(|t| t.user_tables.clone()).unwrap_or_default(),
            },
            UndoScope::TrackMix { track_idx } => {
                let track = nav.tracks.get(track_idx);
                Self::TrackMix {
                    track_idx,
                    volume: track.map(|t| t.volume).unwrap_or(1.0),
                    pan: track.map(|t| t.pan).unwrap_or(0.0),
                    sends: track.map(|t| t.sends).unwrap_or([0.0; phosphor_core::fx::MAX_RETURNS]),
                    pre_fader: track.is_some_and(|t| t.pre_fader),
                    muted: track.map(|t| t.muted).unwrap_or(false),
                    input: track.map(|t| t.input).unwrap_or_default(),
                    computer: track.map(|t| t.computer.clone()).unwrap_or_default(),
                    eq: track.map(|t| t.eq).unwrap_or_default(),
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
            UndoScope::External { track_idx } => Self::External {
                track_idx,
                external: nav.tracks.get(track_idx).and_then(|t| t.external.clone()),
            },
            UndoScope::Dream { track_idx } => Self::Dream {
                track_idx,
                dream: nav.tracks.get(track_idx).and_then(|t| t.dream.clone()),
                banks: nav.dream.library.banks().to_vec(),
            },
            UndoScope::Tempo => Self::Tempo { map: std::sync::Arc::clone(&nav.tempo) },
            UndoScope::LoopRange => Self::LoopRange {
                start: nav.loop_editor.start,
                end: nav.loop_editor.end,
            },
            UndoScope::Chords => Self::Chords { track: nav.chords.clone() },
            UndoScope::Playground => Self::Playground { circles: Box::new(nav.playground.circles()) },
        }
    }

    pub fn scope(&self) -> UndoScope {
        match self {
            Self::TrackClips { track_idx, .. } => UndoScope::TrackClips { track_idx: *track_idx },
            Self::Track { track_idx, .. } => UndoScope::Track { track_idx: *track_idx },
            Self::TrackFx { track_idx, .. } => UndoScope::TrackFx { track_idx: *track_idx },
            Self::TrackAutomation { track_idx, .. } => UndoScope::TrackAutomation { track_idx: *track_idx },
            Self::TrackMidiFx { track_idx, .. } => {
                UndoScope::TrackMidiFx { track_idx: *track_idx }
            }
            Self::ClipsAndMidiFx { track_idx, .. } => {
                UndoScope::ClipsAndMidiFx { track_idx: *track_idx }
            }
            Self::Song { .. } => UndoScope::Song,
            Self::SynthParams { track_idx, .. } | Self::PluginSound { track_idx, .. } => {
                UndoScope::SynthParams { track_idx: *track_idx }
            }
            Self::TrackMix { track_idx, .. } => UndoScope::TrackMix { track_idx: *track_idx },
            Self::Sequencer { track_idx, .. } => UndoScope::Sequencer { track_idx: *track_idx },
            Self::Sampler { track_idx, .. } => UndoScope::Sampler { track_idx: *track_idx },
            Self::SamplerAndClips { track_idx, .. } => {
                UndoScope::SamplerAndClips { track_idx: *track_idx }
            }
            Self::SeqChild { track_idx, .. } => UndoScope::SeqChild { track_idx: *track_idx },
            Self::TrackName { track_idx, .. } => UndoScope::TrackName { track_idx: *track_idx },
            Self::External { track_idx, .. } => UndoScope::External { track_idx: *track_idx },
            Self::Dream { track_idx, .. } => UndoScope::Dream { track_idx: *track_idx },
            Self::Tempo { .. } => UndoScope::Tempo,
            Self::Arrangement { .. } => UndoScope::Arrangement,
            Self::Frozen { track_idx, .. } => UndoScope::Frozen { track_idx: *track_idx },
            Self::LoopRange { .. } => UndoScope::LoopRange,
            Self::Chords { .. } => UndoScope::Chords,
            Self::Playground { .. } => UndoScope::Playground,
            // A group is never re-captured, so its scope is only ever asked
            // by the fold check, which a hand-built step never reaches. Its
            // first member's is the honest answer to give.
            Self::Group(slices) => slices.first().map_or(UndoScope::Song, Self::scope),
            // Grouping and ungrouping are hand-built steps, each the other's
            // undo, never captured by scope and never folded: the song is
            // the scope they touch. Adding and deleting a return the same.
            Self::TrackGroup { .. } | Self::Return { .. } => UndoScope::Song,
        }
    }

    /// Whether two captures of the same scope hold the same state.
    ///
    /// Clip and insert slices can answer: they are plain data (an
    /// [`FxInstance`]'s equality already knows to ignore its meter). A track
    /// slice says "changed" unconditionally — every operation that captures
    /// one really does create or delete a track, and a false "changed" costs
    /// one harmless step where a false "unchanged" would eat one.
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::TrackClips { track_idx: a, clips: ca },
                Self::TrackClips { track_idx: b, clips: cb },
            ) => a == b && ca == cb,
            (
                Self::TrackFx { track_idx: a, chain: ca, lfos: la, lanes: na },
                Self::TrackFx { track_idx: b, chain: cb, lfos: lb, lanes: nb },
            ) => a == b && ca == cb && la == lb && na == nb,
            (
                Self::TrackAutomation { track_idx: a, lanes: la },
                Self::TrackAutomation { track_idx: b, lanes: lb },
            ) => a == b && la == lb,
            (
                Self::TrackMidiFx { track_idx: a, chain: ca, follow: fa },
                Self::TrackMidiFx { track_idx: b, chain: cb, follow: fb },
            ) => a == b && ca == cb && fa == fb,
            (
                Self::ClipsAndMidiFx { track_idx: a, clips: la, chain: ca, follow: fa },
                Self::ClipsAndMidiFx { track_idx: b, clips: lb, chain: cb, follow: fb },
            ) => a == b && la == lb && ca == cb && fa == fb,
            (Self::Song { tracks: a, chords: ca, lanes: la }, Self::Song { tracks: b, chords: cb, lanes: lb }) => {
                a == b && ca == cb && la == lb
            }
            (Self::Chords { track: a }, Self::Chords { track: b }) => a == b,
            (Self::Playground { circles: a }, Self::Playground { circles: b }) => a.same_as(b),
            // A kit by its identity: two captures of one kit are the same
            // kit, and its pads are never walked to find that out. Curves
            // by their handle: every edit makes a new set.
            (
                Self::SynthParams { track_idx: a, params: pa, kit: ka, preset: na, curves: ca, tables: ta },
                Self::SynthParams { track_idx: b, params: pb, kit: kb, preset: nb, curves: cb, tables: tb },
            ) => {
                a == b
                    && pa == pb
                    && na == nb
                    && ka.as_ref().map(|k| k.id) == kb.as_ref().map(|k| k.id)
                    && crate::wavetable::same_handle(ca.as_ref(), cb.as_ref())
                    && crate::wavetable::user::same_tables(ta, tb)
            }
            (
                Self::TrackMix {
                    track_idx: a, volume: va, pan: pa, sends: sa, pre_fader: fa, muted: ma, input: ia, computer: ca, eq: ea,
                },
                Self::TrackMix {
                    track_idx: b, volume: vb, pan: pb, sends: sb, pre_fader: fb, muted: mb, input: ib, computer: cb, eq: eb,
                },
            ) => a == b && va == vb && pa == pb && sa == sb && fa == fb && ma == mb && ia == ib && ca == cb && ea == eb,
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
            (Self::External { track_idx: a, external: ea }, Self::External { track_idx: b, external: eb }) => {
                a == b && ea == eb
            }
            (
                Self::Dream { track_idx: a, dream: da, banks: ba },
                Self::Dream { track_idx: b, dream: db, banks: bb },
            ) => a == b && da == db && ba == bb,
            (Self::Tempo { map: a }, Self::Tempo { map: b }) => a == b,
            (
                Self::Arrangement { tracks: ta, map: ma, chords: ca, lanes: la },
                Self::Arrangement { tracks: tb, map: mb, chords: cb, lanes: lb },
            ) => ta == tb && ma == mb && ca == cb && la == lb,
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

/// Every track's automation lanes that has any, by index — what a section
/// moved or stamped carries with its music.
fn song_lanes(nav: &NavState) -> Vec<(usize, crate::envelope::Lanes)> {
    nav.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.mixer_id.is_some() && !t.automation.is_empty())
        .map(|(i, t)| (i, t.automation.clone()))
        .collect()
}
