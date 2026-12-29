//! The one offline renderer: a song through a mixer of its own, as fast as
//! the machine allows, into whatever wants the samples.
//!
//! What you hear is what you get. The song is put into its mixer by
//! [`crate::engine_build`] — the same commands a session load sends the live
//! engine — and played by the same [`Mixer::process`] the audio callback
//! runs, so a render is playback with the device taken away, and the tests
//! hold it to that sample for sample.
//!
//! What it deliberately does not share with playback:
//!
//! * **Handles.** Every track gets a [`engine_build::fresh_handle`] carrying
//!   its mute, solo and fader. The live ones would leak meters, the
//!   sequencer's playhead and any switch the player flips mid-export.
//! * **Workers.** Ordinary threads ([`Mixer::offline`]): no deadline, no
//!   business taking real-time priority.
//! * **The build's pace.** Commands are applied whole before the transport
//!   starts ([`Mixer::apply_pending`]); the live callback spreads them over
//!   blocks under a budget.
//! * **Anything not in the song.** A fresh [`Transport`]: no metronome, no
//!   count-in, no loop, no recording, and no live MIDI.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use phosphor_core::clip::ClipSnapshot;
use phosphor_core::engine::VuLevels;
use phosphor_core::mixer::{clip_snapshot_channel, mixer_command_channel, Mixer, MixerCommand, Stem};
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;
use phosphor_dsp::meter::SilenceWatch;
use phosphor_midi::MidiMessage;

use crate::engine_build;
use crate::state::TrackState;

// ── The engine ──

/// A mixer, its transport and its command channel, run block by block on
/// the calling thread.
///
/// The harness under every offline use of the engine: the renderer below,
/// and the busy song the engine's own tests and the benchmark play
/// ([`crate::busy_song`]).
pub struct Engine {
    mixer: Mixer,
    pub transport: Transport,
    commands: Sender<MixerCommand>,
    takes: phosphor_core::mixer::Takes,
    master_vu: Arc<VuLevels>,
    out: Vec<f32>,
    rate: u32,
}

impl Engine {
    /// An engine whose mixer `build` makes from the channel ends, at `rate`,
    /// in blocks of up to `frames`, stopped at the top of a song at `bpm`.
    pub fn with_mixer(
        rate: u32,
        frames: usize,
        bpm: f64,
        build: impl FnOnce(Receiver<MixerCommand>, Arc<VuLevels>, phosphor_core::mixer::TakeSender) -> Mixer,
    ) -> Self {
        let (commands, rx) = mixer_command_channel();
        let (clip_tx, takes) = clip_snapshot_channel();
        let master_vu = Arc::new(VuLevels::new());
        let mixer = build(rx, Arc::clone(&master_vu), clip_tx);
        Self {
            mixer,
            transport: Transport::new(bpm),
            commands,
            takes,
            master_vu,
            out: vec![0.0; frames * 2],
            rate,
        }
    }

    /// An engine for rendering: an offline mixer over `threads` threads.
    #[must_use]
    pub fn offline(rate: u32, frames: usize, bpm: f64, threads: usize) -> Self {
        Self::with_mixer(rate, frames, bpm, |rx, vu, tx| {
            Mixer::offline(rx, vu, tx, rate, frames, threads)
        })
    }

    /// Queue a command. Applied at the top of the next block, under the
    /// mixer's budget — or all at once by [`Engine::apply_pending`].
    pub fn send(&self, command: MixerCommand) {
        // A track's strip built here, as the live engine's are, so its mixer
        // is given tracks the same way.
        let command = self.mixer.track_shape().built(command);
        // The engine holds the receiver for as long as it holds the sender.
        let _ = self.commands.send(command);
    }

    /// Commands sent and not yet applied. Test-only, like the mixer's own
    /// reads behind the same flag.
    #[cfg(any(test, feature = "test-introspection"))]
    #[must_use]
    pub fn queued(&self) -> usize {
        self.commands.len()
    }

    /// The panic — every tail cut, as the song's stop does. Test-only, like
    /// [`Engine::queued`].
    #[cfg(any(test, feature = "test-introspection"))]
    pub fn panic(&mut self) {
        self.mixer.panic();
    }

    /// The next block's interface input, inputs 1 and 2 interleaved, to
    /// fill before [`Engine::block`] — what an armed audio track hears.
    /// Test-only, like [`Engine::queued`].
    #[cfg(any(test, feature = "test-introspection"))]
    pub fn input_block(&mut self, frames: usize) -> &mut [f32] {
        self.mixer.input_block(frames)
    }

    /// The master limiter out — see [`Mixer::without_limiter`].
    pub fn without_limiter(&mut self) {
        self.mixer.without_limiter();
    }

    /// Apply everything queued now. See [`Mixer::apply_pending`].
    pub fn apply_pending(&mut self) {
        self.mixer.apply_pending();
    }

    /// Render the next `frames` frames with `midi` arriving at the top, move
    /// the transport on, and return the interleaved output.
    pub fn block(&mut self, frames: usize, midi: &[MidiMessage]) -> &[f32] {
        let out = &mut self.out[..frames * 2];
        out.fill(0.0);
        self.mixer.process(out, midi, &self.transport);
        self.transport.advance_on(frames as u32, self.rate, self.mixer.tempo_map());
        out
    }

    /// The master meter, as the last block left it.
    #[must_use]
    pub fn master_vu(&self) -> &VuLevels {
        &self.master_vu
    }

    /// Every take the recorder has committed and nobody has read yet.
    pub fn takes(&self) -> impl Iterator<Item = ClipSnapshot> + '_ {
        self.takes.try_iter()
    }
}

// ── The song ──

/// Everything a render needs, owned: the tracks as the session has them —
/// instruments, the two sends and the master — the tempo map and the chord
/// track.
///
/// A clone of the live tracks is cheap where it matters: sampled audio is
/// behind `Arc`s, so a snapshot copies handles to it, never the audio; and
/// the map is the same `Arc` the screen and the live engine hold.
#[derive(Clone)]
pub struct Song {
    pub tracks: Vec<TrackState>,
    pub tempo: Arc<TempoMap>,
    pub chords: Arc<phosphor_core::chord_map::ChordMap>,
}

impl Song {
    /// The song as the screen has it now: a snapshot of the tracks, the
    /// tempo map the engine is playing, and the chord track's engine form.
    #[must_use]
    pub fn of(nav: &crate::state::NavState) -> Self {
        Self {
            tracks: nav.tracks.clone(),
            tempo: Arc::clone(&nav.tempo),
            chords: Arc::clone(&nav.chord_map),
        }
    }
}

/// Which stretch of the song to render, in ticks, and what happens after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: i64,
    pub end: i64,
    pub tail: bool,
}

/// How quiet the master has to get before a tail is over…
pub const TAIL_FLOOR_DB: f32 = -80.0;
/// …for how long…
pub const TAIL_HOLD_SECONDS: f64 = 0.5;
/// …and the most a tail is ever given, so a self-oscillating delay cannot
/// run an export forever.
pub const TAIL_CAP_SECONDS: f64 = 10.0;

/// The block a render is cut into. Larger than a device's — there is no
/// latency to keep down — and a fixed size, so two renders of the same
/// song are the same samples.
pub const BLOCK: usize = 512;

/// A render's progress, for whoever is watching it from another thread,
/// and the switch that stops it.
#[derive(Debug, Default)]
pub struct Progress {
    /// Frames written so far, tail included.
    pub frames: AtomicU64,
    /// Set once the song itself is done and the tail is ringing out.
    pub ringing: AtomicBool,
    /// Set while a loop still waiting for its tempo render is being
    /// stretched, before the first block.
    pub stretching: AtomicBool,
    /// Set by the watcher to stop the render at the next block. Shared, so
    /// a signal handler can hold it too (the headless export's Ctrl+C).
    pub cancel: Arc<AtomicBool>,
}

/// What a finished render produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rendered {
    /// Frames written, tail included.
    pub frames: u64,
    /// The tail was still sounding at [`TAIL_CAP_SECONDS`] and was cut.
    pub tail_cut: bool,
}

/// Why a render stopped before the end.
#[derive(Debug)]
pub enum Stopped {
    /// [`Progress::cancel`] was set.
    Cancelled,
    /// The sink refused a block.
    Sink(io::Error),
}

/// Frames the song part of `span` lasts at `rate` through the song's tempo
/// map — what the render plays before the tail, and what the progress bar
/// measures against.
#[must_use]
pub fn span_frames(span: Span, rate: u32, tempo: &TempoMap) -> u64 {
    tempo.frames_between(span.start, span.end, rate)
}

/// Render `span` of `song` at `rate` over `threads` threads, handing each
/// block of interleaved stereo to `sink` as it is made.
///
/// The song plays from `span.start` until the playhead reaches `span.end`,
/// then the transport stops — notes held across the edges are dealt with by
/// [`fit_to_span`] — and, with `span.tail`, the mix rings on until it has
/// been under [`TAIL_FLOOR_DB`] for [`TAIL_HOLD_SECONDS`], or for at most
/// [`TAIL_CAP_SECONDS`].
pub fn render(
    song: &Song,
    span: Span,
    rate: u32,
    threads: usize,
    progress: &Progress,
    mut sink: impl FnMut(&[f32]) -> io::Result<()>,
) -> Result<Rendered, Stopped> {
    render_through(song, span, rate, threads, (true, &[]), progress, |block| sink(block.mix))
}

/// [`render`] with the master's limiter out: a track on its own, as its
/// strip makes it, for a freeze — the frozen audio goes back through the
/// track's fader and the live master's own limiter when it plays.
pub fn render_unlimited(
    song: &Song,
    span: Span,
    rate: u32,
    threads: usize,
    progress: &Progress,
    mut sink: impl FnMut(&[f32]) -> io::Result<()>,
) -> Result<Rendered, Stopped> {
    render_through(song, span, rate, threads, (false, &[]), progress, |block| sink(block.mix))
}

/// [`render`], and `stems` taken apart from the same pass (see
/// `phosphor_core::mixer::Stem`): each block hands the sink the mix and
/// every stem, the same frames of each. The tail rings on until the mix
/// and every stem are quiet, so no stem is cut while it still sounds.
pub fn render_stems(
    song: &Song,
    span: Span,
    rate: u32,
    threads: usize,
    stems: &[Stem],
    progress: &Progress,
    sink: impl FnMut(Block<'_>) -> io::Result<()>,
) -> Result<Rendered, Stopped> {
    render_through(song, span, rate, threads, (true, stems), progress, sink)
}

/// One block of a render: the mix, interleaved, and — in a render of
/// stems — each stem, left and right.
pub struct Block<'a> {
    /// The mix, interleaved stereo: what leaves for the speakers.
    pub mix: &'a [f32],
    engine: &'a Engine,
    /// Where in the engine's block these frames start, past the frames a
    /// plugin's delay held back, and how many.
    from: usize,
    frames: usize,
}

impl Block<'_> {
    /// Stem `index` of those the render was asked for, left and right.
    #[must_use]
    pub fn stem(&self, index: usize) -> (&[f32], &[f32]) {
        let (left, right) = self.engine.mixer.stem(index, self.from + self.frames);
        (left.get(self.from..).unwrap_or_default(), right.get(self.from..).unwrap_or_default())
    }
}

fn render_through(
    song: &Song,
    span: Span,
    rate: u32,
    threads: usize,
    (limited, stems): (bool, &[Stem]),
    progress: &Progress,
    mut sink: impl FnMut(Block<'_>) -> io::Result<()>,
) -> Result<Rendered, Stopped> {
    let mut tracks = prepare(&song.tracks, span);
    // A loop still waiting for its render live is rendered here, by the
    // same function, so the file holds what the song plays once it lands.
    if !crate::stretch::follow::bring_current(&mut tracks, &song.tempo, &progress.cancel, &progress.stretching) {
        return Err(Stopped::Cancelled);
    }
    // Plugins are built fresh for the render, from their saved state, on
    // this thread — which is their home for as long as the render runs —
    // and told it is an offline render. The thread's own setting is put back
    // after: a render can run on a thread that hosts the live song's too.
    let live_config = crate::plugins::host::live::audio_config();
    crate::plugins::host::live::set_audio_config(crate::plugins::host::AudioConfig {
        sample_rate: f64::from(rate),
        max_block: BLOCK,
        offline: true,
    });
    let mut engine = Engine::offline(rate, BLOCK, song.tempo.base_bpm(), threads);
    if !limited {
        engine.without_limiter();
    }
    engine.send(MixerCommand::SetTempoMap(Arc::clone(&song.tempo)));
    engine.send(MixerCommand::SetChordMap(Arc::clone(&song.chords)));
    let mut commands = engine_build::song(&tracks, &song.tempo, &song.chords, rate);
    engine_build::frozen(&tracks, &song.tempo, &song.chords, &[], &mut commands);
    // How late the plugins make the mix: the render starts that many frames
    // in and runs that many on past the end, so the file is the song from
    // its first sample rather than the song after a gap.
    // And how much of that is the master's own inserts, which stems do not
    // pass through and are held back by to meet the mix.
    let (late, master_late) = commands
        .iter()
        .find_map(|c| match c {
            MixerCommand::SetCompensation(plan) => Some((plan.total as u64, plan.master)),
            _ => None,
        })
        .unwrap_or((0, 0));
    for command in commands {
        engine.send(command);
    }
    crate::plugins::host::live::set_audio_config(live_config);
    engine.apply_pending();
    if !stems.is_empty() {
        engine.mixer.tap_stems(stems, master_late);
    }
    // Building a big song is the one long step before the first block.
    if progress.cancel.load(Ordering::Relaxed) {
        return Err(Stopped::Cancelled);
    }
    engine.transport.set_position(span.start);
    engine.transport.play();

    let mut written = 0u64;
    let mut skip = late;
    let mut emit = |engine: &mut Engine, frames: usize| -> Result<f32, Stopped> {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(Stopped::Cancelled);
        }
        engine.block(frames, &[]);
        // The plugins the render built answer their requests between
        // blocks, as the screen's do between frames.
        crate::plugins::host::live::service();
        let out = &engine.out[..frames * 2];
        let dropped = skip.min(frames as u64) as usize;
        skip -= dropped as u64;
        if dropped < frames {
            let block = Block { mix: &out[dropped * 2..], engine, from: dropped, frames: frames - dropped };
            sink(block).map_err(Stopped::Sink)?;
        }
        written += (frames - dropped) as u64;
        progress.frames.store(written, Ordering::Relaxed);
        // The tail rings until the stems are quiet too: one can sound
        // under a master that has gone quiet — muted, or cancelling it.
        let stem_peak = (0..stems.len())
            .map(|i| {
                let (left, right) = engine.mixer.stem(i, frames);
                phosphor_dsp::meter::peak(left).max(phosphor_dsp::meter::peak(right))
            })
            .fold(0.0, f32::max);
        Ok(phosphor_dsp::meter::peak(out).max(stem_peak))
    };

    let mut left = span_frames(span, rate, &song.tempo);
    while left > 0 {
        let frames = (left as usize).min(BLOCK);
        emit(&mut engine, frames)?;
        left -= frames as u64;
    }

    // The song is over: the transport stops, which is what releases the
    // sequencers' held steps and flushes the MIDI effects, and the mix is
    // left to ring.
    engine.transport.pause();
    let mut tail_cut = false;
    if !span.tail {
        // The last of the song still in the delay lines.
        let mut left = late;
        while left > 0 {
            let frames = (left as usize).min(BLOCK);
            emit(&mut engine, frames)?;
            left -= frames as u64;
        }
    } else {
        progress.ringing.store(true, Ordering::Relaxed);
        let hold = (TAIL_HOLD_SECONDS * f64::from(rate)) as u64;
        let cap = (TAIL_CAP_SECONDS * f64::from(rate)) as u64;
        let mut silence = SilenceWatch::new(TAIL_FLOOR_DB, hold);
        let mut rung = 0u64;
        loop {
            if rung >= cap {
                tail_cut = true;
                break;
            }
            let frames = ((cap - rung) as usize).min(BLOCK);
            let peak = emit(&mut engine, frames)?;
            rung += frames as u64;
            // Never before the delay lines have given back the song's end.
            if silence.feed(peak, frames as u64) && rung >= late {
                break;
            }
        }
    }
    Ok(Rendered { frames: written, tail_cut })
}

/// The tracks a render plays: fresh handles throughout, and every note
/// fitted to the span.
///
/// Public so the tests can hold the fitting to its rules directly — what a
/// chased note becomes is a tick-exact fact that a rendered waveform can
/// only hint at.
///
/// Notes that start before the span and are still held at its start are
/// chased — moved onto the start with what is left of them — so a brace
/// that begins in the middle of a pad still has the pad in it. Notes still
/// held at the end are let go one tick before it: the transport stops
/// there, and a stop does not send a clip's note-offs, so without this the
/// last chord would hang into the tail and never finish.
#[must_use]
pub fn prepare(tracks: &[TrackState], span: Span) -> Vec<TrackState> {
    let mut tracks = tracks.to_vec();
    for (index, track) in tracks.iter_mut().enumerate() {
        let id = track.mixer_id.or_else(|| track.handle.as_ref().map(|h| h.id)).unwrap_or(usize::MAX);
        // Chance's dice follow the track's seat in the song, not its place
        // in this list: a freeze renders a track on its own.
        let seat = track.seat(index);
        track.handle = Some(engine_build::fresh_handle(track, id));
        track.take_seat(seat as usize);
        for clip in &mut track.clips {
            fit_to_span(clip, span, seat);
        }
    }
    tracks
}

/// One clip's notes, fitted to `span` — see [`prepare`]. Shared with the
/// MIDI export, so a file of the brace holds what a render of it plays.
///
/// A note moved onto the start is left to chance where it was struck, not
/// where it lands: its die is thrown once, at its own tick for the track at
/// `seat`, and it is then sure or silent — as a pattern's step is, which is
/// thrown at its onset.
pub(crate) fn fit_to_span(clip: &mut crate::state::Clip, span: Span, seat: u32) {
    use phosphor_core::chance::{plays, Dice, ALWAYS};
    // A looped clip's repeats are notes like any other here: one held into
    // the span from the repeat before is chased as the engine plays it.
    clip.unroll();
    let last = span.end - 1;
    for note in &mut clip.notes {
        let start = clip.start_tick + note.start_tick;
        let end = start + note.duration_ticks;
        if start < span.start && end > span.start {
            if note.chance < ALWAYS {
                note.muted |= !plays(note.chance, Dice::first_pass(seat), start, note.note);
                note.chance = ALWAYS;
            }
            // The key's pressure stays where it was in time, so the
            // pressure the note had at the start is heard there.
            note.trim_front(span.start - clip.start_tick);
        }
        let start = clip.start_tick + note.start_tick;
        if start < span.end && end >= span.end {
            if start < last {
                note.duration_ticks = last - start;
            } else {
                // Struck on the very last tick, with nowhere to let go of
                // it inside the span: it does not sound at all.
                note.muted = true;
            }
        }
    }
}
