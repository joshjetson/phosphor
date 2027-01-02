//! One track on the audio thread: its strip's state and buffers, how its
//! sound is made, and the small helpers that fill and commit its events.
//!
//! Moved out of the mixer's own file whole; the rest of a track's work is
//! in the modules beside it — [`track_record`], [`track_input`], [`frozen`],
//! [`midi_stage`], [`lfo`], [`sounding`] and [`live_held`].

use super::*;

/// How many events one track's plugin queue holds before it would have to
/// grow.
///
/// It never grows: the pattern player is handed the queue's remaining room as
/// its budget and stops when it runs out, and clip playback has always fitted
/// inside it. Sized for the densest thing the sequencer can ask for — eight
/// lanes of five-note chords, each with the note-off of whatever it replaced,
/// across the two or three steps a callback can span — plus room for live
/// MIDI on top.
pub(crate) const PLUGIN_EVENT_CAPACITY: usize = 512;

pub struct AudioTrack {
    pub id: usize,
    pub kind: TrackKind,
    pub handle: Arc<TrackHandle>,
    pub instrument: Option<Box<dyn Plugin>>,
    /// The six insert slots, run between the instrument and the fader.
    pub chain: FxChain,
    /// The channel processing — the mixer's EQ — after the inserts and
    /// before the fader and every send. `None` until the front end first
    /// needs it, which is exactly the path every strip took before it
    /// existed. See [`MixerCommand::AddChannel`].
    pub(super) channel: Option<Box<dyn Effect>>,
    /// Where the track sits in the image, −1..=1. See [`pan_gains`].
    pub(super) pan: f32,
    /// Send levels, one a return slot, as linear gains. Zero — off — is
    /// where every one starts, so a session that has never opened a send
    /// mixes exactly as it did before sends existed.
    pub(super) send: [f32; MAX_RETURNS],
    /// This track's instrument's pads, rendered on their own for the
    /// slots keyed off them. `None` until a pad of this track is first
    /// asked for — the buffers come from that slot's spare. See
    /// [`pad_keys`].
    pub(super) pad_taps: Option<Box<PadTaps>>,
    /// Recorded clips on this track's timeline.
    pub clips: Vec<MidiClip>,
    /// The step sequencer on this track, when it has one.
    ///
    /// Boxed because it carries all eight pattern slots — around 19 kB — and
    /// they have no place inside the `Vec<AudioTrack>` that is memcpy'd when
    /// a track is added.
    pub(super) pattern: Option<Box<PatternPlayer>>,
    /// The player an instrument track's first pattern wakes, built with the
    /// track off the audio thread so that first pattern is a move rather
    /// than a 19 kB allocation in the callback. Taken into `pattern` then;
    /// a track that never sequences keeps it unused, 19 kB of heap beside a
    /// track's better part of a megabyte.
    pub(super) pattern_room: Option<Box<PatternPlayer>>,
    /// Where this track is reading its audio clips, on an audio track.
    pub(super) playhead: audio_clips::AudioPlayhead,
    /// Where an audio track's recordings leave the audio thread.
    pub(super) tap: Option<crate::record_tap::RecordTap>,
    /// Where an audio track's recorder is.
    pub(super) recorder: track_record::AudioRecorder,
    /// What an armed audio track hears while it punches in.
    pub(super) auto_input: track_input::AutoInput,
    /// Active recording buffer (when armed + transport recording).
    pub(super) record_buf: RecordBuffer,
    /// The spare lists a track that records notes brings with it, made
    /// with the track and handed to the takes' pool when it is installed —
    /// see [`super::takes`]. Empty from then on.
    pub(super) take_spares: Vec<Vec<crate::clip::ClipEvent>>,
    /// Whether we were recording last buffer (to detect stop).
    pub(super) was_recording: bool,
    /// Last tick position seen during recording (to detect loop wraps).
    pub(super) last_record_tick: i64,
    /// A count-in's early downbeat, waiting for the take to start.
    pub(super) early: super::count_in::EarlyNotes,
    /// Pass one's output: the instrument's sound, and the sidechain tap
    /// every keyed chain reads. Left as the instrument made it.
    pub(super) buf_l: Vec<f32>,
    pub(super) buf_r: Vec<f32>,
    /// Pass two's working copy: the inserts, then the fader, run here so
    /// that `buf_l`/`buf_r` stay a clean tap. See [`inserts`].
    pub(super) work_l: Vec<f32>,
    pub(super) work_r: Vec<f32>,
    /// The dry copy a bypass crossfade in this track's chain needs.
    pub(super) fx_scratch: FxScratch,
    /// Whether any slot of this track's chain is keyed off another track
    /// this block, resolved from the slots' keys before any sound is made:
    /// a keyed strip waits for every instrument (see [`inserts`]).
    pub(super) keyed: bool,
    /// The group this track plays into, by identity, as the front end set
    /// it; and where that group is in the track list, worked out whenever
    /// the list or a membership changes — never in the block. See
    /// [`groups`].
    pub(super) group: Option<usize>,
    pub(super) group_at: Option<usize>,
    /// The track's own sound, rendered, playing in place of its instrument
    /// and inserts: one audio region, read by the track's `playhead`. See
    /// [`frozen`].
    pub(super) frozen: Option<MidiClip>,
    /// Where the frozen track's music ends: a stop from here on lets its
    /// region ring out. See [`MixerCommand::SetFrozen`].
    pub(super) frozen_ring_from: i64,
    /// Kept audible under solo by its family: a child whose group is
    /// soloed, a group with a soloed child. Set each block while anything
    /// is soloed in a song with groups.
    pub(super) solo_kin: bool,
    pub(super) plugin_events: Vec<MidiEvent>,
    /// The clip notes chance left out, whose note-offs are left out with
    /// them. See [`crate::chance::Skipped`].
    pub(super) skipped: crate::chance::Skipped,
    /// The clip notes sounding, so an edit never leaves one hanging. See
    /// [`sounding`].
    pub(super) sounding: sounding::Sounding,
    /// The live keys and pedal this track took, so their releases come
    /// back to it wherever the live target has moved. See [`live_held`].
    /// Boxed so a track still fits the command that installs it without
    /// widening every command in the queue; made with the track, off the
    /// audio thread, and freed with it.
    pub(super) live: Box<live_held::LiveHeld>,
    /// Pre-instrument MIDI effects, run over the assembled event list.
    pub(super) midi_fx: Vec<crate::midi_fx::MidiFxSlot>,
    /// Note-offs owed by a slot that was just bypassed or removed, played
    /// into the instrument on the next block so nothing hangs.
    pub(super) midi_fx_owed: Vec<MidiEvent>,
    /// The chord-follow stage's book of held keys. See
    /// [`crate::midi_fx::Follower`].
    pub(super) follower: crate::midi_fx::Follower,
    /// How far the track is held back, after its inserts, to meet the
    /// latest track. See [`compensation`].
    pub(super) pdc: Option<compensation::DelayLine>,
    /// What its instrument feeds the returns itself — a Dream layer's sends
    /// — held back as its dry sound is, a line a return slot fed. See
    /// [`compensation::FeedLines`].
    pub(super) feed_pdc: compensation::FeedLines,
    /// The LFOs on the track's controls. See [`lfo`]. Boxed, with the
    /// lanes below, so a track still fits the command that installs it —
    /// as wide as a pattern block — without widening every command.
    pub(super) lfos: Box<lfo::TrackLfos>,
    /// The automation lanes on the track's controls. See [`envelopes`].
    /// Boxed for the same reason: their cursors are a few kilobytes, made
    /// with the track off the audio thread and freed with it.
    pub(super) env: Box<envelopes::TrackEnvelopes>,
    /// Where the track's notes go out to a hardware synth, if anywhere.
    /// See [`midi_out`].
    pub(super) midi_route: Option<midi_out::MidiRoute>,
    /// Whether the routed track was heard last block, so going quiet —
    /// a mute, another's solo — ends what it had sounding once.
    pub(super) midi_heard: bool,
    /// The CC 7 and CC 10 the routed track last sent, and when — `None`
    /// until the route's first block, which only takes them in: the
    /// synth's own volume is not changed until the player, a lane or an
    /// LFO moves one.
    pub(super) midi_mix: Option<midi_out::MixSent>,
    /// The routes the instrument's own hardware layers have sent on (a
    /// Dream patch's), so a mute, a stop or a full ring lets go of them.
    /// See [`midi_out`]. Boxed, made with the track off the audio thread,
    /// so a track travelling in a command stays no wider than a pattern.
    pub(super) layer_out: Box<layer_out::LayerOut>,
}

impl AudioTrack {
    /// One send set to `gain`, linear, and an LFO on it re-centred there.
    ///
    /// Clamped here rather than at the call site, for the same reason
    /// `TrackConfig::set_volume` is: this multiplies every sample of a bus
    /// feed, and a UI arithmetic slip would otherwise be a full-scale burst.
    pub(super) fn set_send(&mut self, slot: ReturnSlot, gain: f32) {
        let gain = if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0) };
        self.send[slot.index()] = gain;
        self.rebase_lfos(crate::modulation::Target::Send(slot), gain);
    }
    /// Pass one's expensive half: this track's sound — its audio clips on
    /// an audio track, its instrument playing the events assembled for it
    /// on any other — into its own buffers. Touches nothing but this track,
    /// so every track's can run at once.
    pub(super) fn render_source(
        &mut self,
        frames: usize,
        audio: &audio_clips::AudioBlock,
        inputs: super::input_block::Inputs<'_>,
        context: &FxContext<'_>,
    ) {
        if let Some(region) = &self.frozen {
            let region = std::slice::from_ref(region);
            let ring = Some(self.frozen_ring_from);
            self.playhead.render(region, audio, ring, &mut self.buf_l[..frames], &mut self.buf_r[..frames]);
            return;
        }
        if self.kind == TrackKind::Audio {
            self.auto_input.aim(audio, self.handle.config.is_armed());
            self.playhead.render(&self.clips, audio, None, &mut self.buf_l[..frames], &mut self.buf_r[..frames]);
            self.ride_clips(frames);
            self.take_input(inputs, frames, crate::engine::vu_release(frames, context.sample_rate));
        }
        if self.lfos.steps_instrument(&self.env) {
            self.play_stepped(frames, context);
        } else if let Some(ref mut instrument) = self.instrument {
            let out_l = &mut self.buf_l[..frames];
            let out_r = &mut self.buf_r[..frames];
            let mut out_slices: [&mut [f32]; 2] = [out_l, out_r];
            instrument.transport(&context.transport);
            // Its pads beside its mix only while a track keys off one; they
            // arrive begun (`pad_keys`).
            let taps = self.pad_taps.as_deref_mut().filter(|taps| !taps.is_empty());
            crate::rest::play_instrument(instrument.as_mut(), &mut out_slices, &self.plugin_events, taps);
        }
    }

    /// This track's inserts, when nothing keys them: they read only this
    /// track, so they can follow its instrument in the same job. A keyed
    /// strip waits for every instrument instead (see [`inserts`]).
    pub(super) fn render_unkeyed_strip(&mut self, frames: usize, key_listen: Option<KeyListen>, context: &FxContext<'_>) {
        debug_assert!(!self.keyed);
        inserts::run_strip(
            (&mut self.chain, &mut self.channel, &self.lfos, &mut self.env),
            (&self.buf_l[..frames], &self.buf_r[..frames]),
            &NO_KEYS,
            (&mut self.work_l[..frames], &mut self.work_r[..frames]),
            &mut self.fx_scratch,
            inserts::listened_slot(key_listen, self.id),
            context,
        );
    }

    /// A track ready to install, everything it will ever need allocated
    /// here. Built off the audio thread — see [`TrackShape`] — so that
    /// installing it is a move.
    pub fn new(handle: Arc<TrackHandle>, sample_rate: u32, max_buffer_size: usize) -> Self {
        let handle_kind = handle.kind;
        Self {
            id: handle.id,
            kind: handle.kind,
            handle,
            instrument: None,
            chain: FxChain::new(sample_rate),
            channel: None,
            pan: 0.0,
            send: [0.0; MAX_RETURNS],
            pad_taps: None,
            // Room made with the track, among its buffers, so a clip made
            // later never grows the list in the callback — past this many
            // on one track it would, once.
            clips: Vec::with_capacity(CLIP_ROOM),
            pattern: None,
            // Only an instrument track plays notes, so only one can use it.
            pattern_room: (handle_kind == TrackKind::Instrument).then(|| Box::new(PatternPlayer::new())),
            playhead: audio_clips::AudioPlayhead::default(),
            tap: None,
            recorder: track_record::AudioRecorder::default(),
            auto_input: track_input::AutoInput::default(),
            record_buf: RecordBuffer::new(),
            take_spares: if handle_kind == TrackKind::Instrument { takes::spares_for_a_track() } else { Vec::new() },
            was_recording: false,
            last_record_tick: -1,
            early: Default::default(),
            buf_l: vec![0.0; max_buffer_size],
            buf_r: vec![0.0; max_buffer_size],
            work_l: vec![0.0; max_buffer_size],
            work_r: vec![0.0; max_buffer_size],
            fx_scratch: FxScratch::new(max_buffer_size),
            keyed: false,
            group: None,
            group_at: None,
            frozen: None,
            frozen_ring_from: i64::MAX,
            solo_kin: false,
            plugin_events: Vec::with_capacity(PLUGIN_EVENT_CAPACITY),
            skipped: crate::chance::Skipped::default(),
            sounding: sounding::Sounding::default(),
            live: Box::default(),
            midi_fx: Vec::with_capacity(crate::midi_fx::MAX_MIDI_FX_SLOTS),
            // Room for every key's off: the follow stage can owe one per
            // pitch when the transport stops.
            midi_fx_owed: Vec::with_capacity(128),
            follower: crate::midi_fx::Follower::new(),
            pdc: None,
            feed_pdc: Box::default(),
            lfos: Box::default(),
            env: Box::default(),
            midi_route: None,
            midi_heard: false,
            midi_mix: None,
            layer_out: Box::default(),
        }
    }
}

/// Writes pattern events straight into a track's plugin queue.
///
/// The conversion from song time to buffer position happens here, through
/// [`PlaybackWindow::sample_offset`] — the same call clip playback makes a few
/// lines further down, which is what "a pattern step and a clip note on the
/// same beat land on the same sample" rests on.
///
/// The queue is never grown. When it is full the sink refuses, and the
/// generator stops rather than dropping events out of the middle of a step.
pub(super) struct TrackEventSink<'a> {
    pub(super) events: &'a mut Vec<MidiEvent>,
    pub(super) window: &'a PlaybackWindow,
}

impl EventSink for TrackEventSink<'_> {
    fn accept(&mut self, event: PatternEvent) -> bool {
        if self.events.len() >= self.events.capacity() {
            return false;
        }
        self.events.push(MidiEvent {
            sample_offset: self.window.sample_offset(event.tick),
            status: event.status,
            data1: event.data1,
            data2: event.data2,
        });
        true
    }
}

/// Put a track's events in the order the instrument will read them.
///
/// A hand-written insertion sort, and not for speed: `slice::sort_by_key` is
/// a merge sort that allocates a scratch buffer past twenty elements, which
/// on the audio thread is exactly the thing this whole crate is arranged to
/// avoid. These lists are short and arrive nearly sorted — clips are stored
/// in tick order and a pattern generates step by step — so the insertion sort
/// is linear in practice as well as allocation-free.
///
/// Stable, which is load-bearing: a note-off written before a note-on at the
/// same offset has to stay before it, or a pattern switch kills the voice it
/// just started.
pub(super) fn sort_events_by_offset(events: &mut [MidiEvent]) {
    for i in 1..events.len() {
        let mut j = i;
        while j > 0 && events[j - 1].sample_offset > events[j].sample_offset {
            events.swap(j - 1, j);
            j -= 1;
        }
    }
}
