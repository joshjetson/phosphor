//! Keeping time when there is nothing to play through.
//!
//! The transport only moves when the engine renders a block, and until this
//! module the only thing that rendered blocks was the sound card's callback.
//! No sound card — WSL with nothing bridging ALSA to Windows, a server, a
//! device that opens and then never asks for audio — meant no playhead, no
//! step sequencer and no recording: the whole program looked frozen.
//!
//! So the engine has two possible drivers. The device's callback is the
//! usual one. The silent clock is a thread that renders the same blocks
//! through the same [`EngineAudio::process`] at the same pace, timed by the
//! wall clock, and throws the sound away. Everything that hangs off a
//! rendered block — the transport, the sequencer, recording, meters —
//! behaves as it does with a device, because it is the same code.
//!
//! Exactly one driver renders at a time. The engine sits behind a mutex
//! that both only ever *try* to take, so neither waits on the other, and
//! one flag says whose turn it is. The device's callback takes it, uncontended,
//! on every block it renders — one atomic exchange, no waiting, no system
//! call — and the clock only competes for it in the moment of a handover,
//! when the loser renders silence for one block rather than wait.
//!
//! When a device opened, the clock thread also watches it: a callback that
//! has not run for [`STALL`] means the device has stopped, and the clock
//! takes over; a callback that runs steadily again for [`STEADY`] — a laptop
//! waking from sleep — gets the engine back.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::engine::EngineAudio;
use crate::transport::Transport;

/// How long an open device may go without calling before the clock takes
/// over. Far longer than any real buffer, short enough that a player who
/// pressed play sees the playhead start before wondering why it hasn't.
const STALL: Duration = Duration::from_millis(1500);

/// How long a device that has just been opened may take to call for the
/// first time. Longer than [`STALL`]: Bluetooth headphones can take a
/// couple of seconds to wake, and a launch that announced "no sound" and
/// then played would be a false alarm.
const FIRST_CALL: Duration = Duration::from_secs(3);

/// How long a stalled device must call steadily before it gets the engine
/// back. A device that calls once every few seconds never does: time would
/// lurch every time it changed hands.
const STEADY: Duration = Duration::from_secs(1);

/// The longest gap between a device's calls that still counts as steady.
/// Generous, because a shared server's large buffers come ~100 ms apart.
/// A device whose blocks are longer than this never counts as steady and
/// never gets the engine back — no real device runs blocks that long.
const STEADY_GAP: Duration = Duration::from_millis(250);

/// How often the watchdog looks while the device is driving.
const WATCH_EVERY: Duration = Duration::from_millis(100);

/// The largest block the clock renders in: 5.8 ms at 44.1 kHz, small
/// enough that notes played in land as close to where they were played as
/// a device's usual block puts them. An engine sized for less — 64 frames
/// with no device — is rendered at its own size.
const SILENT_BLOCK: usize = 256;

/// How far behind the wall clock the clock may fall before it stops trying
/// to catch up. A sound card that misses its time does not render the gap
/// afterwards, and nor does this: a thread starved for longer starts again
/// from now. That includes sleep on Windows, where `Instant` keeps counting
/// while the machine sleeps; on Linux and macOS it stops, so waking is not
/// seen as lost time at all.
const MAX_LAG: Duration = Duration::from_millis(250);

/// The engine, and which of its two drivers should be turning it.
pub struct EngineDrive {
    audio: Mutex<EngineAudio>,
    transport: Arc<Transport>,
    /// The silent clock's turn rather than the device's.
    silent: AtomicBool,
    /// How many times the device has called. Only ever compared with an
    /// earlier reading, so wrapping is harmless.
    device_calls: AtomicU32,
    /// Tells the clock thread to finish.
    stop: AtomicBool,
    /// The engine's overrun counter, which the clock reports time it lost
    /// into: the top bar's warning means the same thing whoever drives.
    overruns: Option<Arc<AtomicU32>>,
}

impl EngineDrive {
    /// The engine, waiting for a driver: the device's turn until a
    /// [`SilentClock`] says otherwise.
    pub fn new(audio: EngineAudio, transport: Arc<Transport>) -> Arc<Self> {
        let drive = Arc::new(Self {
            overruns: audio.overrun_counter(),
            audio: Mutex::new(audio),
            transport,
            silent: AtomicBool::new(false),
            device_calls: AtomicU32::new(0),
            stop: AtomicBool::new(false),
        });
        // Taken once here, on the thread building the app: on Apple
        // platforms the mutex may allocate the first time it is locked,
        // and otherwise that first time would be the first audio callback.
        drop(drive.audio.try_lock());
        drive
    }

    /// The device callback's whole body: render the block, unless the
    /// clock has the engine, in which case the device plays silence and is
    /// counted as alive.
    pub fn device_block(&self, out: &mut [f32], heard_in: Duration) {
        self.device(out, None, heard_in);
    }

    /// [`EngineDrive::device_block`] with the cue beside it — the cue
    /// output's (see [`crate::cue`]); silence in both when the clock has
    /// the engine.
    pub fn device_block_cued(&self, out: &mut [f32], cue: &mut [f32], heard_in: Duration) {
        self.device(out, Some(cue), heard_in);
    }

    fn device(&self, out: &mut [f32], mut cue: Option<&mut [f32]>, heard_in: Duration) {
        self.device_calls.fetch_add(1, Ordering::Relaxed);
        if self.is_silent() || !self.render(out, Some((heard_in, cue.as_deref_mut()))) {
            out.fill(0.0);
            if let Some(cue) = cue {
                cue.fill(0.0);
            }
        }
    }

    /// The silent clock has the engine.
    pub fn is_silent(&self) -> bool {
        self.silent.load(Ordering::Relaxed)
    }

    /// Render one block, for whichever driver calls: the one path into the
    /// engine. False when the other driver holds it — only possible in the
    /// block where they change hands. `device` is the device's word on
    /// when the block is heard, and where its cue goes; `None` from the
    /// clock, which has no device deadline to be timed against and no
    /// headphones to fill.
    fn render(&self, out: &mut [f32], device: Option<(Duration, Option<&mut [f32]>)>) -> bool {
        let mut audio = match self.audio.try_lock() {
            Ok(audio) => audio,
            // A panic mid-block leaves nothing half-shared that matters
            // more than keeping time; carry on with the engine as it is.
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        audio.set_timed(device.is_some());
        if let Some((heard_in, _)) = device.as_ref() {
            audio.set_heard_in(*heard_in);
        }
        audio.process(out, &self.transport);
        if let Some((_, Some(cue))) = device {
            audio.cue_into(cue);
        }
        true
    }

    /// One turn of the clock thread at `now`: decide whose turn it is,
    /// render a block if it is the clock's, and say when to come back.
    /// Takes the time rather than reading it so tests can run it on an
    /// invented clock.
    fn step(&self, clock: &mut BlockClock, watchdog: Option<&mut Watchdog>, now: Instant, block: &mut [f32]) -> Instant {
        if let Some(watchdog) = watchdog {
            let was = self.is_silent();
            let silent = watchdog.silent(now, self.device_calls.load(Ordering::Relaxed), was);
            if silent != was {
                clock.restart(now);
                self.silent.store(silent, Ordering::Relaxed);
            }
        }
        if !self.is_silent() {
            return now + WATCH_EVERY;
        }
        // Refused only in the one block where the device still holds the
        // engine as it hands over: that block is silence, as a device's
        // missed block would be, and the schedule carries on.
        self.render(block, None);
        let (due, lost) = clock.rendered(block.len() / 2, now);
        if let Some(overruns) = self.overruns.as_ref().filter(|_| lost) {
            overruns.fetch_add(1, Ordering::Relaxed);
        }
        due
    }
}

/// When the next block is due: blocks rendered so far, counted in frames
/// from where the clock last started, so rounding never accumulates into
/// drift.
struct BlockClock {
    origin: Instant,
    frames: u64,
    sample_rate: u64,
}

impl BlockClock {
    fn new(now: Instant, sample_rate: u32) -> Self {
        Self { origin: now, frames: 0, sample_rate: u64::from(sample_rate.max(1)) }
    }

    fn restart(&mut self, now: Instant) {
        self.origin = now;
        self.frames = 0;
    }

    /// `frames` more were rendered at `now`; when the next block is due,
    /// and whether time was lost — the clock fell too far behind to catch
    /// up and started again from now.
    fn rendered(&mut self, frames: usize, now: Instant) -> (Instant, bool) {
        self.frames += frames as u64;
        let due = self.origin + Duration::from_nanos(self.frames * 1_000_000_000 / self.sample_rate);
        if now > due + MAX_LAG {
            self.restart(now);
            return (now, true);
        }
        (due, false)
    }
}

/// Whether an open device is still calling. Fed the device's call count
/// each time the clock thread looks.
struct Watchdog {
    calls_seen: u32,
    last_call: Instant,
    /// When the current unbroken run of calls began.
    steady_since: Option<Instant>,
    /// The device has called at least once.
    heard: bool,
}

impl Watchdog {
    fn new(now: Instant) -> Self {
        Self { calls_seen: 0, last_call: now, steady_since: None, heard: false }
    }

    /// Whether the clock should drive, given the device's call count at
    /// `now` and whether the clock drives already.
    fn silent(&mut self, now: Instant, calls: u32, silent: bool) -> bool {
        let gap = now.saturating_duration_since(self.last_call);
        if calls != self.calls_seen {
            if self.steady_since.is_none() || gap > STEADY_GAP {
                self.steady_since = Some(now);
            }
            self.calls_seen = calls;
            self.last_call = now;
            self.heard = true;
        } else if gap > STEADY_GAP {
            self.steady_since = None;
        }
        if silent {
            !self.steady_since.is_some_and(|since| now.saturating_duration_since(since) >= STEADY)
        } else {
            now.saturating_duration_since(self.last_call) > if self.heard { STALL } else { FIRST_CALL }
        }
    }
}

/// The clock thread. Dropping it stops the thread and waits for it, so the
/// engine is never still being rendered once the app has let go of it.
pub struct SilentClock {
    drive: Arc<EngineDrive>,
    thread: Option<JoinHandle<()>>,
}

impl SilentClock {
    /// Start keeping time for `drive`. `watch` when a device is running:
    /// the clock then stands by and only takes over if the device stalls.
    /// Otherwise it drives from the first block. `max_frames` is the
    /// largest block the engine was sized for.
    pub fn start(drive: Arc<EngineDrive>, sample_rate: u32, max_frames: usize, watch: bool) -> std::io::Result<Self> {
        drive.silent.store(!watch, Ordering::Relaxed);
        let frames = SILENT_BLOCK.min(max_frames.max(1));
        let thread = std::thread::Builder::new().name("phosphor-clock".into()).spawn({
            let drive = Arc::clone(&drive);
            move || {
                // Sized here, once, before the first block.
                let mut block = vec![0.0f32; frames * 2];
                let start = Instant::now();
                let mut clock = BlockClock::new(start, sample_rate);
                let mut watchdog = watch.then(|| Watchdog::new(start));
                while !drive.stop.load(Ordering::Relaxed) {
                    let wake = drive.step(&mut clock, watchdog.as_mut(), Instant::now(), &mut block);
                    if let Some(wait) = wake.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    }
                }
            }
        })?;
        Ok(Self { drive, thread: Some(thread) })
    }

    /// The clock, not a device, is keeping time — nothing is heard.
    pub fn is_silent(&self) -> bool {
        self.drive.is_silent()
    }
}

impl Drop for SilentClock {
    fn drop(&mut self) {
        self.drive.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::VuLevels;
    use crate::mixer::{Mixer, clip_snapshot_channel, mixer_command_channel};
    use crate::EngineConfig;

    const RATE: u32 = 44100;

    /// An engine as the app builds one, with the ends a test talks to.
    struct Rig {
        drive: Arc<EngineDrive>,
        transport: Arc<Transport>,
        commands: crossbeam_channel::Sender<crate::mixer::MixerCommand>,
        clips: crossbeam_channel::Receiver<crate::clip::ClipSnapshot>,
        keys: phosphor_midi::ring::MidiRingSender,
        overruns: Arc<AtomicU32>,
    }

    fn rig(silent: bool) -> Rig {
        let config = EngineConfig { buffer_size: 256, sample_rate: RATE };
        let (commands, rx) = mixer_command_channel();
        let (clip_tx, clips) = clip_snapshot_channel();
        let (keys, midi_rx) = phosphor_midi::ring::midi_ring_buffer();
        let vu = Arc::new(VuLevels::new());
        let mixer = Mixer::new(rx, vu.clone(), clip_tx, RATE, 1024);
        let mut audio = EngineAudio::with_mixer(&config, mixer, Some(midi_rx), Arc::new(AtomicBool::new(false)), vu);
        let overruns = Arc::new(AtomicU32::new(0));
        audio.wire_overruns(Arc::clone(&overruns));
        let transport = Arc::new(Transport::new(120.0));
        transport.play();
        let drive = EngineDrive::new(audio, Arc::clone(&transport));
        drive.silent.store(silent, Ordering::Relaxed);
        Rig { drive, transport, commands, clips, keys, overruns }
    }

    /// The clock is not timed against a device's deadline — a thread woken
    /// late catches up rather than stretching time — but time it does lose
    /// is reported as an overrun, the same warning a device's would be.
    #[test]
    fn only_time_the_clock_loses_counts_as_an_overrun() {
        let rig = rig(true);
        let t0 = Instant::now();
        let mut clock = BlockClock::new(t0, RATE);
        let mut block = vec![0.0f32; SILENT_BLOCK * 2];
        let mut now = t0;
        for _ in 0..100 {
            now = rig.drive.step(&mut clock, None, now, &mut block);
        }
        assert_eq!(rig.overruns.load(Ordering::Relaxed), 0);
        rig.drive.step(&mut clock, None, now + Duration::from_secs(5), &mut block);
        assert_eq!(rig.overruns.load(Ordering::Relaxed), 1);
    }

    fn drive(silent: bool) -> (Arc<EngineDrive>, Arc<Transport>) {
        let rig = rig(silent);
        (rig.drive, rig.transport)
    }

    /// An instrument track with a synth on it, as the app adds one.
    fn add_synth(rig: &Rig, armed: bool) -> Arc<crate::project::TrackHandle> {
        use crate::mixer::MixerCommand;
        use crate::project::{TrackHandle, TrackKind};
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
        handle.config.midi_active.store(true, Ordering::Relaxed);
        handle.config.armed.store(armed, Ordering::Relaxed);
        handle.config.set_volume(1.0);
        rig.commands.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: handle.clone() }).unwrap();
        rig.commands
            .send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(phosphor_dsp::synth::PhosphorSynth::new()) })
            .unwrap();
        handle
    }

    /// Run the clock with no device for `blocks` blocks, on an invented
    /// clock; the loudest sample it rendered (and threw away).
    fn run_silent(rig: &Rig, blocks: usize) -> f32 {
        let mut clock = BlockClock::new(Instant::now(), RATE);
        let mut block = vec![0.0f32; SILENT_BLOCK * 2];
        let mut now = Instant::now();
        let mut peak = 0.0f32;
        for _ in 0..blocks {
            now = rig.drive.step(&mut clock, None, now, &mut block);
            peak = block.iter().fold(peak, |p, s| p.max(s.abs()));
        }
        peak
    }

    /// The step sequencer steps with no device: its pattern plays its
    /// instrument from the silent clock exactly as from a callback.
    #[test]
    fn the_sequencer_steps_with_no_device() {
        let rig = rig(true);
        add_synth(&rig, false);
        let mut pattern = crate::pattern::PatternBlock::empty();
        pattern.playing = true;
        pattern.lanes[0].steps[0].on = true;
        pattern.lanes[0].steps[0].gate = 200;
        rig.commands
            .send(crate::mixer::MixerCommand::SetPattern { track_id: 0, slot: 0, block: pattern })
            .unwrap();
        let peak = run_silent(&rig, 16);
        assert!(peak > 0.001, "the pattern never sounded, peak={peak}");
    }

    /// Notes played in while recording with no device land in a clip.
    #[test]
    fn recording_lands_with_no_device() {
        use phosphor_midi::message::MidiMessage;
        let mut rig = rig(true);
        add_synth(&rig, true);
        rig.transport.toggle_record();
        run_silent(&rig, 2);
        rig.keys.push(MidiMessage::from_bytes(&[0x90, 60, 100]).unwrap());
        run_silent(&rig, 4);
        rig.keys.push(MidiMessage::from_bytes(&[0x80, 60, 0]).unwrap());
        run_silent(&rig, 4);
        rig.transport.toggle_record();
        run_silent(&rig, 2);
        let clip = rig.clips.try_recv().expect("the take never landed");
        assert!(!clip.notes.is_empty(), "the take has no notes");
    }

    /// Where a transport would be after exactly `frames` of playing.
    fn ticks_after(frames: u32) -> i64 {
        let reference = Transport::new(120.0);
        reference.play();
        reference.advance(frames, RATE);
        reference.position_ticks()
    }

    /// With no device the clock renders a block whenever one is due, each
    /// due exactly a block's length after the last, and the transport ends
    /// up exactly where real time says.
    #[test]
    fn the_clock_keeps_real_time() {
        let (drive, transport) = drive(true);
        let t0 = Instant::now();
        let mut clock = BlockClock::new(t0, RATE);
        let mut block = vec![0.0f32; SILENT_BLOCK * 2];
        let mut now = t0;
        for _ in 0..1000 {
            now = drive.step(&mut clock, None, now, &mut block);
        }
        let frames = 1000 * SILENT_BLOCK as u64;
        assert_eq!(now - t0, Duration::from_nanos(frames * 1_000_000_000 / u64::from(RATE)));
        assert_eq!(transport.position_ticks(), ticks_after(frames as u32));
        assert!(transport.position_ticks() > 0);
    }

    /// A thread woken late renders the missed blocks straight away; one
    /// woken very late — a machine back from sleep — starts again from now
    /// instead of racing through the gap.
    #[test]
    fn late_wakes_catch_up_but_sleep_does_not() {
        let t0 = Instant::now();
        let mut clock = BlockClock::new(t0, RATE);
        let block = Duration::from_nanos(SILENT_BLOCK as u64 * 1_000_000_000 / u64::from(RATE));
        // 50 ms late: the next block is already overdue, so it is due now-ish.
        let due = clock.rendered(SILENT_BLOCK, t0 + Duration::from_millis(50));
        assert_eq!(due, (t0 + block, false));
        // An hour late: begin again from the moment of waking, and say
        // that time was lost.
        let woke = t0 + Duration::from_secs(3600);
        assert_eq!(clock.rendered(SILENT_BLOCK, woke), (woke, true));
        assert_eq!(clock.rendered(SILENT_BLOCK, woke), (woke + block, false));
    }

    /// A device that never calls is given up on after STALL, not before.
    #[test]
    fn a_device_that_never_calls_is_replaced() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut dog = Watchdog::new(t0);
        // Given longer to start than to stall: headphones waking up.
        assert!(!dog.silent(ms(2900), 0, false));
        assert!(dog.silent(ms(3100), 0, false));
        // Once heard, a silence of STALL is enough.
        let mut dog = Watchdog::new(t0);
        assert!(!dog.silent(ms(100), 1, false));
        assert!(!dog.silent(ms(1500), 1, false));
        assert!(dog.silent(ms(1700), 1, false));
    }

    /// A device that is calling is left alone however long it runs.
    #[test]
    fn a_calling_device_is_left_alone() {
        let t0 = Instant::now();
        let mut dog = Watchdog::new(t0);
        for i in 1..100u32 {
            assert!(!dog.silent(t0 + Duration::from_millis(u64::from(i) * 100), i, false));
        }
    }

    /// A stalled device that comes back calling steadily gets the engine
    /// back after STEADY; one that calls only now and then never does.
    #[test]
    fn a_device_back_from_a_stall_gets_the_engine_back() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut dog = Watchdog::new(t0);
        assert!(dog.silent(ms(3500), 0, false));
        // Calls every 10 ms from 4 s on: still silent until a second of them.
        let mut calls = 0;
        let mut silent = true;
        let mut handed_back_at = None;
        for t in (4000..5200).step_by(10) {
            calls += 1;
            silent = dog.silent(ms(t), calls, silent);
            if !silent && handed_back_at.is_none() {
                handed_back_at = Some(t);
            }
        }
        assert_eq!(handed_back_at, Some(5000));

        // One call every two seconds is not a device that is back.
        let mut dog = Watchdog::new(t0);
        let mut silent = dog.silent(ms(3500), 0, false);
        for (n, t) in (3500..20_000).step_by(5).enumerate() {
            let calls = (t / 2000) as u32;
            silent = dog.silent(ms(t), calls, silent);
            assert!(silent, "handed back to a sputtering device at {t} ms (look {n})");
        }
    }

    /// Driven through the watchdog: the device renders, stalls, the clock
    /// takes over, the device returns and takes it back. Every block is
    /// rendered by exactly one of them, so time is exactly the frames
    /// rendered — no block lost or counted twice across the handovers.
    #[test]
    fn handovers_neither_lose_nor_repeat_time() {
        let (drive, transport) = drive(false);
        let t0 = Instant::now();
        let mut clock = BlockClock::new(t0, RATE);
        let mut dog = Watchdog::new(t0);
        let mut block = vec![0.0f32; SILENT_BLOCK * 2];
        let mut device = vec![0.0f32; 512 * 2];
        let mut rendered: u64 = 0;
        let mut switches = 0;
        let mut was_silent = false;
        let mut wake = t0;
        // 20 s, looked at every millisecond: the device calls every 10 ms,
        // except from 3 s to 6 s and from 11 s to 14 s.
        for ms in 0..20_000u64 {
            let now = t0 + Duration::from_millis(ms);
            let device_alive = !(3000..6000).contains(&ms) && !(11_000..14_000).contains(&ms);
            if device_alive && ms % 10 == 0 {
                // The device renders only when it is its turn.
                if !drive.is_silent() {
                    rendered += 512;
                }
                drive.device_block(&mut device, Duration::ZERO);
            }
            // The clock runs whenever its last step asked to be woken, and
            // renders exactly when it decides the turn is its own.
            while now >= wake {
                wake = drive.step(&mut clock, Some(&mut dog), now, &mut block);
                if drive.is_silent() {
                    rendered += SILENT_BLOCK as u64;
                }
            }
            if drive.is_silent() != was_silent {
                was_silent = drive.is_silent();
                switches += 1;
            }
        }
        assert_eq!(switches, 4, "two stalls, two recoveries");
        assert!(!drive.is_silent());
        assert_eq!(transport.position_ticks(), ticks_after(rendered as u32));
    }

    /// The device and the clock reach the engine by the same path, so the
    /// device's sound is unchanged by there being a clock at all: a block
    /// rendered through the drive is the block the engine renders alone.
    #[test]
    fn the_device_path_renders_as_before() {
        let (drive, transport) = drive(false);
        let mut out = vec![1.0f32; 512];
        drive.device_block(&mut out, Duration::ZERO);
        assert_eq!(transport.position_ticks(), ticks_after(256));
        // And with the clock driving, the device plays silence and leaves
        // time alone.
        drive.silent.store(true, Ordering::Relaxed);
        let mut out = vec![1.0f32; 512];
        drive.device_block(&mut out, Duration::ZERO);
        assert!(out.iter().all(|&s| s == 0.0));
        assert_eq!(transport.position_ticks(), ticks_after(256));
    }

    /// The real thread, briefly: started with no device, it moves the
    /// transport; dropped, it stops.
    #[test]
    fn the_thread_moves_the_transport() {
        let (drive, transport) = drive(true);
        let clock = SilentClock::start(Arc::clone(&drive), RATE, 1024, false).unwrap();
        let started = Instant::now();
        while transport.position_ticks() == 0 && started.elapsed() < Duration::from_secs(5) {
            std::thread::yield_now();
        }
        assert!(clock.is_silent());
        drop(clock);
        let stopped_at = transport.position_ticks();
        assert!(stopped_at > 0);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(transport.position_ticks(), stopped_at, "the thread stopped with the clock");
    }
}
