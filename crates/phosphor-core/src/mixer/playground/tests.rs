//! The playground through the whole mixer: where a launch lands, a loop
//! staying in time at another tempo, the crossfader's law, the cue kept
//! off the main, song tracks played from a deck, and the audio path
//! untouched by the allocator.

use std::sync::atomic::{AtomicI32, Ordering};

use super::super::*;
use super::*;
use crate::clip::ClipEvent;

pub(super) const RATE: u32 = 48_000;
/// One bar of 4/4 at 120 bpm: two seconds.
pub(super) const BAR_FRAMES: usize = 96_000;
pub(super) const BAR: i64 = Transport::PPQ * 4;

pub(super) struct Rig {
    pub(super) mixer: Mixer,
    pub(super) tx: Sender<MixerCommand>,
    pub(super) transport: Arc<Transport>,
    _clips: crate::mixer::Takes,
    /// Frames of main (left) and cue (left) rendered so far.
    pub(super) main: Vec<f32>,
    pub(super) cue: Vec<f32>,
}

impl Rig {
    pub(super) fn new(bpm: f64) -> Self {
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, clip_rx) = clip_snapshot_channel();
        let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 1024, 1);
        // The tests read levels exactly; the limiter is a safety device
        // nothing here comes near, but it is kept out of the arithmetic.
        mixer.without_limiter();
        let transport = Arc::new(Transport::new(bpm));
        let map = crate::tempo_map::TempoMap::constant(crate::tempo_map::centibpm(bpm));
        tx.send(MixerCommand::SetTempoMap(Arc::new(map))).unwrap();
        Self { mixer, tx, transport, _clips: clip_rx, main: Vec::new(), cue: Vec::new() }
    }

    pub(super) fn send(&self, command: PlaygroundCommand) {
        self.tx.send(MixerCommand::Playground(command)).unwrap();
    }

    /// `frames` more frames, in blocks of `block`, the way the engine runs.
    pub(super) fn run(&mut self, frames: usize, block: usize) {
        let mut out = vec![0.0f32; block * 2];
        let mut cue = vec![0.0f32; block * 2];
        let mut done = 0;
        while done < frames {
            let n = block.min(frames - done);
            self.mixer.process(&mut out[..n * 2], &[], &self.transport);
            self.mixer.cue_into(&mut cue[..n * 2]);
            self.transport.advance_on(n as u32, RATE, self.mixer.tempo_map());
            self.main.extend(out[..n * 2].iter().step_by(2));
            self.cue.extend(cue[..n * 2].iter().step_by(2));
            done += n;
        }
    }
}

/// A buffer holding `value` everywhere.
pub(super) fn steady(frames: usize, value: f32) -> Arc<SamplePcm> {
    Arc::new(SamplePcm { data: vec![value; frames], channels: 1, sample_rate: RATE as f32 })
}

pub(super) fn audio(slot: u16, pcm: &Arc<SamplePcm>, loop_ticks: i64) -> Source {
    Source {
        slot,
        sound: Sound::Audio(LoopAudio { pcm: Arc::clone(pcm), start: 0.0, frames: pcm.frames() as f64 }),
        loop_ticks,
        once: false,
    }
}

fn first_sound(samples: &[f32]) -> Option<usize> {
    samples.iter().position(|s| s.abs() > 1e-6)
}

/// Into an idle playground with the song stopped, a deck starts at once
/// and bar one is there; a launch after it waits for the next bar of that
/// clock, to the frame, whatever the block size.
#[test]
fn a_launch_lands_on_the_next_bar_to_the_frame() {
    for block in [64, 333, 1024] {
        let mut rig = Rig::new(120.0);
        let silence = steady(BAR_FRAMES, 0.0);
        rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &silence, BAR) });
        rig.send(PlaygroundCommand::Crossfader(0.5));
        rig.run(30_000, block);
        let tone = steady(BAR_FRAMES, 0.5);
        rig.send(PlaygroundCommand::Launch { player: PlayerId::B, source: audio(1, &tone, BAR) });
        rig.run(BAR_FRAMES * 2, block);
        assert_eq!(first_sound(&rig.main), Some(BAR_FRAMES), "block {block}: B did not land on bar two");
        assert!(rig.cue.iter().all(|&s| s == 0.0), "nothing was cued, yet the cue sounded");
    }
}

/// With the song rolling, a launch waits for the song's own next bar.
#[test]
fn with_the_song_rolling_a_launch_lands_on_the_songs_bar() {
    let mut rig = Rig::new(120.0);
    rig.transport.play();
    rig.run(10_000, 256);
    let tone = steady(BAR_FRAMES, 0.5);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &tone, BAR) });
    rig.run(BAR_FRAMES, 256);
    assert_eq!(first_sound(&rig.main), Some(BAR_FRAMES));
}

/// The two quanta either side of a bar: none starts at the next block, four
/// bars waits for bar five.
#[test]
fn the_quantum_is_what_a_launch_waits_for() {
    let mut rig = Rig::new(120.0);
    let silence = steady(BAR_FRAMES, 0.0);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &silence, BAR) });
    rig.send(PlaygroundCommand::Quantum(Quantum::FourBars));
    rig.run(1_000, 500);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::B, source: audio(1, &steady(BAR_FRAMES, 0.5), BAR) });
    rig.send(PlaygroundCommand::Crossfader(1.0));
    rig.run(BAR_FRAMES * 5, 500);
    assert_eq!(first_sound(&rig.main), Some(BAR_FRAMES * 4));

    // The fader is set first: a move is ramped across the block it lands
    // in, which would hide B's first frame.
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Crossfader(1.0));
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &silence, BAR) });
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    rig.run(1_000, 500);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::B, source: audio(1, &steady(BAR_FRAMES, 0.5), BAR) });
    rig.run(2_000, 500);
    assert_eq!(first_sound(&rig.main), Some(1_000));
}

/// A one-bar loop made at 92 bpm, played in a song at 128: every beat of
/// it lands on the song's beat, bar after bar — the loop follows the
/// tempo and never drifts.
#[test]
fn a_92_bpm_loop_at_128_stays_in_time() {
    let mut rig = Rig::new(128.0);
    // Four beats at 92 bpm, each beat holding its own number, so where
    // one gives way to the next is where that beat is heard.
    let beat = 60.0 / 92.0 * f64::from(RATE);
    let frames = (beat * 4.0).round() as usize;
    let data: Vec<f32> = (0..frames).map(|i| 0.1 * (1.0 + (i as f64 / beat).floor() as f32)).collect();
    let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: RATE as f32 });
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &pcm, BAR) });
    let song_beat = 60.0 / 128.0 * f64::from(RATE);
    let bars = 24;
    rig.run((song_beat * 4.0 * f64::from(bars)) as usize + 100, 512);
    // Where each beat's number gives way to the next. The interpolator
    // spreads a step over a frame or two, so a change is counted once.
    let mut changes: Vec<usize> = Vec::new();
    for i in 1..rig.main.len() {
        if (rig.main[i] - rig.main[i - 1]).abs() > 0.03 && changes.last().is_none_or(|&last| i - last > 100) {
            changes.push(i);
        }
    }
    assert!(changes.len() >= (bars * 4 - 1) as usize, "{} beat changes", changes.len());
    for (n, &at) in changes.iter().enumerate() {
        let expected = (n + 1) as f64 * song_beat;
        assert!((at as f64 - expected).abs() <= 2.0, "beat {} heard at {at}, the song's is {expected}", n + 1);
    }
}

#[test]
fn the_crossfader_is_equal_power() {
    for step in 0..=20 {
        let x = step as f32 / 20.0;
        let power = deck_a_gain(x).powi(2) + deck_b_gain(x).powi(2);
        assert!((power - 1.0).abs() < 1e-6, "{x}: {power}");
    }
    assert_eq!((deck_a_gain(0.0), deck_b_gain(0.0)), (1.0, 0.0));
    assert!(deck_a_gain(1.0).abs() < 1e-6 && (deck_b_gain(1.0) - 1.0).abs() < 1e-6);
    assert!((deck_a_gain(0.5) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6, "not 3 dB down at the middle");

    // Through the mixer: a lone deck A with the fader on B is silent, as on
    // any DJ mixer, and at the middle it is 3 dB down.
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &steady(BAR_FRAMES, 0.5), BAR) });
    rig.send(PlaygroundCommand::Crossfader(0.5));
    rig.run(4_096, 512);
    assert!((rig.main[2_000] - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5, "{}", rig.main[2_000]);
    rig.send(PlaygroundCommand::Crossfader(1.0));
    rig.run(4_096, 512);
    assert!(rig.main[4_096 + 1_024..].iter().all(|s| s.abs() < 1e-6), "deck A was heard with the fader on B");
}

/// The cue: a preview is heard there and never on the main; a deck's cue
/// switch puts it there before the crossfader; and nothing on the main —
/// not even the setup card's tone — reaches it.
#[test]
fn the_cue_never_reaches_the_main_and_the_main_never_the_cue() {
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::Preview, source: audio(0, &steady(BAR_FRAMES, 0.5), BAR) });
    rig.run(4_096, 512);
    assert!(rig.main.iter().all(|&s| s == 0.0), "the preview reached the main");
    assert!((rig.cue[2_000] - 0.5).abs() < 1e-5, "the preview was not on the cue");

    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &steady(BAR_FRAMES, 0.5), BAR) });
    rig.send(PlaygroundCommand::Crossfader(1.0));
    rig.send(PlaygroundCommand::Cue { player: PlayerId::A, on: true });
    rig.run(4_096, 512);
    assert!(rig.main[1_024..].iter().all(|s| s.abs() < 1e-6), "a cued deck faded out reached the main");
    assert!((rig.cue[2_000] - 0.5).abs() < 1e-5, "the cue is not before the crossfader");

    let mut rig = Rig::new(120.0);
    rig.tx.send(MixerCommand::SetTestTone { on: true }).unwrap();
    rig.run(4_096, 512);
    assert!(rig.main.iter().any(|&s| s != 0.0));
    assert!(rig.cue.iter().all(|&s| s == 0.0), "the main reached the cue");
}

/// A deck played into the master renders the same samples whatever the
/// blocks it is rendered in — a device's small ones or an export's large
/// ones — so what an export of the set renders is what was heard.
#[test]
fn decks_render_the_same_in_any_blocks() {
    let render = |block: usize| {
        let mut rig = Rig::new(97.0);
        let data: Vec<f32> = (0..70_001).map(|i| ((i as f32) * 0.013).sin() * 0.4).collect();
        let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: 44_100.0 });
        rig.send(PlaygroundCommand::Crossfader(0.3));
        rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &pcm, BAR) });
        rig.run(20_000, block);
        rig.send(PlaygroundCommand::Launch { player: PlayerId::B, source: audio(1, &pcm, BAR / 2) });
        rig.run(BAR_FRAMES * 3, block);
        rig.main
    };
    let (small, large) = (render(64), render(1_000));
    // From the end of the first large block: a fader move ramps across the
    // block it lands in, and the blocks are what differ here.
    let worst = small[1_000..].iter().zip(&large[1_000..]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-5, "the blocks changed the sound by {worst}");
    assert!(small.iter().any(|s| s.abs() > 0.1));
}

/// A loop played once stops at its own end, and the deck says it is empty.
#[test]
fn a_loop_played_once_ends_and_empties_its_deck() {
    let mut rig = Rig::new(120.0);
    let meter = rig.mixer.playground_meter();
    let source = Source { once: true, ..audio(4, &steady(BAR_FRAMES, 0.5), BAR) };
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source });
    rig.run(1_024, 512);
    assert_eq!(meter.view(PlayerId::A).slot, Some(4));
    rig.run(BAR_FRAMES, 512);
    assert!(rig.main[BAR_FRAMES - 10] > 0.4 && rig.main[BAR_FRAMES + 10] == 0.0);
    assert_eq!(meter.view(PlayerId::A), PlayerView::default());
}

/// An instrument whose output is 0.25 while any note is held, counting
/// the notes it was asked to play.
struct Gate {
    held: Arc<AtomicI32>,
    strikes: Arc<AtomicI32>,
}

impl Plugin for Gate {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "Gate".into(),
            version: "0".into(),
            author: "test".into(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], outputs: &mut [&mut [f32]], midi: &[MidiEvent]) {
        for event in midi {
            match event.status & 0xF0 {
                0x90 if event.data2 > 0 => {
                    self.held.fetch_add(1, Ordering::Relaxed);
                    self.strikes.fetch_add(1, Ordering::Relaxed);
                }
                0x80 | 0x90 => {
                    self.held.fetch_sub(1, Ordering::Relaxed);
                }
                _ => {}
            }
        }
        let level = if self.held.load(Ordering::Relaxed) > 0 { 0.25 } else { 0.0 };
        for channel in outputs.iter_mut() {
            channel.fill(level);
        }
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<phosphor_plugin::ParameterInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {
        self.held.store(0, Ordering::Relaxed);
    }
}

/// A track with a Gate and two clips: the arrangement's (index 0, one long
/// note at bar one) and the playground's (index 1, at bar nine, a note on
/// each beat of one bar).
pub(super) fn gate_track(rig: &mut Rig) -> (Arc<AtomicI32>, Arc<AtomicI32>) {
    let (held, strikes) = (Arc::new(AtomicI32::new(0)), Arc::new(AtomicI32::new(0)));
    // Return A in its slot, as every song has it, for the sends tests.
    let a = crate::fx::ReturnSlot::at(0);
    let ret = Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(a)));
    ret.config.set_volume(1.0);
    rig.tx.send(MixerCommand::AddTrack { kind: TrackKind::Return(a), handle: ret }).unwrap();
    let handle = Arc::new(TrackHandle::new(7, TrackKind::Instrument));
    handle.config.set_volume(1.0);
    rig.tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    let gate = Gate { held: Arc::clone(&held), strikes: Arc::clone(&strikes) };
    rig.tx.send(MixerCommand::SetInstrument { track_id: 7, instrument: Box::new(gate) }).unwrap();
    let beat = Transport::PPQ;
    let notes: Vec<ClipEvent> =
        (0..4).flat_map(|b| [ClipEvent::note_on(b * beat, 60, 100, 100), ClipEvent::note_off(b * beat + beat / 2, 60)]).collect();
    // In order of where they start, as a track keeps its clips.
    rig.tx.send(MixerCommand::CreateClip { track_id: 7, start_tick: 0, length_ticks: BAR }).unwrap();
    let long = vec![ClipEvent::note_on(0, 72, 100, 100), ClipEvent::note_off(BAR, 72)];
    rig.tx.send(MixerCommand::UpdateClip { track_id: 7, clip_index: 0, events: long }).unwrap();
    rig.tx.send(MixerCommand::CreateClip { track_id: 7, start_tick: BAR * 8, length_ticks: BAR }).unwrap();
    rig.tx.send(MixerCommand::UpdateClip { track_id: 7, clip_index: 1, events: notes }).unwrap();
    // The song in place before the first block, as a session load's
    // commands would be by the time anything plays.
    rig.mixer.apply_pending();
    (held, strikes)
}

/// The beats clip of [`gate_track`], as a slot.
pub(super) fn track_source(slot: u16) -> Source {
    Source { slot, sound: Sound::Track { track_id: 7, clip_index: 1 }, loop_ticks: BAR, once: false }
}

/// A song track on a deck: its instrument plays the clip round and round
/// with the song stopped, through the deck's crossfader; a stop releases
/// what it holds, and nothing hangs.
#[test]
fn a_song_track_on_a_deck_loops_its_clip_and_lets_go_on_a_stop() {
    let mut rig = Rig::new(120.0);
    let (held, strikes) = gate_track(&mut rig);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: track_source(3) });
    rig.run(BAR_FRAMES * 2, 512);
    assert_eq!(strikes.load(Ordering::Relaxed), 8, "two bars of four beats");
    // On for the first half of each beat, off for the second.
    assert!((rig.main[1_000] - 0.25).abs() < 1e-6 && rig.main[20_000] == 0.0);
    // Through the deck: with the fader on B it is gone from the main.
    rig.send(PlaygroundCommand::Crossfader(1.0));
    rig.run(BAR_FRAMES / 4, 512);
    assert!(rig.main[BAR_FRAMES * 2 + 1_024..].iter().all(|&s| s == 0.0));
    // A stop mid-note, with no quantum, releases it on the stop.
    rig.send(PlaygroundCommand::Crossfader(0.0));
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    rig.run(1_000, 500);
    assert_eq!(held.load(Ordering::Relaxed), 1, "the test should stop mid-note");
    rig.send(PlaygroundCommand::Stop { player: PlayerId::A });
    rig.run(BAR_FRAMES, 512);
    assert_eq!(held.load(Ordering::Relaxed), 0, "a note hung after the stop");
    assert_eq!(rig.mixer.playground_meter().view(PlayerId::A).slot, None);
}

/// While the playground plays a track's clip, the song's own clips on that
/// track are silent — a session clip overriding the arrangement — and when
/// it stops they play again.
#[test]
fn a_track_on_a_deck_silences_its_arrangement_until_it_stops() {
    let mut rig = Rig::new(120.0);
    let (_held, strikes) = gate_track(&mut rig);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: track_source(0) });
    rig.run(BAR_FRAMES / 2, 512);
    let before = strikes.load(Ordering::Relaxed);
    // The song plays bar one, where the arrangement's long note is.
    rig.transport.play();
    rig.run(BAR_FRAMES / 2, 512);
    assert_eq!(strikes.load(Ordering::Relaxed) - before, 2, "the arrangement's note played under the deck");
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    rig.send(PlaygroundCommand::Stop { player: PlayerId::A });
    rig.run(512, 512);
    rig.transport.set_position(0);
    let stopped = strikes.load(Ordering::Relaxed);
    rig.run(4_096, 512);
    assert_eq!(strikes.load(Ordering::Relaxed) - stopped, 1, "the arrangement did not come back");
}

/// The audio thread never reaches the allocator with the playground busy:
/// a file loop on A, a song track on B, the preview on the cue, and a
/// launch and a refresh arriving mid-way.
#[test]
fn the_playground_never_reaches_the_allocator() {
    let mut rig = Rig::new(120.0);
    let _ = gate_track(&mut rig);
    let pcm = steady(BAR_FRAMES, 0.3);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(0, &pcm, BAR) });
    rig.send(PlaygroundCommand::Launch { player: PlayerId::B, source: track_source(1) });
    rig.send(PlaygroundCommand::Cue { player: PlayerId::B, on: true });
    rig.send(PlaygroundCommand::Crossfader(0.5));
    let mut out = vec![0.0f32; 512 * 2];
    let mut cue = vec![0.0f32; 512 * 2];
    // Warm up: everything built on first use is built here.
    for _ in 0..4 {
        rig.mixer.process(&mut out, &[], &rig.transport);
    }
    let other = steady(BAR_FRAMES, 0.1);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::Preview, source: audio(2, &other, BAR) });
    rig.send(PlaygroundCommand::Refresh { slot: 0, sound: Sound::Audio(LoopAudio { pcm: Arc::clone(&other), start: 0.0, frames: 1_000.0 }) });
    let allocations = crate::alloc_count::allocations_during(|| {
        for _ in 0..400 {
            rig.mixer.process(&mut out, &[], &rig.transport);
            rig.mixer.cue_into(&mut cue);
        }
    });
    assert_eq!(allocations, 0, "the playground reached the allocator");
    assert!(cue.iter().any(|&s| s != 0.0));
}

#[test]
fn the_quanta_read_back_from_their_words() {
    for q in Quantum::ALL {
        assert_eq!(Quantum::from_label(q.label()), q);
    }
    assert_eq!(Quantum::from_label("16 bars"), Quantum::Bar);
}

/// A song track on the preview is heard on the cue alone: its sends, which
/// return into the main, are not fed. On a deck its sends follow the
/// deck's crossfader share, so a deck faded out is out of the reverb too.
/// And one track goes to one player: a second player asking for it is
/// refused.
#[test]
fn a_track_on_the_preview_or_a_faded_deck_never_reaches_the_main_through_its_sends() {
    let mut rig = Rig::new(120.0);
    let _ = gate_track(&mut rig);
    rig.tx.send(MixerCommand::SetSendLevel { track_id: 7, send: crate::fx::ReturnSlot::at(0), gain: 1.0 }).unwrap();
    rig.send(PlaygroundCommand::Launch { player: PlayerId::Preview, source: track_source(0) });
    rig.run(BAR_FRAMES / 2, 512);
    assert!(rig.main.iter().all(|&s| s == 0.0), "the preview reached the main through a send");
    assert!(rig.cue.iter().any(|&s| s > 0.2), "the preview was not on the cue");

    // The same track on deck A as well is refused while the preview has it.
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: track_source(1) });
    rig.run(BAR_FRAMES, 512);
    assert_eq!(rig.mixer.playground_meter().view(PlayerId::A).slot, None, "one track went to two players");

    let mut rig = Rig::new(120.0);
    let _ = gate_track(&mut rig);
    rig.tx.send(MixerCommand::SetSendLevel { track_id: 7, send: crate::fx::ReturnSlot::at(0), gain: 1.0 }).unwrap();
    // The fader is moved a block ahead: a move ramps across its block.
    rig.send(PlaygroundCommand::Crossfader(1.0));
    rig.run(512, 512);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: track_source(0) });
    rig.run(BAR_FRAMES / 2 - 512, 512);
    assert!(rig.main.iter().all(|&s| s == 0.0), "a deck faded out was heard through its send");
    rig.send(PlaygroundCommand::Crossfader(0.0));
    rig.run(BAR_FRAMES / 2, 512);
    // Fader and send together: the strip and its send, each at unity.
    let loudest = rig.main[BAR_FRAMES / 2 + 1_024..].iter().fold(0.0f32, |m, s| m.max(*s));
    assert!((loudest - 0.5).abs() < 1e-4, "the deck's send did not follow it back in: {loudest}");
}

/// A track taken onto a deck while the song plays lets go of what its
/// arrangement was holding — nothing hangs under the deck's loop.
#[test]
fn a_track_taken_while_the_song_plays_releases_its_arrangement() {
    let mut rig = Rig::new(120.0);
    let (held, _) = gate_track(&mut rig);
    rig.transport.play();
    rig.run(BAR_FRAMES / 4, 512);
    assert_eq!(held.load(Ordering::Relaxed), 1, "the arrangement's long note should be sounding");
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: track_source(0) });
    // Into the second half of the deck's first beat, where its own note
    // has been let go of.
    rig.run(BAR_FRAMES / 8 + 8_000, 512);
    assert_eq!(held.load(Ordering::Relaxed), 0, "the arrangement's note hung under the deck");
}

/// Stopping the song spares the decks: the engine's panic flag, which a
/// stop raises, leaves a playing playground — and the tracks it holds —
/// as they are, and the block goes on. With the playground stopped first,
/// as the panic key does, everything is reset.
#[test]
fn a_song_stop_spares_the_decks_and_the_panic_key_does_not() {
    let mut rig = Rig::new(120.0);
    let (held, _) = gate_track(&mut rig);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: track_source(0) });
    rig.send(PlaygroundCommand::Launch { player: PlayerId::B, source: audio(1, &steady(BAR_FRAMES, 0.125), BAR) });
    rig.send(PlaygroundCommand::Crossfader(0.5));
    rig.run(1_000, 500);
    assert_eq!(held.load(Ordering::Relaxed), 1);
    assert!(rig.mixer.panic(), "a song stop reset the playground");
    assert_eq!(held.load(Ordering::Relaxed), 1, "a song stop reset a deck's instrument");
    rig.run(1_000, 500);
    assert!(rig.main[1_000..].iter().all(|s| s.abs() > 0.05), "the decks dropped out at the stop");

    rig.send(PlaygroundCommand::StopAll);
    assert!(!rig.mixer.panic(), "the panic key spared the playground");
    rig.run(1_000, 500);
    assert!(rig.main[2_000..].iter().all(|&s| s == 0.0), "the panic key left a deck sounding");
}

/// The block a count-in runs out in is rendered in two parts; the cue is
/// laid where each part sits, so a deck on the cue plays on without a
/// seam across the downbeat — not its second part a count's worth early.
#[test]
fn the_cue_keeps_time_across_a_count_ins_last_block() {
    let mut rig = Rig::new(120.0);
    let data: Vec<f32> = (0..BAR_FRAMES * 3).map(|i| ((i as f32) * 0.013).sin() * 0.4).collect();
    let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: RATE as f32 });
    rig.send(PlaygroundCommand::Launch { player: PlayerId::Preview, source: audio(0, &pcm, BAR * 3) });
    rig.run(1_000, 500);
    rig.transport.set_count_in_bars(1);
    rig.transport.toggle_record();
    rig.transport.begin_count_in(false, BAR, 0);
    // 333-frame blocks: the downbeat, 96 000 frames on, falls inside one.
    rig.run(BAR_FRAMES + 10_000, 333);
    assert!(rig.transport.is_playing(), "the count never ran out");
    let start = rig.cue.iter().position(|s| s.abs() > 1e-6).expect("the preview is not on the cue");
    let cue = &rig.cue[start + 2..];
    let seam = cue.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max);
    assert!(seam < 1e-3, "the cue jumped by {seam} across the count's last block");
}

/// Launching one track's clip after another on the same player, in the
/// same block, releases the first clip's notes and keeps the second's.
#[test]
fn a_clip_change_on_a_deck_keeps_the_new_clips_notes() {
    let mut rig = Rig::new(120.0);
    let (held, _) = gate_track(&mut rig);
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    let long = Source { sound: Sound::Track { track_id: 7, clip_index: 0 }, ..track_source(1) };
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: long });
    rig.run(1_000, 500);
    assert_eq!(held.load(Ordering::Relaxed), 1, "the long note should sound");
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: Source { slot: 2, ..track_source(0) } });
    rig.run(1_000, 500);
    assert_eq!(held.load(Ordering::Relaxed), 1, "the switch left the old note or lost the new one");
}
