//! What the front end can tell the mixer: the command type, and the two
//! channels between the screen and the audio thread.
//!
//! Moved out of the mixer's own file whole; what each command does when it
//! is applied is in [`commands`].

use super::*;

// Clippy would have `SetPattern` box its block, and boxing it is exactly the
// thing this design exists to avoid: a `Box` arriving on the audio thread is a
// `free` on the audio thread when the command is dropped. The command queue is
// short and the memory is nothing; the deadline is not.
#[allow(clippy::large_enum_variant)]
pub enum MixerCommand {
    /// A strip for `handle`. For the buses and the master this files the
    /// handle — nothing to build. For a track, the mixer has to build it
    /// where the command is applied; the live engine and every render send
    /// [`MixerCommand::InstallTrack`] instead, made by
    /// [`TrackShape::built`], so this path is the tools' and the tests'.
    AddTrack {
        kind: TrackKind,
        handle: Arc<TrackHandle>,
    },
    /// A track built off the audio thread, everything it needs allocated:
    /// installing it is a move into a list with room for it.
    InstallTrack(AudioTrack),
    /// An instrument for a track, started (`init`) where the command is
    /// applied. The live engine and every render send
    /// [`MixerCommand::InstallInstrument`] instead, made by
    /// [`TrackShape::built`], so this path is the tools' and the tests'.
    SetInstrument {
        track_id: usize,
        instrument: Box<dyn Plugin + Send>,
    },
    /// An instrument started off the audio thread at the engine's rate and
    /// largest block: putting it on its track is a pointer move, and the
    /// one it replaces goes home down the retire channel (see [`Retired`]).
    InstallInstrument {
        track_id: usize,
        instrument: Box<dyn Plugin + Send>,
    },
    RemoveTrack {
        track_id: usize,
    },
    SetParameter {
        track_id: usize,
        param_index: usize,
        value: f32,
    },
    /// Create a new empty clip on a track.
    CreateClip {
        track_id: usize,
        start_tick: i64,
        length_ticks: i64,
    },
    /// Replace a clip's events with edited data from the UI.
    UpdateClip {
        track_id: usize,
        clip_index: usize,
        events: Vec<ClipEvent>,
    },
    /// Update a clip's timeline position and length on the audio thread.
    UpdateClipPosition {
        track_id: usize,
        clip_index: usize,
        start_tick: i64,
        length_ticks: i64,
    },
    /// Remove a clip from a track on the audio thread.
    RemoveClip {
        track_id: usize,
        clip_index: usize,
    },
    /// Give a clip the recording it plays, or take it away. Audio tracks
    /// only read it; see [`audio_clips`].
    ///
    /// The `Arc` inside is a refcount handle under the ownership contract
    /// of [`phosphor_plugin::sample`], and the recording it replaces goes
    /// home down the retire channel rather than being let go of here, so
    /// even a last reference is never freed on the audio thread.
    SetClipAudio {
        track_id: usize,
        clip_index: usize,
        audio: Option<crate::clip::ClipAudio>,
    },
    /// Tell a clip the run of razor pieces it plays in, worked out by the
    /// front end whenever the track's clips change, so the audio thread
    /// reads the run's ends rather than walking its pieces. `None`: a clip
    /// alone. Plain data, nothing to free.
    SetClipRun {
        track_id: usize,
        clip_index: usize,
        run: Option<crate::clip::ClipRun>,
    },
    /// Throw away whatever the recorder is holding, but keep recording.
    ///
    /// This is undo's reach into the pass that has not committed yet: the
    /// player is still recording, dislikes what they just played, and wants
    /// it gone *without* the transport stopping. The buffer empties and
    /// restarts — at the loop start when looping, at the playhead when not —
    /// so the next thing played lands exactly as if the pass had just begun.
    /// Committed takes are not touched; those live in clips and are undone
    /// from the UI side.
    DiscardRecording,
    /// Give one of a sequencer track's eight pattern slots new contents, and
    /// with it the UI's current word on the track-level settings that ride on
    /// a block — see [`PatternBlock`].
    ///
    /// The block travels by value. It is [`Copy`] and about two and a half
    /// kilobytes, so receiving one is a memcpy into memory that already
    /// exists: no `Vec` to free, no `Box` to drop, nothing for the audio
    /// thread to hand back to the allocator. The player the first one wakes
    /// was built with the track, off the audio thread (see
    /// `AudioTrack::new`).
    SetPattern {
        track_id: usize,
        slot: u8,
        block: PatternBlock,
    },

    // ── Inserts ──
    //
    // Every one of these addresses a chain by [`FxTarget`] rather than by
    // track id, because three of the four chains are not on tracks: the two
    // send buses and the master are strips of their own, and a `usize` that
    // sometimes means a track and sometimes means the master is an addressing
    // bug waiting for its first bus effect.
    /// Put an effect into a slot, sliding the ones after it along, started
    /// (`init`) where the command is applied — the tools' and the tests'
    /// road, as `SetInstrument` is; the live engine and renders send
    /// [`MixerCommand::InstallFx`].
    AddFx {
        target: FxTarget,
        slot: usize,
        effect: Box<dyn Effect>,
    },
    /// An effect started off the audio thread: a pointer move into a chain
    /// with room for it. A chain that is already full sends the effect home
    /// rather than growing — the cap is enforced where the memory is.
    InstallFx {
        target: FxTarget,
        slot: usize,
        effect: Box<dyn Effect>,
    },
    /// Put a MIDI effect in a track's pre-instrument slot, started where
    /// the command is applied; the live engine and renders send
    /// [`MixerCommand::InstallMidiFx`]. Tracks only — buses and the master
    /// have no MIDI, so the address is a track id rather than an
    /// [`FxTarget`] with two impossible variants.
    AddMidiFx {
        track_id: usize,
        slot: usize,
        fx: Box<dyn crate::midi_fx::MidiEffect>,
    },
    /// A MIDI effect started off the audio thread: a move into a rack with
    /// room for it, or home again when the rack is full.
    InstallMidiFx {
        track_id: usize,
        slot: usize,
        fx: Box<dyn crate::midi_fx::MidiEffect>,
    },
    /// Take a MIDI effect out. The slot flushes its note-offs first, so a
    /// generated chord does not hang under the instrument, and goes home
    /// down the retire channel.
    RemoveMidiFx {
        track_id: usize,
        slot: usize,
    },
    SetMidiFxParam {
        track_id: usize,
        slot: usize,
        param_index: usize,
        value: f32,
    },
    SetMidiFxBypass {
        track_id: usize,
        slot: usize,
        bypassed: bool,
    },
    /// A cue from a MIDI effect's panel — stop a latched chord, go back to
    /// the start — acted on at once; any offs it owes go straight to the
    /// instrument.
    CueMidiFx {
        track_id: usize,
        slot: usize,
        cue: crate::midi_fx::MidiFxCue,
    },
    /// The practice room's click: a free metronome at `bpm`, transport
    /// ignored. `bpm` 0.0 turns it off. `pattern` 0 = every beat with a
    /// downbeat accent, 1 = beats 2 and 4 only.
    SetPracticeClick { bpm: f64, pattern: u8 },
    /// The song's tempo and signature map, whole and already worked out.
    ///
    /// Built on the UI thread — every table in it allocated there — and
    /// handed over behind an `Arc`, so taking it is a pointer swap. The map
    /// it replaces goes home down the retire channel, so even a last
    /// reference is never freed here.
    SetTempoMap(Arc<TempoMap>),
    /// The song's chord track, whole and already worked out — the same
    /// road as [`MixerCommand::SetTempoMap`], for the same reasons: built
    /// on the UI thread, taken here as a pointer swap, the old one sent
    /// home.
    SetChordMap(Arc<crate::chord_map::ChordMap>),
    /// Hand a MIDI effect a user progression. The Vec travels in, is
    /// copied into the effect's own storage, and goes home down the retire
    /// channel, the road `UpdateClip` events already take.
    SetMidiFxProgression {
        track_id: usize,
        slot: usize,
        chords: Vec<crate::midi_fx::UserChord>,
    },
    /// Hand the sampler one pad, whole: config plus layers.
    ///
    /// The `Arc`s inside the layers are refcount handles — the UI side
    /// keeps a reference to every buffer it has ever sent, so the clones
    /// and drops here never touch the allocator's free path. The layers
    /// are copied into slots the engine already owns, and the `Vec` they
    /// came in goes home down the retire channel, as `UpdateClip`'s
    /// events do.
    SetSamplerPad {
        track_id: usize,
        pad: u8,
        config: phosphor_plugin::sample::PadConfig,
        layers: Vec<phosphor_plugin::sample::PadLayer>,
    },
    /// Hand the sampler a stretch of pads at once — each one's config, its
    /// layers and its phrases together.
    ///
    /// One command instead of two per key, because in keys mode a *single*
    /// keypress can change every key on the bed: one nudge of a trim marker
    /// under a bed-wide zone used to queue 88 `SetSamplerPad` and 88
    /// `SetSamplerPhrases`, 176 allocating commands against a drain of four
    /// per callback. Held at a terminal's auto-repeat that is a queue that
    /// grows faster than it empties, and the player hears a trim they set
    /// seconds ago.
    ///
    /// Measured, release, on a full bed (88 pads × 8 layers × 4 phrases):
    /// applying the whole range is **8.6 µs**, or 18 µs counting the `Vec`s
    /// being built and freed. One callback's own rendering with 32 voices on
    /// it is 48 µs, and the shortest deadline the budget is sized against is
    /// 726 µs. So the range is charged by its length — see [`command_cost::command_cost`] —
    /// rather than being made the one heavy item a callback may take, which
    /// would have spread a single keypress over three callbacks for no
    /// measurable gain.
    ///
    /// Entries past [`phosphor_plugin::sample::NUM_PADS`] are ignored: a
    /// range can never honestly name more keys than the bed has, and the
    /// work one command can ask for has to be bounded by something the audio
    /// thread can see.
    ///
    /// The `Arc`s travel exactly as `SetSamplerPad`'s do, and the whole
    /// range, every `Vec` in it, goes home down the retire channel.
    SetSamplerRange {
        track_id: usize,
        pads: SamplerRange,
    },
    /// Audition one sampler layer, or `None` to stop auditioning.
    ///
    /// The layer travels whole for the reason
    /// [`PreviewLayer`](phosphor_plugin::sample::PreviewLayer) gives: an
    /// index into the pad table would name the wrong sound the moment a file
    /// above it went missing. The `Arc` is a refcount handle like every other
    /// one on this road, and the command's copy goes home down the retire
    /// channel once the sampler has taken its own.
    SetSamplerPreview {
        track_id: usize,
        preview: Option<phosphor_plugin::sample::PreviewLayer>,
    },
    /// Give the sampler the one child instrument its phrase layers play
    /// through, or `None` to take it away.
    ///
    /// The child is started (`init`) where the command is applied — the
    /// tools' and the tests' road, as `SetInstrument` is; the live engine
    /// and renders send [`MixerCommand::InstallSamplerChild`].
    SetSamplerChild {
        track_id: usize,
        child: Option<Box<dyn Plugin + Send>>,
    },
    /// A sampler's child started off the audio thread: a pointer move into
    /// the sampler, and the child it replaces goes home down the retire
    /// channel.
    InstallSamplerChild {
        track_id: usize,
        child: Option<Box<dyn Plugin + Send>>,
    },
    /// One control on the sampler's child instrument.
    ///
    /// A child arrives at its own defaults, and a phrase has to sound like
    /// the thing it was played on, so the panel follows it across one of
    /// these per control — `SetInstrument` and its parameter block, in
    /// miniature. There is no panel for the child on the screen yet; this
    /// is what the landing of a phrase sends.
    SetSamplerChildParam {
        track_id: usize,
        param_index: usize,
        value: f32,
    },
    /// One control of an effect inside a track's instrument: effect `slot`
    /// of Dream layer `part`, in the control's own unit. A store into an
    /// effect that is already there — adding, taking away or moving one
    /// builds the patch again, off the audio thread.
    SetPartEffectParam {
        track_id: usize,
        part: usize,
        slot: usize,
        param: usize,
        value: f32,
    },
    /// Throw the bypass of an effect inside a track's instrument.
    SetPartEffectBypass {
        track_id: usize,
        part: usize,
        slot: usize,
        bypass: bool,
    },
    /// Give oscillator `osc` of a track's wavetable instrument the table it
    /// plays.
    ///
    /// The table arrives built, every level of every frame worked out on
    /// the interface thread, behind an `Arc`: taking it is a pointer move.
    /// The table the instrument hands back — the one it had been fading out
    /// — goes home down the retire channel, so even a last reference is
    /// never freed here.
    SetWavetable {
        track_id: usize,
        osc: usize,
        table: Arc<phosphor_plugin::wavetable::Wavetable>,
    },
    /// Give a track's instrument the tap it publishes its live modulation
    /// into, for the screen's knobs. Made on the interface thread: taking
    /// it is a pointer move, and the one handed back goes home down the
    /// retire channel.
    SetModTap {
        track_id: usize,
        tap: Arc<phosphor_plugin::modtap::ModTap>,
    },
    /// Give a track's instrument its drawn LFO curves, one an LFO. Built on
    /// the interface thread: taking them is a pointer move, and the ones
    /// handed back go home down the retire channel.
    SetLfoCurves {
        track_id: usize,
        curves: Arc<[phosphor_plugin::curve::Curve]>,
    },
    /// Hand the sampler one pad's phrase layers, whole.
    ///
    /// The `Arc` inside each phrase is a refcount handle on the road
    /// `SetSamplerPad`'s buffers already take: the UI keeps a reference to
    /// every event list it has sent, so the clones and drops on the far side
    /// never reach the allocator's free path. The phrases are copied into
    /// slots the engine already owns, and the `Vec` they came in goes home
    /// down the retire channel.
    SetSamplerPhrases {
        track_id: usize,
        pad: u8,
        phrases: Vec<phosphor_plugin::sample::PadPhrase>,
    },
    /// Take the effect out of a slot. Frees on the audio thread, as
    /// `RemoveTrack` and `UpdateClip` already do.
    RemoveFx {
        target: FxTarget,
        slot: usize,
    },
    /// Reorder one slot. Chain order is the chain's meaning, so this is an
    /// explicit move rather than anything that could be mistaken for a sort.
    MoveFx {
        target: FxTarget,
        from: usize,
        to: usize,
    },
    /// One control on one effect, in the control's own unit.
    SetFxParam {
        target: FxTarget,
        slot: usize,
        param: usize,
        value: f32,
    },
    /// Throw a slot's bypass switch. The audio thread crossfades it.
    SetFxBypass {
        target: FxTarget,
        slot: usize,
        bypass: bool,
    },

    // ── Sends and pan ──
    /// How much of this track goes to a send bus, as a linear gain. Zero is
    /// off, which is where every send starts.
    SetSendLevel {
        track_id: usize,
        send: ReturnSlot,
        gain: f32,
    },
    /// The return in `slot` taken out of the song: its handle goes home, its
    /// effects with it, every strip's send into it closes and its buffers
    /// and delay line go quiet, so a return added to the slot later starts
    /// clean. The slot's strip stays, built, for that return — nothing is
    /// freed here. Bounded: one store a track.
    RemoveReturn { slot: ReturnSlot },
    /// The return in `slot`'s own routing: where it sits in the master's
    /// image, and whether the strips feed it from before their faders.
    SetReturn { slot: ReturnSlot, pan: f32, pre_fader: bool },
    /// Every one of a track's sends at once, a level a return slot: what a
    /// strip's routing is built and resynced with, one command however many
    /// returns a song has.
    SetSends {
        track_id: usize,
        gains: [f32; MAX_RETURNS],
    },
    /// A strip's channel processing — the mixer's EQ on a track, a group or
    /// a return — run after its inserts and before its fader and sends. A
    /// strip carries none until the front end first needs one, and then
    /// exactly the old path runs for every strip that never did. Started
    /// where it is built (`TrackShape::built`) and installed by
    /// [`MixerCommand::InstallChannel`]; one already there goes home down
    /// the retire channel. The master takes none.
    AddChannel {
        target: FxTarget,
        effect: Box<dyn Effect>,
    },
    /// [`MixerCommand::AddChannel`], started: a pointer moved into place.
    InstallChannel {
        target: FxTarget,
        effect: Box<dyn Effect>,
    },
    /// One control of a strip's channel processing, in its own unit. Not
    /// [`MixerCommand::SetFxParam`]: the channel is not a slot of the chain,
    /// and an LFO on a slot must never follow it.
    SetChannelParam {
        target: FxTarget,
        param: usize,
        value: f32,
    },
    /// Where this track sits in the image, −1 hard left to +1 hard right.
    SetPan {
        track_id: usize,
        pan: f32,
    },
    /// Which track's signal the effect in insert `slot` of this track keys
    /// off, by track identity — not by position, which changes whenever a
    /// track is added or removed. `None` is the internal key. Each slot has
    /// a key of its own, kept with the slot when it moves (see
    /// [`crate::fx::SlotKey`]); a slot that is not there takes nothing.
    SetKeySource {
        track_id: usize,
        slot: usize,
        source: Option<usize>,
    },
    /// Which pad of the key track's instrument the effect in insert `slot`
    /// keys off — its own sound, not the whole kit's — or `None` for the
    /// whole track. Sent after [`MixerCommand::SetKeySource`], which sets it
    /// back to the whole track.
    ///
    /// `taps` are the buffers the pad is rendered into, sized off the
    /// audio thread by `TrackShape::built`; the key track takes them the
    /// first block it has none (see `pad_keys`). Sent `None`, they are
    /// built where the command is applied — the tests' road.
    SetKeyPad {
        track_id: usize,
        slot: usize,
        pad: Option<PadRange>,
        taps: Option<Box<PadTaps>>,
    },
    /// Put one slot's key on the monitor path in place of its track's own
    /// signal — what a compressor's sidechain is keyed off, heard on its own.
    ///
    /// Transient by construction. One at a time, because it is an `Option`
    /// and not a flag per slot; never written to a session; and cleared by
    /// the audio thread itself the moment the transport stops, so a front
    /// end that forgets cannot leave a mix with a hole in it.
    SetKeyListen {
        listen: Option<crate::fx::KeyListen>,
    },
    /// Put a track in a group — by the group's identity, like a key source
    /// — or take it out with `None`. It then plays into the group rather
    /// than the master; its sends still go straight to the buses.
    SetGroup {
        track_id: usize,
        group: Option<usize>,
    },
    /// Play this region in place of the track's instrument and inserts —
    /// its own sound, frozen, one audio clip from the top of the song — or
    /// `None` to play them live again. The region it replaces goes home
    /// down the retire channel, its events and its audio with it.
    ///
    /// `ring_from` is where the track's music ends: a stop at or after it
    /// lets the region play on to its end, the ring the instrument and
    /// inserts would make live; a stop before it fades, as a recording's
    /// does. `i64::MAX` never rings (a track whose patterns run on).
    SetFrozen {
        track_id: usize,
        region: Option<crate::clip::MidiClip>,
        ring_from: i64,
    },
    /// The audio setup card's test tone, on or off.
    SetTestTone {
        on: bool,
    },
    /// Where a track's notes go out to a hardware synth, or `None` for
    /// nowhere. See [`super::midi_out`].
    SetMidiRoute {
        track_id: usize,
        route: Option<super::midi_out::MidiRoute>,
    },
    /// Whether the MIDI clock is sent, and whether it runs while the song
    /// is stopped too. See [`super::clock_out`].
    SetClockOut {
        on: bool,
        always: bool,
    },
    /// Follow the MIDI clock that arrives with the live MIDI, or stop
    /// following it: the master's tempo, Start, Stop, Continue and song
    /// position run the song. The front end lets through the clock of the
    /// one port chosen, and sends this again whenever that port changes, so
    /// the new one is read afresh. Sent to the live engine only. See
    /// [`super::clock_follow`].
    FollowClock(bool),
    /// The sync delay for the port followed, in microseconds: how much
    /// later than its master the song plays (earlier, negative) — for a
    /// master whose own sound comes late, or a long cable path.
    FollowDelay(i32),
    /// Where the MIDI out goes: the ring to the sender thread. Sent once
    /// to the live engine, never to a render — an export plays no
    /// hardware.
    SetMidiOut(phosphor_midi::out::OutTx),
    /// The panic key, for the synths on MIDI out: every note sent ended,
    /// then all notes off and all sound off on every channel of every
    /// port. Sent ahead of the engine's own panic, which stops do too —
    /// a stop must not cut a note the player holds on a synth's own keys.
    MidiPanic,
    /// Give the master the ring a recorded set leaves by — see
    /// [`crate::record_tap`]. Sent once, before the first set is recorded;
    /// it stays for the mixer's life, so starting and stopping a recording
    /// never moves a ring in or out of the audio thread.
    SetSetTap(crate::record_tap::RecordTap),
    /// Start (marking where) or stop recording the set: every frame the
    /// device is given, after the limiter — what the room hears.
    RecordSet(bool),
    /// Give the master the ring the scope reads from, or take it away
    /// (`None`) when the scope closes: the same tap a set leaves by, so
    /// the audio thread's whole share of the scope is a copy into a ring,
    /// and only while it is open. One it replaces goes home down the
    /// retire channel.
    SetScopeTap(Option<crate::record_tap::RecordTap>),
    /// Listen either side of one effect of the chain `at` — the slot whose
    /// panel is open — or nowhere, `None`: see [`crate::fx::tap`]. One tap
    /// in the mixer at a time, so a new one takes the old one's place
    /// wherever it was, and the one it replaces goes home down the retire
    /// channel.
    SetFxTap {
        at: crate::fx::tap::TapAt,
        tap: Option<Box<crate::fx::tap::FxTap>>,
    },
    /// The master's mono check: the speakers play the mix summed to mono.
    /// A listening check only — after the limiter, the meters, the scope
    /// and a set being recorded, which all keep the stereo; never sent to
    /// an offline render, so every export is stereo.
    SetMonoCheck(bool),
    /// Give an audio track the ring its recordings leave by — see
    /// [`crate::record_tap`]. Sent once, when the track is made. The tap
    /// travels by value, a few handles onto rings the screen also keeps,
    /// and one it replaces goes home down the retire channel, so even a
    /// ring's last handle is never let go of here.
    SetRecordTap {
        track_id: usize,
        tap: crate::record_tap::RecordTap,
    },
    /// Plugin delay compensation: the delay lines that hold every path back
    /// to the latest, made off the audio thread. The mixer swaps them in and
    /// retires the plan with the lines it replaced. See [`compensation`].
    SetCompensation(Box<Compensation>),
    /// A control that moves its effect's delay — a pitch shifter's mode —
    /// and the plan for the new delay — new lines, or the delays alone when
    /// the lines serve as they are — applied together: the effect and every
    /// line held back for it start counting on the same frame, which two
    /// commands could not promise, the budget being free to split them.
    SetFxParamRetimed {
        target: FxTarget,
        slot: usize,
        param: usize,
        value: f32,
        plan: compensation::Replan,
    },
    /// Put an LFO in one of a track's eight LFO slots, or take it away with
    /// `None`. The spec travels by value — a few dozen bytes into a slot
    /// the track already has. See [`lfo`].
    SetLfo {
        track_id: usize,
        slot: usize,
        spec: Option<crate::modulation::LfoSpec>,
    },
    /// A track's automation lanes, whole, or none. Built off the audio
    /// thread; the list it replaces goes home down the retire channel. See
    /// [`crate::envelope`].
    SetEnvelopes {
        track_id: usize,
        envelopes: Option<Arc<crate::envelope::Envelopes>>,
    },
    /// The playground's decks, crossfader and cue — see [`playground`].
    /// A sound travels by value, an `Arc` onto a buffer the screen keeps.
    Playground(playground::PlaygroundCommand),
    /// A circle's own effects, on the players that play it — see
    /// [`playground::LoopFx`]. A chain arrives built and is sent back to be
    /// dropped: nothing is made or freed here.
    LoopFx(playground::LoopFx),
}

/// A stretch of sampler pads as [`MixerCommand::SetSamplerRange`] carries
/// them: each pad's key, its config, its layers and its phrases.
pub type SamplerRange = Vec<(
    u8,
    phosphor_plugin::sample::PadConfig,
    Vec<phosphor_plugin::sample::PadLayer>,
    Vec<phosphor_plugin::sample::PadPhrase>,
)>;

pub fn mixer_command_channel() -> (Sender<MixerCommand>, Receiver<MixerCommand>) {
    crossbeam_channel::unbounded()
}
