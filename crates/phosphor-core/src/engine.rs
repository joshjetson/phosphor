//! The audio engine: owns the transport, synth, MIDI routing,
//! and drives the audio callback.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crossbeam_channel::Sender;
use phosphor_midi::message::MidiMessage;
use phosphor_midi::ring::MidiRingReceiver;
use phosphor_plugin::{MidiEvent, Plugin};

use crate::mixer::{Mixer, MixerCommand, midi_to_plugin_event, mixer_command_channel};
use crate::project::TrackHandle;
use crate::transport::Transport;
use crate::EngineConfig;

/// Shared VU meter levels — written by audio thread, read by UI thread.
/// Stored as f32 bits in AtomicU32 (lock-free, no allocation).
#[derive(Debug)]
pub struct VuLevels {
    /// Peak level (0.0..1.0) — decays over time.
    pub peak_l: AtomicU32,
    pub peak_r: AtomicU32,
    /// Set when a block's peak reached full scale, until the UI takes it.
    /// The level above has already started falling by the time a frame is
    /// drawn, so a clip read off it would be missed or late; this is the
    /// clip light's own latch, one relaxed store on the audio side.
    over: AtomicBool,
}

impl Default for VuLevels {
    fn default() -> Self { Self::new() }
}

impl VuLevels {
    pub fn new() -> Self {
        Self {
            peak_l: AtomicU32::new(0),
            peak_r: AtomicU32::new(0),
            over: AtomicBool::new(false),
        }
    }

    /// Whether a peak has reached full scale since the last time this was
    /// asked — and clear it, so each clip is told once.
    pub fn take_over(&self) -> bool {
        self.over.swap(false, Ordering::Relaxed)
    }

    pub fn set(&self, l: f32, r: f32) {
        self.peak_l.store(l.to_bits(), Ordering::Relaxed);
        self.peak_r.store(r.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> (f32, f32) {
        (
            f32::from_bits(self.peak_l.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_r.load(Ordering::Relaxed)),
        )
    }

    /// One block's peaks onto the meter: a louder peak is taken at once, a
    /// quieter one lets the meter fall by `release` (see [`vu_release`]).
    ///
    /// The comparison is `>=` rather than `>`: a steady signal produces the
    /// same peak every block, and a strict `>` took the fall on every one of
    /// them, so the meter flickered on a tone that was not moving. Holding
    /// on equality never reads high — it only holds a level the signal is
    /// still producing.
    pub fn publish(&self, peak_l: f32, peak_r: f32, release: f32) {
        if peak_l >= 1.0 || peak_r >= 1.0 {
            self.over.store(true, Ordering::Relaxed);
        }
        let (old_l, old_r) = self.get();
        self.set(
            if peak_l >= old_l { peak_l } else { old_l * release },
            if peak_r >= old_r { peak_r } else { old_r * release },
        );
    }
}

/// How fast a meter falls once the signal drops, in dB a second.
///
/// The fall used to be a fixed 0.85 a block — about 60 ms per 10 dB at the
/// usual block size, and faster still at a small one. The track meters are
/// three cells of 10 dB, drawn about 30 times a second, so a drum hit lit a
/// cell for a frame or two and the meter sat dark most of the time it was
/// playing. Twenty decibels a second is a peak meter's usual fall (IEC
/// 60268-10's is 20 dB in 1.5 to 2.8 s, a DAW channel's a little quicker):
/// a hit holds a cell for half a second, so a groove reads as a level.
pub const VU_RELEASE_DB_PER_SEC: f32 = 20.0;

/// The factor a meter falls by over a block of `frames` at `sample_rate`:
/// a time, not a count of blocks, so it falls at the same speed whatever
/// the device's block size. One `powf`, worked out once a block for all
/// the strips' meters (and once more per audio track for its input meter,
/// which is filled in that track's own job).
#[must_use]
pub fn vu_release(frames: usize, sample_rate: f32) -> f32 {
    10f32.powf(-VU_RELEASE_DB_PER_SEC * frames as f32 / (20.0 * sample_rate.max(1.0)))
}

/// The core audio engine. Lives on the audio thread.
///
/// The engine is split into two parts:
/// - `EngineShared`: read from any thread (transport, config)
/// - `EngineAudio`: owned by the audio callback (synth, MIDI receiver)
pub struct EngineShared {
    pub config: EngineConfig,
    pub transport: Arc<Transport>,
    pub panic_flag: Arc<AtomicBool>,
    /// Real-time VU meter levels from the audio thread (master bus).
    pub vu_levels: Arc<VuLevels>,
    /// Send commands to the mixer (add/remove tracks, set instruments).
    pub mixer_command_tx: Sender<MixerCommand>,
    /// Per-track handles for UI to read VU / write mute/solo/arm/volume.
    pub track_handles: Vec<Arc<TrackHandle>>,
    /// Callbacks that took longer than the audio they rendered, counted on
    /// the audio thread and read by the UI. A missed deadline here does not
    /// glitch — it *stretches time*: the transport advances per callback,
    /// so a machine that cannot keep up plays everything slower while every
    /// number on the screen stays right. That once read as "the whole
    /// application has the wrong tempo" and took a day of measurement to
    /// disprove; now it is a counter and a warning instead.
    pub overruns: Arc<std::sync::atomic::AtomicU32>,
}

impl EngineShared {
    pub fn new(config: EngineConfig) -> Self {
        let (tx, _rx) = mixer_command_channel();
        Self {
            config,
            transport: Arc::new(Transport::new(120.0)),
            panic_flag: Arc::new(AtomicBool::new(false)),
            vu_levels: Arc::new(VuLevels::new()),
            mixer_command_tx: tx,
            track_handles: Vec::new(),
            overruns: Arc::new(std::sync::atomic::AtomicU32::new(0)),
        }
    }

    /// Create shared state with a specific command sender (for wiring to a mixer).
    pub fn with_command_tx(config: EngineConfig, tx: Sender<MixerCommand>) -> Self {
        Self {
            config,
            transport: Arc::new(Transport::new(120.0)),
            panic_flag: Arc::new(AtomicBool::new(false)),
            vu_levels: Arc::new(VuLevels::new()),
            mixer_command_tx: tx,
            track_handles: Vec::new(),
            overruns: Arc::new(std::sync::atomic::AtomicU32::new(0)),
        }
    }

    /// Trigger a panic — kills all sound on next audio callback.
    pub fn panic(&self) {
        self.panic_flag.store(true, Ordering::Relaxed);
    }
}

/// A source of input on the audio thread: the ring it reads, and where a
/// newer ring arrives from.
#[derive(Default)]
struct InputSlot {
    live: Option<crate::audio_input::InputReceiver>,
    handoff: Option<crossbeam_channel::Receiver<crate::audio_input::InputReceiver>>,
}

impl InputSlot {
    /// A newer ring, if one has arrived, takes the old one's place; the
    /// old one is answered, to go back and be dropped off this thread. One
    /// try on a channel that never allocates.
    fn refresh(&mut self) -> Option<crate::audio_input::InputReceiver> {
        let fresh = self.handoff.as_ref()?.try_recv().ok()?;
        self.live.replace(fresh)
    }
}

/// Audio-thread-only state. NOT Send — lives inside the audio callback closure.
pub struct EngineAudio {
    channels: u16,
    sample_rate: u32,
    synth: Box<dyn Plugin>,
    midi_rx: Option<MidiRingReceiver>,
    panic_flag: Arc<AtomicBool>,
    vu_levels: Arc<VuLevels>,
    /// Scratch buffer for MIDI events (reused to avoid allocation).
    midi_scratch: Vec<MidiMessage>,
    /// Plugin-format MIDI events for the current buffer.
    plugin_events: Vec<MidiEvent>,
    /// Scratch audio buffers for plugin output.
    plugin_buf_l: Vec<f32>,
    plugin_buf_r: Vec<f32>,
    /// Per-track mixer. Processes all tracks and mixes to master.
    mixer: Option<Mixer>,
    /// See [`EngineShared::overruns`]. `None` on the paths that never
    /// wired one (tests, the legacy engine).
    overruns: Option<Arc<std::sync::atomic::AtomicU32>>,
    /// Whether this thread has asked to run as real-time audio yet.
    promoted: bool,
    /// The interface's input, when there is one — see [`crate::audio_input`].
    /// It is opened only when something needs it — opening one is what
    /// makes macOS ask for the microphone, and a player who never records
    /// should never be asked — by which time this side is already on the
    /// audio thread, so it arrives through the slot's handoff.
    input: InputSlot,
    /// The computer's own sound, while a track records it — see
    /// [`crate::computer_audio`]. Arrives the same way.
    computer: InputSlot,
    /// How long until the block being rendered is heard, as the device
    /// last said. What the input's round trip is measured against.
    heard_in: std::time::Duration,
    /// Each block is timed against a device's deadline. Off while the
    /// silent clock drives: it renders a late block straight away rather
    /// than stretching time, and counts the time it does lose itself — see
    /// [`crate::silent_clock`].
    timed: bool,
}

impl EngineAudio {
    pub fn new(
        config: &EngineConfig,
        synth: Box<dyn Plugin>,
        midi_rx: Option<MidiRingReceiver>,
        panic_flag: Arc<AtomicBool>,
        vu_levels: Arc<VuLevels>,
    ) -> Self {
        let buf_size = config.buffer_size as usize;
        let mut s = Self {
            channels: 2,
            sample_rate: config.sample_rate,
            synth,
            midi_rx,
            panic_flag,
            vu_levels,
            midi_scratch: Vec::with_capacity(256),
            plugin_events: Vec::with_capacity(256),
            plugin_buf_l: vec![0.0; buf_size],
            plugin_buf_r: vec![0.0; buf_size],
            mixer: None,
            overruns: None,
            promoted: false,
            input: InputSlot::default(),
            computer: InputSlot::default(),
            heard_in: std::time::Duration::ZERO,
            timed: true,
        };
        s.synth.init(config.sample_rate as f64, buf_size);
        s
    }

    /// Create an EngineAudio with a mixer instead of a single synth.
    pub fn with_mixer(
        config: &EngineConfig,
        mixer: Mixer,
        midi_rx: Option<MidiRingReceiver>,
        panic_flag: Arc<AtomicBool>,
        vu_levels: Arc<VuLevels>,
    ) -> Self {
        let buf_size = config.buffer_size as usize;
        // We still need a dummy synth for the legacy code path;
        // when the mixer is present, the synth is not used.
        use phosphor_plugin::{ParameterInfo, PluginCategory, PluginInfo};
        struct NullPlugin;
        impl Plugin for NullPlugin {
            fn info(&self) -> PluginInfo {
                PluginInfo {
                    name: "null".into(),
                    version: "0".into(),
                    author: "".into(),
                    category: PluginCategory::Utility,
                }
            }
            fn init(&mut self, _sr: f64, _bs: usize) {}
            fn process(
                &mut self,
                _i: &[&[f32]],
                _o: &mut [&mut [f32]],
                _m: &[MidiEvent],
            ) {
            }
            fn parameter_count(&self) -> usize { 0 }
            fn parameter_info(&self, _: usize) -> Option<ParameterInfo> { None }
            fn get_parameter(&self, _: usize) -> f32 { 0.0 }
            fn set_parameter(&mut self, _: usize, _: f32) {}
            fn reset(&mut self) {}
        }

        Self {
            channels: 2,
            sample_rate: config.sample_rate,
            synth: Box::new(NullPlugin),
            midi_rx,
            panic_flag,
            vu_levels,
            midi_scratch: Vec::with_capacity(256),
            plugin_events: Vec::with_capacity(256),
            plugin_buf_l: vec![0.0; buf_size],
            plugin_buf_r: vec![0.0; buf_size],
            mixer: Some(mixer),
            overruns: None,
            promoted: false,
            input: InputSlot::default(),
            computer: InputSlot::default(),
            heard_in: std::time::Duration::ZERO,
            timed: true,
        }
    }

    /// Where the interface's input will arrive from, whenever it is opened:
    /// the callback takes it from `handoff` — once, a pointer moved off a
    /// bounded channel that never allocates — and from then on takes a
    /// block of it each time it renders one.
    pub fn take_input_from(&mut self, handoff: crossbeam_channel::Receiver<crate::audio_input::InputReceiver>) {
        self.input.handoff = Some(handoff);
    }

    /// Where a capture of the computer's own sound arrives from, the same
    /// way: each block the callback takes one block of it, for the tracks
    /// recording the computer.
    pub fn take_computer_from(&mut self, handoff: crossbeam_channel::Receiver<crate::audio_input::InputReceiver>) {
        self.computer.handoff = Some(handoff);
    }

    /// How long until the block about to be rendered is heard — the
    /// device's word, from its callback, just before `process`.
    pub fn set_heard_in(&mut self, heard_in: std::time::Duration) {
        self.heard_in = heard_in;
    }

    /// Give the callback the shared overrun counter to report into.
    pub fn wire_overruns(&mut self, counter: Arc<std::sync::atomic::AtomicU32>) {
        self.overruns = Some(counter);
    }

    /// The counter [`Self::wire_overruns`] gave, for a driver that keeps
    /// its own time to report into.
    pub(crate) fn overrun_counter(&self) -> Option<Arc<std::sync::atomic::AtomicU32>> {
        self.overruns.clone()
    }

    /// Whether the next block is timed against a device's deadline.
    pub(crate) fn set_timed(&mut self, timed: bool) {
        self.timed = timed;
    }

    /// The cue of the block [`EngineAudio::process`] just rendered, into
    /// `out` (interleaved stereo, the block's length): the playground's
    /// pre-fader listen, or silence. See [`crate::cue`].
    pub fn cue_into(&self, out: &mut [f32]) {
        match self.mixer.as_ref() {
            Some(mixer) => mixer.cue_into(out),
            None => out.fill(0.0),
        }
    }

    /// Drain and discard any pending MIDI events. Call before starting
    /// the audio stream to flush controller init bursts.
    pub fn flush_midi(&mut self) {
        if let Some(rx) = &mut self.midi_rx {
            self.midi_scratch.clear();
            rx.drain_into(&mut self.midi_scratch);
            if !self.midi_scratch.is_empty() {
                tracing::info!("Flushed {} stale MIDI events", self.midi_scratch.len());
            }
            self.midi_scratch.clear();
        }
    }

    /// Process one interleaved audio buffer. Called from the audio thread.
    ///
    /// `output` is interleaved: [L0, R0, L1, R1, ...]
    pub fn process(&mut self, output: &mut [f32], transport: &Transport) {
        // The whole callback in flush-to-zero, including the reset and the
        // single-synth path that do not go through the mixer. See
        // [`crate::denormal`].
        let _no_denormals = crate::denormal::NoDenormals::new();

        // On Linux nothing else asks for the callback's thread to be
        // scheduled as real-time audio, so it asks itself, once, on the
        // first callback — the only place that is that thread. macOS and
        // Windows already run the callback at real-time priority. See
        // [`crate::realtime`].
        if !self.promoted {
            self.promoted = true;
            #[cfg(target_os = "linux")]
            crate::realtime::promote_current_thread(
                (output.len() / usize::from(self.channels.max(1))) as u32,
                self.sample_rate,
            );
        }

        // Check panic flag — kill all sound immediately
        if self.panic_flag.swap(false, Ordering::Relaxed) {
            self.synth.reset();
            // A playground still playing is the song stopping under it:
            // the mixer spares the decks, and the block renders on rather
            // than dropping out from under them.
            let spared = self.mixer.as_mut().is_some_and(Mixer::panic);
            if !spared {
                output.fill(0.0);
                return;
            }
        }

        let num_frames = output.len() / self.channels as usize;

        // Drain MIDI from ring buffer
        self.midi_scratch.clear();
        if let Some(rx) = &mut self.midi_rx {
            rx.drain_into(&mut self.midi_scratch);
        }

        // If we have a mixer, delegate to it
        if let Some(ref mut mixer) = self.mixer {
            // Timed against the deadline: a callback that takes longer
            // than the audio it renders does not glitch, it stretches
            // time, because the transport advances per callback. The
            // counter is the only honest witness — see
            // [`EngineShared::overruns`]. `Instant::now` is a clock read,
            // safe on this thread.
            let started = std::time::Instant::now();
            // A newer input — the first, or another device chosen — takes
            // the old one's place, which goes back to be dropped off this
            // thread. One try on a channel that never allocates.
            if let Some(old) = self.input.refresh() {
                mixer.retire_input(old);
            }
            if let Some(input) = self.input.live.as_mut() {
                mixer.set_input_width(input.width());
                input.pop_block(mixer.input_block(num_frames), self.heard_in);
            }
            // The computer's sound is captured before it reaches the
            // output, as the mix leaves this callback: so how late it is,
            // is measured to the moment this block is made, not heard.
            if let Some(old) = self.computer.refresh() {
                mixer.retire_input(old);
            }
            if let Some(computer) = self.computer.live.as_mut() {
                computer.pop_block(mixer.computer_block(num_frames), std::time::Duration::ZERO);
            }
            mixer.set_heard_in(self.heard_in);
            mixer.process(output, &self.midi_scratch, transport);
            // Advance transport after processing (so playback reads the
            // pre-advance position), through the song's tempo map — or at
            // the tempo a followed MIDI clock set.
            mixer.advance_transport(transport, num_frames);
            if let Some(overruns) = self.overruns.as_ref().filter(|_| self.timed) {
                let budget_us =
                    (num_frames as u64 * 1_000_000) / u64::from(self.sample_rate.max(1));
                if started.elapsed().as_micros() as u64 > budget_us {
                    overruns.fetch_add(1, Ordering::Relaxed);
                }
            }
            return;
        }

        // Legacy single-synth path (for tests and backward compat)
        // Ensure scratch buffers are big enough
        if self.plugin_buf_l.len() < num_frames {
            self.plugin_buf_l.resize(num_frames, 0.0);
            self.plugin_buf_r.resize(num_frames, 0.0);
        }

        // Convert MIDI to plugin events
        self.plugin_events.clear();
        for msg in &self.midi_scratch {
            if let Some(ev) = midi_to_plugin_event(msg) {
                self.plugin_events.push(ev);
            }
        }

        // Clear plugin output buffers
        self.plugin_buf_l[..num_frames].fill(0.0);
        self.plugin_buf_r[..num_frames].fill(0.0);

        // Process synth
        {
            let mut outputs: [&mut [f32]; 2] = [
                &mut self.plugin_buf_l[..num_frames],
                &mut self.plugin_buf_r[..num_frames],
            ];
            self.synth.process(&[], &mut outputs, &self.plugin_events);
        }

        // Interleave into output and compute peak levels
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        for i in 0..num_frames {
            let idx = i * self.channels as usize;
            let l = self.plugin_buf_l[i];
            output[idx] = l;
            peak_l = peak_l.max(l.abs());
            if self.channels >= 2 {
                let r = self.plugin_buf_r[i];
                output[idx + 1] = r;
                peak_r = peak_r.max(r.abs());
            }
        }

        self.vu_levels.publish(peak_l, peak_r, vu_release(num_frames, self.sample_rate as f32));

        // Advance transport
        transport.advance(num_frames as u32, self.sample_rate);
    }
}

// ── Legacy Engine (for tests and simple use) ──

/// Simple combined engine for tests and the TUI.
pub struct Engine {
    pub shared: EngineShared,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Self {
        let (tx, _rx) = mixer_command_channel();
        Self {
            shared: EngineShared::with_command_tx(config, tx),
        }
    }

    /// Create an engine wired to a mixer command channel.
    pub fn with_command_tx(config: EngineConfig, tx: Sender<MixerCommand>) -> Self {
        Self {
            shared: EngineShared::with_command_tx(config, tx),
        }
    }

    /// Access the transport.
    pub fn transport(&self) -> &Transport {
        &self.shared.transport
    }
}

// Re-export for backward compat with TUI code
impl std::ops::Deref for Engine {
    type Target = EngineShared;
    fn deref(&self) -> &Self::Target {
        &self.shared
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::synth::PhosphorSynth;
    use phosphor_midi::ring::midi_ring_buffer;
    use phosphor_midi::message::MidiMessage;

    fn test_engine(midi_rx: Option<MidiRingReceiver>) -> (EngineAudio, Arc<Transport>) {
        let config = EngineConfig { buffer_size: 64, sample_rate: 44100 };
        let transport = Arc::new(Transport::new(120.0));
        let panic_flag = Arc::new(AtomicBool::new(false));
        let vu_levels = Arc::new(VuLevels::new());
        let synth = Box::new(PhosphorSynth::new());
        let engine = EngineAudio::new(&config, synth, midi_rx, panic_flag, vu_levels);
        (engine, transport)
    }

    #[test]
    fn engine_produces_silence_with_no_midi() {
        let (mut engine, transport) = test_engine(None);
        let mut output = vec![0.0f32; 128]; // 64 frames stereo
        engine.process(&mut output, &transport);
        assert!(output.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn engine_produces_sound_from_midi() {
        let (mut tx, rx) = midi_ring_buffer();
        let (mut engine, transport) = test_engine(Some(rx));

        // Send note on
        let msg = MidiMessage::from_bytes(&[0x90, 60, 100]).unwrap();
        tx.push(msg);

        let mut output = vec![0.0f32; 512]; // 256 frames stereo
        engine.process(&mut output, &transport);

        let peak = output.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        // Threshold is "audibly not silence", not a level check: 256 frames is
        // 6 ms, so this only catches the start of the attack, and the
        // instruments carry a deep headroom trim on their output.
        assert!(peak > 0.001, "Should produce sound from MIDI, peak={peak}");
    }

    #[test]
    fn engine_output_is_stereo() {
        let (mut tx, rx) = midi_ring_buffer();
        let (mut engine, transport) = test_engine(Some(rx));

        let msg = MidiMessage::from_bytes(&[0x90, 60, 100]).unwrap();
        tx.push(msg);

        let mut output = vec![0.0f32; 128];
        engine.process(&mut output, &transport);

        // Left and right channels should be identical (mono synth)
        for i in 0..64 {
            assert_eq!(output[i * 2], output[i * 2 + 1], "L/R mismatch at frame {i}");
        }
    }

    #[test]
    fn engine_output_always_finite() {
        let (mut tx, rx) = midi_ring_buffer();
        let (mut engine, transport) = test_engine(Some(rx));

        let msg = MidiMessage::from_bytes(&[0x90, 60, 127]).unwrap();
        tx.push(msg);

        for _ in 0..1000 {
            let mut output = vec![0.0f32; 128];
            engine.process(&mut output, &transport);
            assert!(output.iter().all(|s| s.is_finite()));
        }
    }

    #[test]
    fn engine_note_off_leads_to_silence() {
        let (mut tx, rx) = midi_ring_buffer();
        let (mut engine, transport) = test_engine(Some(rx));

        // Note on
        tx.push(MidiMessage::from_bytes(&[0x90, 60, 100]).unwrap());
        let mut output = vec![0.0f32; 128];
        engine.process(&mut output, &transport);

        // Note off
        tx.push(MidiMessage::from_bytes(&[0x80, 60, 0]).unwrap());

        // Process enough for release to finish (exponential decay needs more buffers)
        for _ in 0..500 {
            output.fill(0.0);
            engine.process(&mut output, &transport);
        }

        // Should be silent now
        let peak = output.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak < 0.001, "Should be silent after release, peak={peak}");
    }

    #[test]
    fn engine_advances_transport() {
        let (mut engine, transport) = test_engine(None);
        transport.play();
        let mut output = vec![0.0f32; 128];
        engine.process(&mut output, &transport);
        assert!(transport.position_ticks() > 0);
    }
}
