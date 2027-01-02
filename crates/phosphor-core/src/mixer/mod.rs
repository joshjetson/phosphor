//! Per-track audio mixer with MIDI recording and clip playback.
//!
//! The mixer owns all audio tracks and processes the track graph:
//! routing MIDI to the active track, recording armed tracks,
//! playing back clips, applying mute/solo/volume, and mixing to master.
//!
//! This file holds the mixer itself — its state, how it is built, and what
//! the front end may ask of it between blocks. The work is in the modules
//! below: [`protocol`] (the commands), [`commands`] (applying them),
//! [`process`] (one block), [`track`] and [`bus`] (the strips),
//! [`limiter`], [`live_midi`] and [`reset`].

use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use phosphor_midi::message::MidiMessage;
use phosphor_plugin::pad_tap::{PadRange, PadTaps};
use phosphor_plugin::{MidiEvent, Plugin};

use crate::clip::{ClipEvent, ClipSnapshot, MidiClip, RecordBuffer};
use crate::engine::VuLevels;
use crate::fx::{
    pan_gains, ChainKeys, Effect, FxChain, FxContext, FxScratch, FxTarget, GrBallistics, GrMeter, KeyListen, ReturnSlot,
    MAX_FX_SLOTS, MAX_RETURNS, NO_KEYS,
};
use crate::metronome::Metronome;
use crate::parallel::{EachMut, Workers};
use crate::pattern::{EventSink, PatternBlock, PatternEvent, PatternPlayer, PlaybackWindow};
use crate::project::{TrackHandle, TrackKind};
use crate::tempo_map::TempoMap;
use crate::transport::Transport;

/// How many tracks a mixer has room for before its track list has to grow.
///
/// Growing it is a reallocation on the audio thread, so the list is built with
/// room for more tracks than a session is going to hold. It is not a limit:
/// `AddTrack` past this still works, at the cost of one reallocation, and the
/// next 64 are free again. 64 `AudioTrack` headers are a few kilobytes, which
/// is nothing next to the two audio buffers each one already owns.
pub const TRACK_CAPACITY: usize = 64;

// ── Mixer ──

pub struct Mixer {
    tracks: Vec<AudioTrack>,
    master_vu: Arc<VuLevels>,
    command_rx: Receiver<MixerCommand>,
    /// Where recorded passes go, and the spare lists they are swapped for.
    /// See [`takes`].
    clip_tx: TakeSender,
    metronome: Metronome,
    /// The practice click, when the practice room asked for one:
    /// (bpm, pattern), plus its own beat phase.
    practice_click: Option<(f64, u8)>,
    practice_beat_phase: f64,
    sample_rate: u32,
    max_buffer_size: usize,
    /// Pre-allocated scratch buffers for mix — avoids allocation in process().
    scratch_l: Vec<f32>,
    scratch_r: Vec<f32>,
    /// Pre-allocated buffer for live MIDI conversion.
    live_events: Vec<(MidiEvent, i64)>,
    /// This block of the interface's input, its inputs interleaved —
    /// see [`crate::audio_input`]. Filled through [`Mixer::input_block`]
    /// before `process`, and only good for the block it was filled for.
    input: input_block::InputBlock,
    /// This block of the computer's own sound, left and right — see
    /// [`crate::computer_audio`]. Filled through [`Mixer::computer_block`].
    computer: input_block::InputBlock,
    /// The setup card's test tone, while it is on.
    test_tone: Option<test_tone::TestTone>,
    /// Where a set being recorded leaves — the master as it leaves for the
    /// device — and whether one is: see [`MixerCommand::RecordSet`].
    set_tap: Option<crate::record_tap::RecordTap>,
    recording_set: bool,
    /// Where the scope's copy of the master leaves, while the scope is
    /// open: see [`MixerCommand::SetScopeTap`].
    scope_tap: Option<crate::record_tap::RecordTap>,
    /// The chain holding the effect tap, while a panel is open on one of
    /// its slots: see [`MixerCommand::SetFxTap`].
    fx_tap_at: Option<FxTarget>,
    /// One scratch buffer for the whole MIDI-FX layer. Pass 1 is
    /// sequential, so one is enough for every track's chain.
    midi_fx_scratch: Vec<MidiEvent>,
    /// The window the previous callback rendered, when playback was running.
    ///
    /// One per mixer rather than one per track: the window is a fact about
    /// the transport and the block, so every track's is the same window, and
    /// two tracks that computed it separately could disagree. `None` whenever
    /// the transport is not rolling, which is what makes the first block
    /// after a start discontinuous — see [`PlaybackWindow::is_continuous`].
    last_window: Option<PlaybackWindow>,
    /// How many times the loop has gone round since play began — the pass
    /// chance's dice are thrown for. See [`crate::chance::Dice::pass`].
    loop_pass: u32,
    /// Final stage before the audio device — see [`MasterLimiter`].
    limiter: MasterLimiter,
    /// The limiter's gain reduction, as the UI reads it. The ballistics are
    /// here rather than in the UI because only this side sees every sample:
    /// see [`crate::fx::GrBallistics`].
    limiter_gr: GrBallistics,
    /// Whether the limiter is in: always, but for an offline render of one
    /// track on its own (a freeze), which has to be that track exactly and
    /// gets a fader after it to tame it.
    limiting: bool,
    /// The master's mono check — see [`MixerCommand::SetMonoCheck`].
    mono_check: bool,
    /// Whether someone may be playing along live: the live engine, not an
    /// offline render. A track being played live is then not held back by
    /// the delay compensation. See [`compensation::is_monitored`].
    live_input: bool,
    limiter_gr_meter: Arc<GrMeter>,
    /// The returns, one per slot, every one built — buffers and all — with
    /// the mixer, off the audio thread. A song's return is a slot the front
    /// end has attached a handle and a chain to; adding one moves nothing
    /// into the callback but those, and an unused slot is skipped whole (see
    /// [`bus::return_bus`]).
    returns: [BusStrip; MAX_RETURNS],
    /// The master's own six inserts, between the mix and the limiter.
    master_chain: FxChain,
    /// The master row's handle, for its meter. See the `AddTrack` arm.
    master_handle: Option<Arc<TrackHandle>>,
    /// The dry copy a bypass crossfade in the master's chain needs. Tracks
    /// and buses carry their own, so that their chains share nothing.
    fx_scratch: FxScratch,
    /// Where a strip's own feeds into the returns are held back, one strip
    /// at a time (see `feeds`).
    feed_scratch: feeds::FeedScratch,
    /// The slot whose sidechain key is being monitored in place of its
    /// track's own output, if any.
    ///
    /// **One, and it is the type that says so.** An `Option` cannot hold
    /// two, so "only one key listen at a time" is not a rule anybody has to
    /// remember — setting a second one puts the first back by itself.
    key_listen: Option<KeyListen>,
    /// Whether the transport was rolling on the previous block, so that a
    /// stop can clear the key listen without the front end having to.
    was_playing: bool,
    /// A [`MixerCommand::DiscardRecording`] waiting for the recording pass.
    ///
    /// A flag rather than work done in `apply_command`, because emptying a
    /// record buffer needs the transport — loop start or playhead — and the
    /// transport arrives with `process`, not with the command.
    discard_recording: bool,
    /// Whether the previous block was inside a count-in, so the metronome's
    /// beat tracker can be reset on the way in rather than swallowing the
    /// countdown's first click.
    was_counting: bool,
    /// The threads the tracks' instruments and inserts are shared out to.
    /// See [`crate::parallel`].
    workers: Workers,
    /// Where instruments and effects taken out of the mix are sent to be
    /// dropped, when the front end gave somewhere — see [`Retired`].
    retire: Option<Sender<Retired>>,
    /// How far the tracks' direct sum to the master is held back, to meet
    /// the latest bus's return. See [`compensation`].
    direct_pdc: Option<compensation::DelayLine>,
    /// The stems an offline render takes from each block, when it asked
    /// for them (see [`stems`]); `None` on the live engine, always.
    stems: Option<stems::StemTaps>,
    /// A plan whose bigger lines are still taking over from the strips',
    /// a slice a block. See [`growth`].
    growing: Option<growth::Growth>,
    /// How late the mix is heard because of the compensation: what the
    /// metronome is held back by.
    pdc_total: usize,
    /// The song's tempo and signature map. See [`MixerCommand::SetTempoMap`].
    tempo_map: Arc<TempoMap>,
    /// A map arrived since the last block. When it is one of a single
    /// tempo, the transport's own tempo is set from it once — see `process`.
    tempo_map_fresh: bool,
    /// The song's chord track. See [`MixerCommand::SetChordMap`].
    chord_map: Arc<crate::chord_map::ChordMap>,
    /// Whether any track is a group, so a song without one takes exactly
    /// the path it always did. Kept with the groups' positions.
    has_groups: bool,
    /// Frames rendered with the transport stopped: what the LFOs free-run
    /// on until the song plays. See [`lfo`].
    lfo_free_frames: u64,
    /// The playground's decks and preview. See [`playground`].
    playground: playground::Playground,
    /// The cue the last block made, beside the main mix — see
    /// [`crate::cue`] — and how many frames of it there are; none when
    /// nothing was cued.
    cue_l: Vec<f32>,
    cue_r: Vec<f32>,
    cue_frames: usize,
    /// The callback being rendered: its clock, its tempo, and where the
    /// part in hand begins. See [`count_in`].
    callback: count_in::Callback,
    /// Where MIDI to hardware goes: the ring to the sender thread. Only
    /// the live engine is given one, so a render never plays a synth.
    /// See [`midi_out`].
    midi_out: Option<phosphor_midi::out::OutTx>,
    /// The MIDI clock's state. See [`clock_out`].
    midi_clock: clock_out::MidiClock,
    /// The MIDI out's own book-keeping: the safety net and whether the
    /// sender should stay awake. See [`midi_out::OutState`].
    out_state: midi_out::OutState,
    /// The blocks' true starts, the scheduler's jitter filtered out, for
    /// stamping what goes out. See [`phosphor_midi::out::dll`].
    out_clock: phosphor_midi::out::dll::BlockClock,
    /// How long until the block being rendered is heard, as the device
    /// last said: see [`Mixer::set_heard_in`].
    heard_in: std::time::Duration,
    /// Following a MIDI clock, when the player chose one. See
    /// [`clock_follow`].
    follow: clock_follow::Follow,
}

/// The clips a track holds room for from the start. A busy song's track
/// has a few dozen; the front end's retire channel is sized to take a whole
/// track of this many at once, as an undo's resync sends them.
pub const CLIP_ROOM: usize = 256;

/// An instrument or effect the mix is done with, on its way back to the
/// thread that built it.
///
/// Freeing one is not the audio thread's work: a built-in's buffers are a
/// free the callback should not pay for, and a hosted plugin must be
/// deactivated and destroyed on the thread it lives on. So a replaced
/// instrument or sampler child, a removed track's instrument and inserts, a
/// removed or refused effect or MIDI effect, a recording a clip lets go of,
/// the lists a delivery came in and the maps and taps a newer one replaced
/// are posted on a channel the front end drains — allocation free, lock
/// free — and dropped there. With no channel, or a full one, they are dropped
/// where they are, as they always were.
///
/// A removed track travels by value, not boxed, for the reason
/// `MixerCommand` carries a built one by value: a box would be freed here.
#[allow(clippy::large_enum_variant)]
pub enum Retired {
    Instrument(Box<dyn Plugin + Send>),
    Effect(Box<dyn crate::fx::Effect>),
    /// A MIDI effect taken out of a track's rack, or one a full rack
    /// refused.
    MidiFx(Box<dyn crate::midi_fx::MidiEffect>),
    /// The recording a clip played before it was replaced or taken away:
    /// usually a refcount the front end also holds, but the last one is
    /// the free of the whole recording.
    ClipAudio(crate::clip::ClipAudio),
    /// What a sampler delivery came in, once the sampler has copied it
    /// into its own slots: a pad's layers, a pad's phrases, a whole range,
    /// an audition.
    Layers(Vec<phosphor_plugin::sample::PadLayer>),
    Phrases(Vec<phosphor_plugin::sample::PadPhrase>),
    Range(SamplerRange),
    Preview(phosphor_plugin::sample::PreviewLayer),
    /// A progression, copied into its MIDI effect.
    Chords(Vec<crate::midi_fx::UserChord>),
    /// A wavetable an instrument let go of: the last reference is the free
    /// of every level of every frame.
    Wavetable(Arc<phosphor_plugin::wavetable::Wavetable>),
    /// A modulation tap an instrument let go of, or never took.
    ModTap(Arc<phosphor_plugin::modtap::ModTap>),
    /// LFO curves an instrument let go of, or never took.
    Curves(Arc<[phosphor_plugin::curve::Curve]>),
    /// A track's automation lanes a newer list replaced: the last reference
    /// on a lane's points is the free of them.
    Envelopes(Arc<crate::envelope::Envelopes>),
    /// The tempo map or chord track a newer one replaced.
    TempoMap(Arc<TempoMap>),
    ChordMap(Arc<crate::chord_map::ChordMap>),
    /// A record tap a newer one replaced: the last handles on a ring are
    /// the free of the ring.
    Tap(crate::record_tap::RecordTap),
    /// An effect's tap a newer one replaced, or a closed panel let go of.
    FxTap(crate::fx::tap::FxTap),
    /// A bus's or the master's handle a newer one replaced.
    Handle(Arc<TrackHandle>),
    /// A circle's chain a playground player is done with — see
    /// [`playground::LoopFx`].
    Chain(FxChain),
    /// A compensation plan, holding the delay lines it replaced.
    Compensation(Box<Compensation>),
    /// New delays for the lines as they are, once told.
    Retime(Box<compensation::Retime>),
    /// A removed track's delay line.
    DelayLine(compensation::DelayLine),
    /// The interface's input a newer one replaced — another device chosen
    /// on the setup card — or a capture of the computer's sound that
    /// stopped or moved to another app.
    Input(crate::audio_input::InputReceiver),
    /// Pad-tap buffers a newer pad key replaced. See [`pad_keys`].
    PadTaps(Box<PadTaps>),
    /// A clip taken off a track, its events and recording with it: a
    /// dense recorded clip's note list is a large free.
    Clip(crate::clip::MidiClip),
    /// A clip's events an edit replaced.
    Events(Vec<crate::clip::ClipEvent>),
    /// A removed track, whole: its instrument, inserts, buffers, record
    /// list and clips, the better part of a megabyte to free.
    Track(AudioTrack),
}

impl Mixer {
    /// The mixer the audio callback runs: its worker threads ask to be
    /// scheduled as real-time audio. Starts threads, so it is built before
    /// the mixer moves to the audio thread, never on it.
    pub fn new(
        command_rx: Receiver<MixerCommand>,
        master_vu: Arc<VuLevels>,
        clip_tx: TakeSender,
        sample_rate: u32,
        max_buffer_size: usize,
    ) -> Self {
        let workers = Workers::new(
            crate::parallel::audio_threads(),
            Some((max_buffer_size as u32, sample_rate)),
        );
        Self::with_workers(command_rx, master_vu, clip_tx, sample_rate, max_buffer_size, workers)
    }

    /// A mixer for rendering a song to a file rather than to a device.
    ///
    /// The same mixer in every respect but one: its worker threads are
    /// ordinary threads. An export runs as fast as the machine allows while
    /// the screen keeps drawing, and real-time priority on a job with no
    /// deadline would only take cores from everything else.
    ///
    /// `threads` counts the calling thread, as [`Mixer::set_threads`] does;
    /// [`crate::parallel::audio_threads`] is what the live engine uses.
    pub fn offline(
        command_rx: Receiver<MixerCommand>,
        master_vu: Arc<VuLevels>,
        clip_tx: TakeSender,
        sample_rate: u32,
        max_buffer_size: usize,
        threads: usize,
    ) -> Self {
        let workers = Workers::new(threads, None);
        let mut mixer = Self::with_workers(command_rx, master_vu, clip_tx, sample_rate, max_buffer_size, workers);
        // Nobody plays along with a render: every track is held back.
        mixer.live_input = false;
        mixer
    }

    fn with_workers(
        command_rx: Receiver<MixerCommand>,
        master_vu: Arc<VuLevels>,
        clip_tx: TakeSender,
        sample_rate: u32,
        max_buffer_size: usize,
        workers: Workers,
    ) -> Self {
        Self {
            tracks: Vec::with_capacity(TRACK_CAPACITY),
            master_vu,
            command_rx,
            clip_tx,
            metronome: Metronome::new(sample_rate as f64),
            practice_click: None,
            practice_beat_phase: 0.0,
            sample_rate,
            max_buffer_size,
            scratch_l: vec![0.0; max_buffer_size],
            scratch_r: vec![0.0; max_buffer_size],
            live_events: Vec::with_capacity(256),
            input: input_block::InputBlock::new(max_buffer_size, crate::audio_input::MAX_INPUTS),
            // The computer's sound is always stereo.
            computer: input_block::InputBlock::new(max_buffer_size, crate::audio_input::LEAST_WIDTH),
            test_tone: None,
            set_tap: None,
            recording_set: false,
            scope_tap: None,
            fx_tap_at: None,
            midi_fx_scratch: Vec::with_capacity(crate::midi_fx::MIDI_FX_EVENT_CAPACITY),
            last_window: None,
            loop_pass: 0,
            limiter: MasterLimiter::new(sample_rate),
            limiter_gr: GrBallistics::new(),
            limiting: true,
            mono_check: false,
            live_input: true,
            limiter_gr_meter: Arc::new(GrMeter::new()),
            returns: std::array::from_fn(|_| BusStrip::new(sample_rate, max_buffer_size)),
            master_chain: FxChain::new(sample_rate),
            master_handle: None,
            fx_scratch: FxScratch::new(max_buffer_size),
            feed_scratch: feeds::FeedScratch::new(max_buffer_size),
            key_listen: None,
            was_playing: false,
            discard_recording: false,
            was_counting: false,
            workers,
            retire: None,
            direct_pdc: None,
            stems: None,
            growing: None,
            pdc_total: 0,
            tempo_map: Arc::new(TempoMap::default()),
            tempo_map_fresh: false,
            chord_map: Arc::new(crate::chord_map::ChordMap::default()),
            has_groups: false,
            lfo_free_frames: 0,
            playground: playground::Playground::new(sample_rate, max_buffer_size),
            cue_l: vec![0.0; max_buffer_size],
            cue_r: vec![0.0; max_buffer_size],
            cue_frames: 0,
            callback: count_in::Callback::default(),
            midi_out: None,
            midi_clock: clock_out::MidiClock::default(),
            out_state: midi_out::OutState::default(),
            out_clock: phosphor_midi::out::dll::BlockClock::default(),
            heard_in: std::time::Duration::ZERO,
            follow: clock_follow::Follow::default(),
        }
    }

    /// Point the clock follower's status at one the front end already
    /// holds. Called once, before the mixer reaches the audio thread.
    pub fn set_follow_status(&mut self, status: Arc<FollowStatus>) {
        self.follow.set_status(status);
    }

    /// Move the transport on past the block just rendered: through the
    /// song's tempo map — or, while following a MIDI clock, at the tempo
    /// the master set, the map's tempos standing aside. What the engine
    /// calls after each callback.
    pub fn advance_transport(&mut self, transport: &Transport, frames: usize) {
        if self.follow.on() {
            // A roll partway through the callback plays only its rest.
            let played = self.follow.advanced(transport, frames, self.sample_rate);
            transport.advance(played as u32, self.sample_rate);
        } else {
            transport.advance_on(frames as u32, self.sample_rate, &self.tempo_map);
        }
    }

    /// How long until the next block is heard — the device's word, from
    /// its callback. What MIDI to hardware is stamped against, so a synth
    /// sounds when the speakers do.
    pub fn set_heard_in(&mut self, heard_in: std::time::Duration) {
        self.heard_in = heard_in;
    }

    /// What the playground's players are doing, as the screen reads it.
    /// Handed out before the mixer moves to the audio thread, like the
    /// limiter's meter.
    #[must_use]
    pub fn playground_meter(&self) -> Arc<playground::PlaygroundMeter> {
        self.playground.meter()
    }

    /// Point the playground's meter at one the front end already holds.
    /// Called once, before the mixer reaches the audio thread.
    pub fn set_playground_meter(&mut self, meter: Arc<playground::PlaygroundMeter>) {
        self.playground.set_meter(meter);
    }

    /// The last block's cue into `out`, interleaved stereo of the block's
    /// length: what the playground put on the cue, or silence.
    pub fn cue_into(&self, out: &mut [f32]) {
        let frames = (out.len() / 2).min(self.cue_frames);
        for i in 0..frames {
            out[i * 2] = self.cue_l[i];
            out[i * 2 + 1] = self.cue_r[i];
        }
        out[frames * 2..].fill(0.0);
    }

    /// Send what the mix is done with to `to` rather than dropping it on
    /// the audio thread. Called once, before the mixer moves there; see
    /// [`Retired`]. The channel should be bounded and made in advance.
    pub fn retire_into(&mut self, to: Sender<Retired>) {
        self.playground.retire_into(&to);
        self.retire = Some(to);
    }

    /// Hand `item` back, or drop it here when there is nowhere to send it.
    fn retire(&self, item: Retired) {
        retire_to(self.retire.as_ref(), item);
    }
}

/// Hand `item` back down `to`, or drop it here when there is nowhere to
/// send it. It is told it is done with first, here on the audio thread,
/// where a hosted plugin's processing has to stop. The one door every part
/// of the mix retires through — the playground's chains too.
pub(crate) fn retire_to(to: Option<&Sender<Retired>>, mut item: Retired) {
    match &mut item {
        Retired::Instrument(instrument) => instrument.release(),
        Retired::Effect(effect) => effect.release(),
        Retired::Chain(chain) => chain.release(),
        // A removed track's instrument and inserts are told they are done
        // with here, as a replaced one is.
        Retired::Track(track) => {
            if let Some(instrument) = track.instrument.as_mut() {
                instrument.release();
            }
            track.chain.release();
            if let Some(channel) = track.channel.as_mut() {
                channel.release();
            }
        }
        Retired::Compensation(_)
        | Retired::Retime(_)
        | Retired::DelayLine(_)
        | Retired::PadTaps(_)
        | Retired::Clip(_)
        | Retired::Events(_)
        | Retired::MidiFx(_)
        | Retired::ClipAudio(_)
        | Retired::Layers(_)
        | Retired::Phrases(_)
        | Retired::Range(_)
        | Retired::Preview(_)
        | Retired::Chords(_)
        | Retired::Wavetable(_)
        | Retired::ModTap(_)
        | Retired::Curves(_)
        | Retired::TempoMap(_)
        | Retired::Envelopes(_)
        | Retired::ChordMap(_)
        | Retired::Tap(_)
        | Retired::FxTap(_)
        | Retired::Input(_)
        | Retired::Handle(_) => {}
    }
    if let Some(to) = to {
        // A full channel hands the item back, and it drops here — the
        // old behaviour, kept as the fallback rather than a block.
        let _ = to.try_send(item);
    }
}

impl Mixer {

    /// Take the master limiter out, for an offline render of one track on
    /// its own — see `limiting`. Never on the live engine: the limiter is
    /// the one guarantee about what reaches the device.
    pub fn without_limiter(&mut self) {
        self.limiting = false;
    }

    /// The song's tempo and signature map, as the last
    /// [`MixerCommand::SetTempoMap`] left it. The engine advances the
    /// transport through it after each block.
    #[must_use]
    pub fn tempo_map(&self) -> &TempoMap {
        &self.tempo_map
    }

    /// Spread the audio over `threads` threads in all, the audio thread
    /// included; one runs everything on the audio thread. Starts threads,
    /// so never call it on the audio thread.
    pub fn set_threads(&mut self, threads: usize) {
        self.workers = Workers::new(threads, Some((self.max_buffer_size as u32, self.sample_rate)));
    }

    /// How long a block's work runs on the audio thread alone before the
    /// other threads are asked to help. See
    /// [`crate::parallel::Workers::set_help_after`]: the engine tests move it
    /// to prove the choice never changes the sound.
    pub fn set_help_after(&mut self, after: std::time::Duration) {
        self.workers.set_help_after(after);
    }

    /// How many threads the audio is spread over, the audio thread included.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.workers.threads()
    }

    /// The track whose key is being monitored, if any.
    #[must_use]
    pub fn key_listen(&self) -> Option<usize> {
        self.key_listen.map(|listen| listen.track)
    }

    /// The meter the master limiter publishes its gain reduction to.
    ///
    /// Handed out before the mixer moves to the audio thread; the UI holds
    /// the other end of the `Arc` and reads two atomics to draw it.
    #[must_use]
    pub fn limiter_gr_meter(&self) -> Arc<GrMeter> {
        self.limiter_gr_meter.clone()
    }

    /// Point the master limiter's meter at one the front end already holds.
    ///
    /// Called once, before the mixer reaches the audio thread. The engine
    /// creates the meter early — before it knows whether there is a device to
    /// build a mixer for at all — so this is how the two are joined.
    pub fn set_limiter_gr_meter(&mut self, meter: Arc<GrMeter>) {
        self.limiter_gr_meter = meter;
    }

    /// Where the next block's input goes: `frames` frames of the
    /// interface's inputs, [`Mixer::set_input_width`] of them to a frame,
    /// interleaved. The engine fills it from the interface just before
    /// `process`; a block nobody filled has no input at all.
    pub fn input_block(&mut self, frames: usize) -> &mut [f32] {
        self.input.fill(frames)
    }

    /// Where the next block of the computer's own sound goes: `frames`
    /// frames, left and right interleaved — as [`Mixer::input_block`], for
    /// the tracks recording the computer.
    pub fn computer_block(&mut self, frames: usize) -> &mut [f32] {
        self.computer.fill(frames)
    }

    /// How many inputs a frame of [`Mixer::input_block`] carries: the open
    /// input's [`crate::audio_input::InputReceiver::width`], set as it is
    /// taken. The buffer is made wide enough for any, so this never
    /// allocates.
    pub fn set_input_width(&mut self, width: usize) {
        self.input.set_width(width);
    }

    /// An input a newer one replaced, handed back to be dropped off the
    /// audio thread: the last end of its ring is the free of the ring.
    pub fn retire_input(&self, input: crate::audio_input::InputReceiver) {
        self.retire(Retired::Input(input));
    }

    /// The insert chain a command is addressed to, if it exists.
    fn chain_mut(&mut self, target: FxTarget) -> Option<&mut FxChain> {
        match target {
            FxTarget::Track(id) => self
                .tracks
                .iter_mut()
                .find(|t| t.id == id)
                .map(|t| &mut t.chain),
            FxTarget::Return(slot) => Some(&mut self.returns[slot.index()].chain),
            FxTarget::Master => Some(&mut self.master_chain),
        }
    }

    /// The key of insert `slot` on track `track_id`, to set. Only a
    /// track's slots take keys: a return's and the master's hear their own
    /// sum.
    fn slot_key(&mut self, track_id: usize, slot: usize) -> Option<&mut crate::fx::SlotKey> {
        self.tracks.iter_mut().find(|t| t.id == track_id)?.chain.key_mut(slot)
    }

    /// Where a strip's channel processing goes: a track's, a group's or a
    /// return's. The master has none.
    fn channel_mut(&mut self, target: FxTarget) -> Option<&mut Option<Box<dyn Effect>>> {
        match target {
            FxTarget::Track(id) => self.tracks.iter_mut().find(|t| t.id == id).map(|t| &mut t.channel),
            FxTarget::Return(slot) => Some(&mut self.returns[slot.index()].channel),
            FxTarget::Master => None,
        }
    }

    /// Test-only: read a MIDI effect's parameter as the audio thread holds
    /// it, so a test can prove a command landed rather than assume it.
    #[cfg(any(test, feature = "test-introspection"))]
    pub fn midi_fx_param(&self, track_id: usize, slot: usize, index: usize) -> Option<f32> {
        let track = self.tracks.iter().find(|t| t.id == track_id)?;
        Some(track.midi_fx.get(slot)?.fx.get_parameter(index))
    }

    /// Test-only: the note-ons a track's clips hold as the audio thread
    /// holds them — (song tick, key) for each — so a test can prove what
    /// the engine will play rather than what the screen shows.
    #[cfg(any(test, feature = "test-introspection"))]
    pub fn clip_note_ons(&self, track_id: usize) -> Vec<(i64, u8)> {
        let Some(track) = self.tracks.iter().find(|t| t.id == track_id) else { return Vec::new() };
        let mut ons: Vec<(i64, u8)> = track
            .clips
            .iter()
            .flat_map(|c| c.events.iter().filter(|e| e.status & 0xF0 == 0x90 && e.data2 > 0).map(move |e| (c.start_tick + e.tick, e.data1)))
            .collect();
        ons.sort_unstable();
        ons
    }

    /// Test-only: the events a track's instrument was handed in the last
    /// block, (status, key) for each.
    #[cfg(any(test, feature = "test-introspection"))]
    pub fn last_block_events(&self, track_id: usize) -> Vec<(u8, u8)> {
        self.tracks
            .iter()
            .find(|t| t.id == track_id)
            .map(|t| t.plugin_events.iter().map(|e| (e.status, e.data1)).collect())
            .unwrap_or_default()
    }
}

mod audio_clips;
mod bus;
mod clip_fades;
mod clock_follow;
mod clock_out;
mod layer_out;
mod midi_out;
mod command_cost;
mod commands;
mod count_in;
mod envelopes;
mod feeds;
mod frozen;
mod groups;
mod input_block;
mod limiter;
mod live_held;
mod live_midi;
mod mix;
mod inserts;
mod pad_keys;
mod lfo;
mod midi_record;
pub mod playground;
mod process;
mod protocol;
mod reset;
mod shape;
mod sounding;
mod stems;
mod takes;
mod tempo_history;
mod test_tone;
mod track;
mod track_input;
mod track_record;
pub mod compensation;
mod delay_line;
mod growth;
pub use audio_clips::ClipRender;
pub use compensation::{Compensation,Latencies, Replan, Retime, TrackLatency, RETIME_SECONDS};
pub use clock_follow::{FollowState, FollowStatus};
pub use clock_out::{song_position, TICKS_PER_CLOCK, TICKS_PER_SIXTEENTH};
pub use live_midi::{delay_ticks, midi_to_plugin_event, ticks_in_micros};
pub use midi_out::{pan_cc, volume_cc, MidiRoute};
pub use protocol::{mixer_command_channel, MixerCommand, SamplerRange};
pub use takes::{clip_snapshot_channel, RawTake, TakeSender, Takes};
pub use shape::TrackShape;
pub use stems::Stem;
pub use track::AudioTrack;
/// The safety limiter's line, linear, for a limiter in front of it that
/// must keep it idle.
pub use limiter::LIMITER_CEILING as SAFETY_CEILING;

use bus::{is_audible, is_bus, return_bus, strip_gain, BusStrip};
use limiter::MasterLimiter;
use live_midi::event_age_ticks;
use track::{sort_events_by_offset, TrackEventSink};

#[cfg(test)]
use command_cost::{command_cost, COMMAND_BUDGET, HEAVY_COMMAND, MAX_RANGE_PADS, PADS_PER_HEAVY};
#[cfg(test)]
use limiter::LIMITER_CEILING;
#[cfg(test)]
use live_midi::MAX_EVENT_AGE_MICROS;

mod midi_stage;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod retire_tests;
#[cfg(test)]
mod tests_jump;
#[cfg(test)]
mod tests_audio;
#[cfg(test)]
mod tests_fades;
#[cfg(test)]
mod tests_midi_out;
#[cfg(test)]
mod tests_layer_out;
#[cfg(test)]
mod tests_layer_sends;
#[cfg(test)]
mod compensation_tests;
#[cfg(test)]
mod retime_tests;
#[cfg(test)]
mod tests_follow;
#[cfg(test)]
mod tests_clock_follow;
#[cfg(test)]
mod tests_clock_follow_song;
#[cfg(test)]
mod tests_clock_edges;
#[cfg(test)]
mod tests_clock_rough;
#[cfg(test)]
mod tests_clock_sim;
#[cfg(test)]
mod tests_chordulator;
#[cfg(test)]
mod tests_tonnetz;
#[cfg(test)]
mod tests_chance;
#[cfg(test)]
mod tests_sounding;
#[cfg(test)]
mod tests_lfo;
#[cfg(test)]
mod tests_envelopes;
#[cfg(test)]
mod tests_retire_clips;
#[cfg(test)]
mod tests_install;
#[cfg(test)]
mod tests_pressure;
#[cfg(test)]
mod tests_live_held;
#[cfg(test)]
mod tests_takes;
#[cfg(test)]
mod tests_punch;
#[cfg(test)]
mod tests_returns;
#[cfg(test)]
mod tests_computer;
#[cfg(test)]
mod tests_channel_eq;
#[cfg(test)]
mod tests_fx_tap;
#[cfg(test)]
mod tests_pad_keys;
