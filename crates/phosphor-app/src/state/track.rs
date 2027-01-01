//! Track state — TrackState, Clip, MidiNote. The row's cells the cursor
//! walks are in `track_element`.

use phosphor_core::fx::{FxTarget, ReturnSlot, MAX_RETURNS};
use phosphor_core::project::{TrackConfig, TrackKind};

pub use super::track_element::TrackElement;

// ── Data Models ──

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub number: usize,
    pub width: u16,
    pub has_content: bool,
    /// Start position on the timeline (ticks).
    pub start_tick: i64,
    /// Length in ticks.
    pub length_ticks: i64,
    /// Notes for piano roll display (from ClipSnapshot).
    pub notes: Vec<phosphor_core::clip::NoteSnapshot>,
    /// Notes hidden by shrinking the clip, in ticks from the clip's start
    /// (negative when trimmed off the front), so they survive any number of
    /// shrinks and stretches. Whole notes — mute and chance with them — so
    /// one that comes back is the note that went.
    pub hidden_notes: Vec<phosphor_core::clip::NoteSnapshot>,
    /// The recorded performance controllers — control change, pitch bend,
    /// channel pressure — in ticks from the clip's start. Invisible in the
    /// roll until automation lanes exist, but carried through every edit,
    /// paste, undo and session: a recorded wheel sweep must never vanish
    /// because a note near it was deleted.
    pub controls: Vec<phosphor_core::clip::ClipEvent>,
    /// The recorded takes, on an audio track's clip; `None` on every clip
    /// of notes.
    pub audio: Option<super::AudioClip>,
    /// How much of the clip's start repeats across its span, when it loops
    /// (`o` on a held clip): its notes and controllers live in the first
    /// `loop_ticks`, and every reader that plays them tiles them through
    /// [`Clip::tiled_notes`]. Part of the clip's content, like its notes —
    /// a copy of the clip loops the same. See [`super::clip_loop`].
    pub loop_ticks: Option<i64>,
    /// The group of linked copies this clip is one of (`D` or `Y` on a held
    /// clip): every clip with the same id holds the same music, and an edit
    /// to one is made to all. `None` on a clip of its own — and a group
    /// down to one clip is one of its own too. See [`super::clip_link`].
    pub link: Option<u32>,
    /// The swing and push the clip plays with (`;` in the roll): played,
    /// never written, so the notes stay on the grid they were drawn on.
    /// Part of the clip's music, like its loop: a copy plays the same
    /// groove. `None` plays straight. See [`super::groove`].
    pub groove: Option<phosphor_core::groove::Groove>,
    /// The pattern text the notes were made from (`"` on a clip), while
    /// they still are — see [`crate::pattern_clip`]. `None` on a clip of
    /// notes drawn, played or imported.
    pub pattern: Option<crate::pattern_clip::PatternSource>,
}

impl Clip {
    /// A clip made of notes and nothing else — what a feature that writes
    /// its own clip starts from. Numbered when it is placed on a track;
    /// drawn as wide as its beats, never narrower than two cells.
    #[must_use]
    pub fn of_notes(
        start_tick: i64,
        length_ticks: i64,
        notes: Vec<phosphor_core::clip::NoteSnapshot>,
    ) -> Self {
        Self {
            number: 0,
            width: Self::width_for(length_ticks),
            has_content: !notes.is_empty(),
            start_tick,
            length_ticks,
            notes,
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        }
    }

    /// How many cells a clip `length_ticks` long is drawn: one a beat,
    /// never fewer than two.
    #[must_use]
    pub fn width_for(length_ticks: i64) -> u16 {
        let ppq = phosphor_core::transport::Transport::PPQ;
        ((length_ticks + ppq - 1) / ppq).max(2) as u16
    }

    /// A clip of recorded sound, `length_ticks` long from `start_tick`.
    #[must_use]
    pub fn of_audio(start_tick: i64, length_ticks: i64, audio: super::AudioClip) -> Self {
        Self { audio: Some(audio), ..Self::of_notes(start_tick, length_ticks, Vec::new()) }
    }

    /// `notes`, in ticks from a clip's start, split against a clip
    /// `length` long: the ones that start inside it, cut to fit, and the
    /// ones outside, whole — what a clip edge hides and later gives back.
    #[must_use]
    fn split_at_length(
        notes: Vec<phosphor_core::clip::NoteSnapshot>,
        length: i64,
    ) -> (Vec<phosphor_core::clip::NoteSnapshot>, Vec<phosphor_core::clip::NoteSnapshot>) {
        let (mut visible, hidden): (Vec<_>, Vec<_>) =
            notes.into_iter().partition(|n| (0..length).contains(&n.start_tick));
        for n in &mut visible {
            n.duration_ticks = n.duration_ticks.min(length - n.start_tick).max(1);
        }
        (visible, hidden)
    }

    /// Two strikes of one key on one tick are one note: keep the harder.
    /// The rule a take obeys when its notes are pulled onto a grid, and
    /// when they fold into a loop.
    pub fn dedup_strikes(notes: &mut Vec<phosphor_core::clip::NoteSnapshot>) {
        notes.sort_by(|a, b| {
            a.note
                .cmp(&b.note)
                .then(a.start_tick.cmp(&b.start_tick))
                .then(b.velocity.cmp(&a.velocity))
        });
        notes.dedup_by(|a, b| a.note == b.note && a.start_tick == b.start_tick);
    }

    /// Split every note the clip holds — shown and hidden — again against
    /// `length`: what an edge that moved, or a loop that ended, leaves in
    /// view. Notes past it are hidden whole, in ticks from the clip's
    /// start, so they come back from any number of moves exactly as they
    /// went, mute and chance included.
    pub fn resplit(&mut self, length: i64) {
        let mut all = std::mem::take(&mut self.notes);
        all.append(&mut self.hidden_notes);
        (self.notes, self.hidden_notes) = Self::split_at_length(all, length);
    }

    /// Whether this clip has something to play: a note that is not muted,
    /// or a take whose audio is there.
    #[must_use]
    pub fn sounds(&self) -> bool {
        match &self.audio {
            Some(audio) => !audio.is_missing(),
            None => self.notes.iter().any(|n| !n.muted),
        }
    }

    /// Every note the clip plays, where it is heard, ticks from the clip's
    /// start: tiled when the clip loops — every repeat is there, so the
    /// audio thread, a render and a file all play them without knowing a
    /// loop exists — then swung by the groove, each time round on its own
    /// bars (see `groove`). [`Clip::heard_notes`] is one pass, untiled.
    #[must_use]
    pub fn tiled_heard_notes(&self, map: &phosphor_core::tempo_map::TempoMap) -> Vec<phosphor_core::clip::NoteSnapshot> {
        let mut notes: Vec<_> = self.tiled_notes().collect();
        self.swing(&mut notes, map);
        notes
    }

    /// Everything the audio thread should play for this clip: the notes
    /// rebuilt from the roll's fractions, and the controllers as recorded,
    /// ordered so that offs lead, controllers set their state, and ons
    /// strike last on any shared tick. The one way a UI clip's events are
    /// built — a site that rebuilds from notes alone is a site that erases
    /// a recorded sweep. `map` is the song's: a groove swings on its bars
    /// and pushes by the tempo there.
    #[must_use]
    pub fn events_for_audio(&self, map: &phosphor_core::tempo_map::TempoMap) -> Vec<phosphor_core::clip::ClipEvent> {
        use phosphor_core::clip::{sort_clip_events, NoteSnapshot};
        let notes = self.tiled_heard_notes(map);
        let mut events = NoteSnapshot::to_clip_events(&notes, self.length_ticks);
        events.extend(self.tiled_controls());
        sort_clip_events(&mut events);
        events
    }
}

#[derive(Debug, Clone)]
pub struct TrackState {
    pub name: String,
    pub muted: bool,
    pub soloed: bool,
    pub armed: bool,
    pub color_index: usize,
    pub kind: TrackKind,
    pub clips: Vec<Clip>,
    /// The UI's mirror of this strip's six insert slots. The effects
    /// themselves live on the audio thread; see [`super::FxInstance`].
    pub fx_chain: Vec<super::FxInstance>,
    /// The pre-instrument MIDI effects, mirrored from the audio thread.
    pub midi_fx: Vec<super::MidiFxInstance>,
    /// Where the track sits in the image, −1 hard left to +1 hard right.
    ///
    /// Centre is unity in both channels, so a session written before pan
    /// existed loads at 0.0 and renders exactly as it did — see
    /// `phosphor_core::fx::pan_gains`.
    pub pan: f32,
    /// Send levels into the returns, one a return slot, as linear gains.
    /// Every one starts at zero, which is −inf: a send is a thing the player
    /// opens, not a thing they have to remember to close.
    pub sends: [f32; MAX_RETURNS],
    /// On a return: whether the tracks feed it from before their faders
    /// and pans. Off — after the fader — unless the player asks.
    pub pre_fader: bool,
    /// Fader position as a linear gain, mirroring the audio thread's
    /// `TrackConfig::volume`. Travel is
    /// [`TrackConfig::MIN_VOLUME`]..=[`TrackConfig::MAX_VOLUME`]; the audio
    /// thread's copy is clamped to it by `TrackConfig::set_volume`, so this
    /// mirror is the only place an out-of-range value could survive.
    pub volume: f32,
    /// Unique ID for this track (matches the mixer's track ID).
    pub mixer_id: Option<usize>,
    /// Handle to the audio engine's track state. When present, mute/solo/arm/volume
    /// writes go directly to the audio thread via atomics.
    pub handle: Option<std::sync::Arc<phosphor_core::project::TrackHandle>>,
    /// What type of instrument this track has.
    ///
    /// On a sequencer track this is the *child*: the thing in the plugin slot
    /// making the sound. There is no separate instrument type for a
    /// sequencer, which is what lets the child's panel, preset bank and saved
    /// parameters all keep working untouched. What marks the track is
    /// [`TrackState::sequencer`].
    pub instrument_type: Option<super::InstrumentType>,
    /// Parameter values (mirrors the audio thread's plugin params).
    pub synth_params: Vec<f32>,
    /// The step sequencer driving this track, when it has one.
    ///
    /// Edited only through [`crate::sequencer::ops::dispatch`] — see that
    /// module for why there is exactly one way in.
    ///
    /// Boxed because eight patterns are nineteen kilobytes, and a
    /// `TrackState` is cloned whole for every undo entry and moved whenever
    /// the track list grows. A track with no sequencer should pay a pointer
    /// for the possibility, not a pattern bank.
    pub sequencer: Option<Box<crate::sequencer::SequencerState>>,
    /// The sampler's pads, when this track's instrument is one.
    ///
    /// Boxed for the same reason the sequencer is: 88 pads of config are
    /// kilobytes a `TrackState` clone should pay for by the pointer. The
    /// PCM behind the layers is `Arc`-shared, so even a clone that walks
    /// in here copies handles, never audio.
    pub sampler: Option<Box<crate::sampler::SamplerState>>,
    /// The player's own drum kit this Drum Rack is playing, when its kit
    /// knob has been stepped past the machines. `None` plays the machine the
    /// knob's own position names. Shared rather than copied: a kit is many
    /// pads, and every undo step captures one of these.
    pub kit: Option<std::sync::Arc<crate::kits::UserKit>>,
    /// The user preset this panel was last loaded from or saved as, by
    /// name: what the patch control reads in place of the factory patch,
    /// what `*` stars and what `W` saves over. Knob turns keep it — the
    /// sound is still that preset, moved — and a turn of the patch control
    /// lets go of it. `None` for a factory patch.
    pub preset: Option<String>,
    /// A wavetable synth's drawn LFO curves, one an LFO, once any has been
    /// drawn; `None` plays the defaults. Shared, as the kit is, so an undo
    /// step captures a handle.
    pub lfo_curves: Option<std::sync::Arc<[phosphor_plugin::curve::Curve]>>,
    /// A wavetable synth's own tables, an oscillator each where one has
    /// been imported. See [`crate::wavetable::user`].
    pub user_tables: crate::wavetable::user::UserTables,
    /// The saved state of the plugin in this track's instrument slot, when
    /// [`TrackState::instrument_type`] is one. `synth_params` is what the
    /// panel draws; this is what the plugin is rebuilt from.
    pub plugin: Option<crate::plugins::PluginSlot>,
    /// The group this track plays into, by the group's mixer id — an
    /// identity, like a slot's sidechain key. `None` plays straight to the
    /// master.
    /// See [`super::groups`].
    pub group: Option<usize>,
    /// On a group: its tracks are hidden under it in the tracks pane.
    pub folded: bool,
    /// The track's own sound, rendered, playing in place of its
    /// instrument and inserts. See [`crate::freeze`].
    pub frozen: Option<crate::freeze::Frozen>,
    /// The freeze took the track's record arm — a frozen track records
    /// nothing — and unfreezing gives it back, so a freeze and an unfreeze
    /// leave the track as the player had it.
    pub arm_on_unfreeze: bool,
    /// Which of the interface's inputs an audio track records — or the
    /// computer's own sound.
    pub input: phosphor_core::audio_input::InputChoice,
    /// What of the computer's sound the track records when its input is
    /// the computer: everything, or one app. Kept while the input is
    /// elsewhere, so stepping back to `sys` finds the app again. See
    /// [`crate::audio_track::computer`].
    pub computer: phosphor_core::computer_audio::Target,
    /// Whether an armed audio track lets its input through to the speakers.
    pub monitor: bool,
    /// How this track's notes follow the chord track. Off unless asked,
    /// and only ever heard where [`TrackState::follow_refusal`] allows.
    pub follow: phosphor_core::midi_fx::Follow,
    /// The LFOs on this track's controls. See [`crate::lfo`].
    pub lfos: crate::lfo::Lfos,
    /// The automation lanes on this track's controls. See
    /// [`crate::envelope`].
    pub automation: crate::envelope::Lanes,
    /// The strip's channel EQ — HIGH, MID, LOW, the low cut and EQ IN —
    /// on a track, a group or a return. Flat until the player turns it.
    /// See [`super::channel_eq`].
    pub eq: phosphor_dsp::fx::channel_eq::EqSettings,
    /// Where an external-synth track's notes go out — see
    /// [`crate::midi_out`]. `None` on every other track.
    pub external: Option<crate::midi_out::External>,
    /// A Dream Synth track's patch, the song's own copy — see
    /// [`crate::dream`]. `None` on every other track.
    pub dream: Option<Box<crate::dream::snapshot::DreamTrack>>,
}

impl TrackState {
    /// One press of the fader, in dB.
    ///
    /// The fader is stepped in dB rather than in linear gain so that every
    /// press moves the readout by exactly one. A linear step small enough to
    /// be useful near the top of the travel is a 6 dB jump near the bottom,
    /// and three consecutive linear detents around unity all round to the
    /// same displayed number — a control that does not appear to respond.
    pub const VOLUME_STEP_DB: f32 = 1.0;

    /// Bottom of the fader's travel, below which it goes to silence.
    ///
    /// −40 dB rather than the −60 a drawn fader usually bottoms out at: this
    /// one is stepped a keypress at a time, and 20 extra presses to reach a
    /// level that is inaudible anyway is travel nobody wants. Muting a track
    /// outright is `m`.
    pub const VOLUME_FLOOR_DB: f32 = -40.0;

    /// The fader's stride, `H` and `L` while it is held: six decibels, the
    /// heavier step every other number cell has on its capital.
    pub const VOLUME_STRIDE_DB: f32 = 6.0;

    /// How many presses one stride up or down is from here: the full six
    /// decibels, or fewer to stop at unity on the way past it — unity is
    /// where a stride is most often aimed, and a stride that jumped over it
    /// would need three more presses to come back.
    #[must_use]
    pub fn stride_steps(&self, up: bool) -> i32 {
        let stride = (Self::VOLUME_STRIDE_DB / Self::VOLUME_STEP_DB) as i32;
        let full = if up { stride } else { -stride };
        let Some(db) = self.volume_db().map(f32::round) else { return full };
        let to_unity = (-db / Self::VOLUME_STEP_DB) as i32;
        let crosses = if up { to_unity > 0 } else { to_unity < 0 };
        if crosses && to_unity.abs() < stride { to_unity } else { full }
    }

    /// The colour a new track takes at `position` in the list: the palette
    /// walked in order, so neighbours never match.
    #[must_use]
    pub const fn colour_at(position: usize) -> usize {
        position % 8
    }

    /// The longest name a strip draws. A rename is cut to it, and so is a
    /// name that arrives in a file.
    pub const NAME_CHARS: usize = 8;

    /// The middle of the pan control.
    pub const CENTRE_PAN: f32 = 0.0;

    /// One press of the pan control: twenty steps from centre to either end,
    /// which is fine enough to place a sound and coarse enough to reach the
    /// end of the travel without holding the key down.
    pub const PAN_STEP: f32 = 0.05;

    /// The top of a send, unity. A send cannot be pushed past the level the
    /// track is already at — that is what the bus return is for.
    pub const MAX_SEND_DB: f32 = 0.0;

    /// Where a send opens to when it is turned up from silence: the bottom
    /// of its useful travel rather than −inf + 1 dB, which is a press that
    /// does nothing audible.
    pub const SEND_FLOOR_DB: f32 = -40.0;

    pub fn new(name: &str, color_index: usize, armed: bool, kind: TrackKind, clips: Vec<Clip>) -> Self {
        Self {
            name: name.to_string(),
            muted: false,
            soloed: false,
            armed,
            color_index,
            kind,
            clips,
            fx_chain: Vec::new(),
            midi_fx: Vec::new(),
            pan: Self::CENTRE_PAN,
            sends: [0.0; MAX_RETURNS],
            pre_fader: false,
            volume: TrackConfig::DEFAULT_VOLUME,
            mixer_id: None,
            handle: None,
            instrument_type: None,
            synth_params: Vec::new(),
            sequencer: None,
            sampler: None,
            kit: None,
            preset: None,
            lfo_curves: None,
            user_tables: Default::default(),
            plugin: None,
            group: None,
            folded: false,
            frozen: None,
            arm_on_unfreeze: false,
            input: phosphor_core::audio_input::InputChoice::One,
            computer: phosphor_core::computer_audio::Target::Everything,
            monitor: true,
            follow: phosphor_core::midi_fx::Follow::Off,
            lfos: crate::lfo::Lfos::default(),
            automation: crate::envelope::Lanes::default(),
            eq: phosphor_dsp::fx::channel_eq::EqSettings::FLAT,
            external: None,
            dream: None,
        }
    }

    /// The Dream patch this track plays, when it is a Dream Synth.
    #[must_use]
    pub fn dream_track(&self) -> Option<&crate::dream::snapshot::DreamTrack> {
        self.dream.as_deref().filter(|_| self.instrument_type == Some(super::InstrumentType::Dream))
    }

    /// Whether some of what this track plays is a synth on a MIDI port —
    /// an external synth, or a Dream patch with a hardware layer — which a
    /// render, a freeze or a bounce cannot hear.
    #[must_use]
    pub fn plays_hardware(&self) -> bool {
        self.external_out().is_some()
            || self.dream_track().and_then(|d| d.patch.as_ref()).is_some_and(crate::dream::Patch::has_hardware)
    }

    /// Where this track's notes go out, when it is an external synth.
    #[must_use]
    pub fn external_out(&self) -> Option<&crate::midi_out::External> {
        self.external.as_ref().filter(|_| self.instrument_type == Some(super::InstrumentType::External))
    }

    /// The inserts changed order: the LFOs and the automation lanes on
    /// them follow their effects, and go with one that went — the rule the
    /// engine applies to the same edit.
    pub fn follow_chain(&mut self, edit: crate::lfo::ChainEdit) {
        self.lfos.follow(edit);
        self.automation.follow(edit);
    }

    /// Whether this track can play one of the player's own drum kits: a
    /// Drum Rack in its own slot. A sequencer's drum child is not one — its
    /// kit knob belongs to the pattern's lanes, and its slot is the
    /// sequencer's to fill.
    pub fn takes_user_kits(&self) -> bool {
        self.instrument_type == Some(super::InstrumentType::DrumRack) && self.sequencer.is_none()
    }

    /// The drawn LFO curves this track's wavetable synth plays, if it is
    /// one and any have been drawn: what a song or a preset writes.
    pub fn drawn_curves(&self) -> Option<&std::sync::Arc<[phosphor_plugin::curve::Curve]>> {
        self.lfo_curves.as_ref().filter(|_| self.instrument_type == Some(super::InstrumentType::Wavetable))
    }

    /// The user kit this track's engine is playing, if it plays one.
    pub fn user_kit(&self) -> Option<&std::sync::Arc<crate::kits::UserKit>> {
        self.kit.as_ref().filter(|_| self.takes_user_kits())
    }

    /// The built-in drum machine this track plays, when it plays one: a Drum
    /// Rack whose kit knob is on a machine rather than on a kit of the
    /// player's own.
    pub fn drum_kit(&self) -> Option<phosphor_dsp::drum_rack::DrumKit> {
        use phosphor_dsp::drum_rack::{DrumKit, P_KIT};
        if self.instrument_type != Some(super::InstrumentType::DrumRack) || self.user_kit().is_some() {
            return None;
        }
        Some(DrumKit::from_param(*self.synth_params.get(P_KIT)?))
    }

    /// The pads this track's engine plays: a sampler's own, or the user kit
    /// a Drum Rack has on. The one question every sync to the engine asks,
    /// so that a kit on a Drum Rack reaches the audio thread by the same
    /// road a sampler's pads do.
    pub fn engine_sampler(&self) -> Option<&crate::sampler::SamplerState> {
        self.sampler.as_deref().or_else(|| self.user_kit().map(|k| &k.state))
    }

    /// Sync mute/solo/arm/volume to the audio thread handle (if wired up).
    pub fn sync_to_audio(&self) {
        if let Some(ref h) = self.handle {
            self.write_switches(h);
        }
    }

    /// Tell the engine this track sits at `index` in the song's list — the
    /// seat chance's dice are thrown for (see [`phosphor_core::chance`]).
    pub fn take_seat(&self, index: usize) {
        if let Some(ref h) = self.handle {
            h.config.seat.store(index as u32, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The seat this track's dice are thrown for: the one the live engine
    /// was told, so a render, a freeze of it alone, a print and a MIDI file
    /// throw the dice it threw; `index` in the list at hand when there is
    /// no live engine to ask (a song opened headless).
    #[must_use]
    pub fn seat(&self, index: usize) -> u32 {
        self.handle.as_ref().map_or(index as u32, |h| h.config.seat())
    }

    /// Mute, solo, arm and the fader, written into `handle` — this track's
    /// own, or a fresh one an offline mixer is given in its place.
    pub fn write_switches(&self, handle: &phosphor_core::project::TrackHandle) {
        use std::sync::atomic::Ordering::Relaxed;
        handle.config.muted.store(self.muted, Relaxed);
        handle.config.soloed.store(self.soloed, Relaxed);
        handle.config.armed.store(self.armed, Relaxed);
        handle.config.set_volume(self.volume);
        handle.config.input.store(self.input.to_u8(), Relaxed);
        handle.config.monitor.store(self.monitor, Relaxed);
        handle.config.follow.store(self.engine_follow().to_u8(), Relaxed);
    }

    /// Whether what this track plays depends on the chord track: it
    /// follows it, or a live chord effect takes its key from it. A frozen
    /// track that hears the chords goes out of date when they change.
    #[must_use]
    pub fn hears_chords(&self) -> bool {
        self.engine_follow() != phosphor_core::midi_fx::Follow::Off
            || self.midi_fx.iter().any(|fx| {
                !fx.bypass
                    && fx.fx_type == super::MidiFxType::Chord
                    && fx.params.get(phosphor_core::midi_fx::CHORD_KEY_PARAM).is_some_and(|&v| v >= 0.5)
            })
    }

    /// Whether what this track plays depends on the song's key: only scale
    /// follow snaps to it.
    #[must_use]
    pub fn hears_key(&self) -> bool {
        self.engine_follow() == phosphor_core::midi_fx::Follow::Scale
    }

    /// Lay a saved track's content over this one, keeping this one's
    /// identity: its mixer id, its handle and its kind.
    ///
    /// The shared step of every rebuild — a session load, an undo bringing
    /// a track back, a duplicate — which all make a fresh live track and
    /// then give it what the player made. The inserts' sidechain keys come
    /// with the chain as they were: a key names another track by identity,
    /// which an undo or a duplicate keeps (a key whose track has gone
    /// says so), and a session load sets them afterwards, once every
    /// track it can name exists.
    pub fn adopt(&mut self, saved: &TrackState) {
        self.name = saved.name.clone();
        self.muted = saved.muted;
        self.soloed = saved.soloed;
        self.armed = saved.armed;
        self.arm_on_unfreeze = saved.arm_on_unfreeze;
        self.volume = saved.volume;
        self.color_index = saved.color_index;
        self.pan = saved.pan;
        self.sends = saved.sends;
        self.pre_fader = saved.pre_fader;
        self.eq = saved.eq;
        self.synth_params = saved.synth_params.clone();
        self.clips = saved.clips.clone();
        self.fx_chain = saved.fx_chain.clone();
        self.midi_fx = saved.midi_fx.clone();
        self.sequencer = saved.sequencer.clone();
        // The buffers behind a sampler's layers and a kit's sounds are
        // `Arc`s, so a track that comes back comes back with its sounds
        // rather than with 88 empty pads.
        self.sampler = saved.sampler.clone();
        self.kit = saved.kit.clone();
        self.preset = saved.preset.clone();
        self.lfo_curves = saved.lfo_curves.clone();
        self.user_tables = saved.user_tables.clone();
        // The plugin's saved state, but this track's own live plugin — the
        // one built for it, from that state — like its mixer id and handle.
        let live = self.plugin.as_ref().and_then(|p| p.live);
        self.plugin = saved.plugin.clone().map(|slot| crate::plugins::PluginSlot { live, ..slot });
        self.group = saved.group;
        self.folded = saved.folded;
        self.frozen = saved.frozen.clone();
        self.input = saved.input;
        self.computer = saved.computer.clone();
        self.monitor = saved.monitor;
        self.follow = saved.follow;
        self.lfos = saved.lfos;
        self.automation = saved.automation.clone();
        self.external = saved.external.clone();
        self.dream = saved.dream.clone();
        self.sync_to_audio();
    }

    /// Read every plugin on this track — its instrument, its inserts — back
    /// into the saved state it carries. Before anything that rebuilds the
    /// track from what it holds: a save, a deletion that undo may bring
    /// back, a duplicate, an export. See [`crate::plugins::build::refresh`].
    pub fn refresh_plugins(&mut self) {
        if let Some(slot) = self.plugin.as_mut() {
            crate::plugins::build::refresh(slot);
        }
        refresh_chain(&mut self.fx_chain);
    }

    /// A copy of the track with its plugins' state read back into it: what
    /// an undo step keeps, so the track it rebuilds sounds as this one does.
    #[must_use]
    pub fn with_plugins_read(&self) -> Self {
        let mut copy = self.clone();
        copy.refresh_plugins();
        copy
    }

    /// The fader position in dB relative to unity. `None` at the bottom of
    /// the travel, where the answer is negative infinity.
    pub fn volume_db(&self) -> Option<f32> {
        phosphor_dsp::meter::db_of(self.volume)
    }

    /// Move the fader by `steps` presses and push the result to the audio
    /// thread. Returns the new linear gain.
    ///
    /// The current position is rounded onto the dB grid before stepping, so
    /// the fader self-corrects: an old song's 0.75 is −2.5 dB, off the grid,
    /// and the first press lands it on −2 or −3 and every press after that
    /// moves exactly one. A session saved with a hand-edited volume snaps the
    /// same way.
    pub fn adjust_volume(&mut self, steps: i32) -> f32 {
        let top_db = 20.0 * TrackConfig::MAX_VOLUME.log10();
        // One step below the floor is the silent position, so stepping down
        // from the bottom of the travel reaches it and stepping up leaves it.
        let silent_db = Self::VOLUME_FLOOR_DB - Self::VOLUME_STEP_DB;
        let current_db = self.volume_db().map_or(silent_db, |db| db.round());

        let target_db =
            (current_db + steps as f32 * Self::VOLUME_STEP_DB).clamp(silent_db, top_db);
        self.volume = if target_db < Self::VOLUME_FLOOR_DB {
            TrackConfig::MIN_VOLUME
        } else {
            10.0f32
                .powf(target_db / 20.0)
                .clamp(TrackConfig::MIN_VOLUME, TrackConfig::MAX_VOLUME)
        };

        self.sync_to_audio();
        self.volume
    }

    /// Read VU levels from the audio thread handle.
    pub fn vu_levels(&self) -> (f32, f32) {
        self.handle.as_ref().map(|h| h.vu.get()).unwrap_or((0.0, 0.0))
    }

    /// Whether this track is an instrument track wired to the audio engine.
    ///
    /// The bus strips have handles too — that is how their meters and their
    /// return levels work — so "has a handle" stopped being the same question
    /// as "is a track the player can arm, record and load a patch on" the day
    /// the buses became real. Every caller of this means the second one.
    ///
    /// A group is not one either: it has a strip and a handle, but no slot,
    /// no arm and no clips — what it plays is its tracks' sum.
    pub fn is_live(&self) -> bool {
        self.handle.is_some() && !self.is_bus() && !self.is_group()
    }

    /// Whether the keys reach this track: MIDI goes to one track at a
    /// time, the one selected last — a controller's and the computer
    /// keyboard's alike.
    pub fn is_midi_target(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| h.config.is_midi_active())
    }

    /// Whether this strip is a group: a summing folder for the tracks
    /// under it.
    pub fn is_group(&self) -> bool {
        self.kind == TrackKind::Group
    }

    /// The clips in song order and numbered by it — clip 1 is the first on
    /// the timeline, whatever order they were made in. Answers where each
    /// clip went, `moved[old] = new`, when the order changed, so whatever
    /// points at a clip by its place can follow it; `None` when it did not.
    pub fn order_clips(&mut self) -> Option<Vec<usize>> {
        let mut order: Vec<usize> = (0..self.clips.len()).collect();
        order.sort_by_key(|&i| self.clips[i].start_tick);
        let changed = order.iter().enumerate().any(|(new, &old)| new != old);
        let moved = changed.then(|| {
            let mut moved = vec![0; order.len()];
            for (new, &old) in order.iter().enumerate() {
                moved[old] = new;
            }
            let mut taken: Vec<Option<Clip>> = std::mem::take(&mut self.clips).into_iter().map(Some).collect();
            self.clips = order.iter().filter_map(|&old| taken[old].take()).collect();
            moved
        });
        for (i, c) in self.clips.iter_mut().enumerate() {
            c.number = i + 1;
        }
        moved
    }

    /// Whether this is an audio track: recordings on its clips, nothing in
    /// its slot.
    pub fn is_audio(&self) -> bool {
        self.kind == TrackKind::Audio
    }

    /// Whether this strip is a return or the master.
    pub fn is_bus(&self) -> bool {
        matches!(self.kind, TrackKind::Return(_) | TrackKind::Master)
    }

    /// Which return this strip is, if it is one.
    pub fn return_slot(&self) -> Option<ReturnSlot> {
        match self.kind {
            TrackKind::Return(slot) => Some(slot),
            _ => None,
        }
    }

    /// Whether this strip is the master.
    pub fn is_master(&self) -> bool {
        self.kind == TrackKind::Master
    }

    /// Which insert chain on the audio thread this strip's `fx_chain`
    /// mirrors.
    ///
    /// `None` for an instrument track that has not been given to the mixer
    /// yet: there is nothing to address.
    pub fn fx_target(&self) -> Option<FxTarget> {
        match self.kind {
            TrackKind::Return(slot) => Some(FxTarget::Return(slot)),
            TrackKind::Master => Some(FxTarget::Master),
            TrackKind::Instrument | TrackKind::Audio | TrackKind::Group => self.mixer_id.map(FxTarget::Track),
        }
    }

    /// Move the pan control by `steps` presses, and report where it landed.
    ///
    /// Snaps onto the centre when it passes it: the centre is a position the
    /// player has to be able to get back to exactly, since it is the one that
    /// leaves the track untouched.
    pub fn adjust_pan(&mut self, steps: i32) -> f32 {
        let target = self.pan + steps as f32 * Self::PAN_STEP;
        self.pan = if target.abs() < Self::PAN_STEP * 0.5 {
            Self::CENTRE_PAN
        } else {
            target.clamp(-1.0, 1.0)
        };
        self.pan
    }

    /// A send level in decibels, or `None` when the send is closed.
    pub fn send_db(&self, slot: ReturnSlot) -> Option<f32> {
        phosphor_dsp::meter::db_of(self.send(slot))
    }

    /// Set a send from a level in decibels. Below the floor, the send closes.
    pub fn set_send_db(&mut self, slot: ReturnSlot, db: f32) -> f32 {
        let gain = if db <= phosphor_core::fx::SILENT_DB {
            0.0
        } else {
            phosphor_core::fx::db_to_gain(db.min(Self::MAX_SEND_DB))
        };
        self.sends[slot.index()] = gain;
        gain
    }

    /// A send's linear gain.
    pub fn send(&self, slot: ReturnSlot) -> f32 {
        self.sends[slot.index()]
    }

    /// Set a send to linear `gain`, kept within off and unity; answers
    /// where it landed.
    pub fn set_send(&mut self, slot: ReturnSlot, gain: f32) -> f32 {
        self.sends[slot.index()] = if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0) };
        self.sends[slot.index()]
    }
}

/// Read every plugin in an insert chain back into the state its slot
/// carries. See [`TrackState::refresh_plugins`].
pub fn refresh_chain(chain: &mut [super::FxInstance]) {
    for slot in chain.iter_mut().filter_map(|fx| fx.plugin.as_mut()) {
        crate::plugins::build::refresh(slot);
    }
}
