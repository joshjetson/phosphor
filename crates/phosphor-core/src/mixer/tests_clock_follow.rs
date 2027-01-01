//! Following a MIDI clock, through the whole mixer: a made-up master
//! sends ticks with a couple of milliseconds of jitter, the blocks run at
//! a made-up steady pace (`process_at`), and the song's place as each
//! block is heard is held against where the master truly is then.

use super::tests::{apply_all, setup_mixer};
use super::*;
use phosphor_midi::message::MidiMessage;

const RATE: u32 = 44_100;
const FRAMES: usize = 256;

fn block_us() -> f64 {
    FRAMES as f64 * 1e6 / f64::from(RATE)
}

/// A cheap repeatable noise in -1..1.
fn noise(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    ((*seed >> 33) as f64 / (1u64 << 30) as f64) - 1.0
}

/// A master: a clock at `bpm`, each message arriving up to `jitter`
/// either side of when it was sent, and where it truly is. Shared with
/// `tests_clock_follow_song`.
pub(super) struct Master {
    pub(super) bpm: f64,
    jitter: f64,
    seed: u64,
    /// When the next tick is sent, truly.
    due: f64,
    /// Sending ticks at all: off for a dropout.
    ticking: bool,
    /// Running: its place moves on with its ticks.
    running: bool,
    /// The last tick's true time and place, while running.
    last: (f64, f64),
    /// What is on its way, with when it arrives, in order.
    wire: Vec<(f64, Vec<u8>)>,
    /// When the last message sent arrives.
    arrived_last: f64,
}

impl Master {
    pub(super) fn new(bpm: f64, jitter: f64) -> Self {
        let wire = Vec::new();
        Self { bpm, jitter, seed: 5, due: 1_000_000.0, ticking: true, running: false, last: (0.0, 0.0), wire, arrived_last: 0.0 }
    }

    fn period(&self) -> f64 {
        60e6 / (self.bpm * 24.0)
    }

    /// One cable keeps its messages in order, however late each is.
    fn send(&mut self, at: f64, bytes: &[u8]) {
        let arrives = (at + noise(&mut self.seed) * self.jitter).max(self.arrived_last);
        self.arrived_last = arrives;
        self.wire.push((arrives, bytes.to_vec()));
    }

    /// Every tick due up to `until`.
    pub(super) fn tick_until(&mut self, until: f64) {
        while self.due <= until {
            let t = self.due;
            if self.running {
                let place = if self.last.0 == 0.0 { self.last.1 } else { self.last.1 + 40.0 };
                self.last = (t, place);
            }
            if self.ticking {
                self.send(t, &[0xF8]);
            }
            self.due += self.period();
        }
    }

    /// Start, the next tick its downbeat at the top.
    pub(super) fn start(&mut self) {
        let at = self.due - 1_000.0;
        self.send(at, &[0xFA]);
        self.running = true;
        self.last = (0.0, 0.0);
    }

    /// Stop after the last tick sent.
    fn stop(&mut self) {
        let at = self.due - self.period() * 0.5;
        self.send(at, &[0xFC]);
        self.running = false;
    }

    /// Where it truly is at `t`.
    fn place_at(&self, t: f64) -> f64 {
        self.last.1 + (t - self.last.0) / self.period() * 40.0
    }

    /// What has arrived by `now`, stamped as the input callback stamps it.
    pub(super) fn arrived(&mut self, now: f64) -> Vec<MidiMessage> {
        let mut out = Vec::new();
        while self.wire.first().is_some_and(|(at, _)| *at <= now) {
            let (at, bytes) = self.wire.remove(0);
            let mut message = MidiMessage::from_bytes(&bytes).unwrap();
            message.received_micros = Some(at as u64);
            out.push(message);
        }
        out
    }
}

/// The mixer following, the master and the running time.
pub(super) struct Sim {
    mixer: Mixer,
    pub(super) transport: Arc<Transport>,
    pub(super) master: Master,
    pub(super) status: Arc<FollowStatus>,
    /// The start of the next block, on the input's clock.
    now: f64,
    /// Tempo changes the song made.
    changes: usize,
}

impl Sim {
    pub(super) fn new(master: Master) -> Self {
        let (mut mixer, tx, _takes, transport) = setup_mixer();
        let status = Arc::new(FollowStatus::default());
        mixer.set_follow_status(Arc::clone(&status));
        tx.send(MixerCommand::FollowClock(true)).unwrap();
        apply_all(&mut mixer);
        Self { mixer, transport, master, status, now: 1_000_000.0, changes: 0 }
    }

    /// Run `seconds`, handing each block's song place and the master's
    /// true place as the block is heard — `None` while it is stopped — to
    /// `look`.
    pub(super) fn run(&mut self, seconds: f64, mut look: impl FnMut(&Self, f64, Option<f64>)) {
        let mut out = vec![0.0f32; FRAMES * 2];
        let end = self.now + seconds * 1e6;
        while self.now < end {
            let heard = self.now + block_us();
            self.master.tick_until(heard);
            let messages = self.master.arrived(self.now);
            let tempo = self.transport.tempo_centi();
            self.mixer.process_at(&mut out, &messages, &self.transport, self.now as u64);
            if self.transport.tempo_centi() != tempo && self.transport.is_playing() {
                self.changes += 1;
            }
            let song = self.transport.position_exact(RATE);
            let truth = self.master.running.then(|| self.master.place_at(heard));
            look(self, song, truth);
            self.mixer.advance_transport(&self.transport, FRAMES);
            self.now += block_us();
        }
    }

    /// Milliseconds the song is ahead of the master at `truth`.
    pub(super) fn ms(&self, song: f64, truth: f64) -> f64 {
        (song - truth) / 40.0 * self.master.period() / 1_000.0
    }
}

/// Ten minutes of a 120 BPM clock with ±2 ms of jitter, Start sent after
/// two seconds of it: the song locks to the master's beat within a beat or
/// two, stays within a millisecond and a half of it for the rest, changes
/// tempo only a few times a minute to do it, and shows 120.0.
#[test]
fn ten_minutes_of_a_jittery_clock_stay_on_the_beat() {
    let mut sim = Sim::new(Master::new(120.0, 2_000.0));
    sim.run(2.0, |_, _, _| {});
    assert_eq!(sim.status.state(), FollowState::Free, "ticks alone are a free clock");
    assert!(!sim.transport.is_playing(), "a free clock started the song");
    sim.master.start();
    let started = sim.now;
    let (mut locked, mut worst, mut sum, mut n) = (None::<f64>, 0.0f64, 0.0, 0usize);
    let mut changes_at_lock = 0;
    sim.run(600.0, |s, song, truth| {
        let Some(truth) = truth.filter(|_| s.transport.is_playing()) else { return };
        let ms = s.ms(song, truth);
        match locked {
            None if ms.abs() < 1.0 => {
                locked = Some(s.now - started);
                changes_at_lock = s.changes;
            }
            Some(_) if ms.abs() >= 1.5 => panic!("out of step by {ms:.3} ms at {:.1} s", (s.now - started) / 1e6),
            Some(_) => {
                worst = worst.max(ms.abs());
                sum += ms * ms;
                n += 1;
            }
            None => {}
        }
    });
    let locked = locked.expect("never locked") / 1e6;
    let rms = (sum / n as f64).sqrt();
    let per_minute = (sim.changes - changes_at_lock) as f64 / 10.0;
    eprintln!(
        "120 bpm, ±2 ms, 10 min: in step within 1 ms after {locked:.2} s; then worst {worst:.3} ms, rms {rms:.3} ms; \
         {per_minute:.1} tempo changes a minute; shows {:?}",
        sim.status.centibpm()
    );
    assert!(locked < 1.5, "took {locked:.2} s to lock");
    assert!(rms < 0.5, "rms {rms:.3} ms");
    assert!(per_minute < 30.0, "{per_minute} tempo changes a minute");
    assert!(sim.status.centibpm().is_some_and(|c| c.abs_diff(12_000) <= 4), "shows {:?}", sim.status.centibpm());
    assert_eq!(sim.status.state(), FollowState::Running);
}

/// A master that only sends its clock while it plays: Start and the first
/// ticks together, no tempo known before. The first downbeat plays, late
/// by the block it arrived in, and the song is on the beat within about
/// a beat.
#[test]
fn a_clock_that_begins_with_start_is_locked_within_about_a_beat() {
    let mut master = Master::new(128.0, 1_000.0);
    master.ticking = false;
    let mut sim = Sim::new(master);
    sim.run(0.5, |_, _, _| {});
    assert_eq!(sim.status.state(), FollowState::Waiting);
    sim.master.ticking = true;
    sim.master.start();
    let started = sim.now;
    let mut locked = None;
    sim.run(20.0, |s, song, truth| {
        let Some(truth) = truth.filter(|_| s.transport.is_playing()) else { return };
        let ms = s.ms(song, truth);
        match locked {
            None if ms.abs() < 1.0 => locked = Some(s.now - started),
            Some(_) if ms.abs() >= 1.5 => locked = None,
            _ => {}
        }
    });
    let locked = locked.expect("never locked") / 1e6;
    eprintln!("a cold start at 128 bpm: on the beat within 1 ms after {locked:.2} s");
    assert!(locked < 0.8, "took {locked:.2} s");
}

/// The master's tempo jumps from 120 to 132 at once mid-song — a tenth
/// faster between one tick and the next, harder than any knob: the song
/// follows, back on the beat within a couple of seconds, at worst a
/// thirty-second note out on the way.
#[test]
fn a_tempo_change_is_followed_back_onto_the_beat() {
    let mut sim = Sim::new(Master::new(120.0, 1_000.0));
    sim.run(1.0, |_, _, _| {});
    sim.master.start();
    sim.run(10.0, |_, _, _| {});
    sim.master.bpm = 132.0;
    let changed = sim.now;
    let (mut back, mut worst) = (None, 0.0f64);
    sim.run(10.0, |s, song, truth| {
        let Some(truth) = truth else { return };
        let ms = s.ms(song, truth);
        worst = worst.max(ms.abs());
        match back {
            None if ms.abs() < 1.0 => back = Some(s.now - changed),
            Some(_) if ms.abs() >= 1.5 => back = None,
            _ => {}
        }
    });
    let back = back.expect("never back in step") / 1e6;
    eprintln!("120 to 132 bpm: back within 1 ms after {back:.2} s, at worst {worst:.1} ms out");
    assert!(back < 3.0, "took {back:.2} s");
    assert!(worst < 55.0, "{worst:.1} ms out");
    assert!(sim.status.centibpm().is_some_and(|c| c.abs_diff(13_200) <= 5));
}

/// Stop holds the song where the master stopped; a song position while
/// stopped moves it; Continue rolls on from there in step; a song position
/// while running goes there.
#[test]
fn stop_continue_and_the_song_position_move_the_song() {
    let mut sim = Sim::new(Master::new(120.0, 500.0));
    sim.run(1.0, |_, _, _| {});
    sim.master.start();
    sim.run(4.0, |_, _, _| {});
    assert!(sim.transport.is_playing());
    sim.master.stop();
    let stopped_at = sim.master.last.1 + 40.0;
    sim.run(1.0, |_, _, _| {});
    assert!(!sim.transport.is_playing(), "a Stop left the song playing");
    assert_eq!(sim.status.state(), FollowState::Stopped);
    let held = sim.transport.position_ticks() as f64;
    assert!((held - stopped_at).abs() <= 1.0, "held at {held}, the master stopped at {stopped_at}");
    // A song position while stopped: bar 3.
    let at = sim.master.due - 5_000.0;
    sim.master.send(at, &[0xF2, 32, 0]);
    sim.run(0.2, |_, _, _| {});
    assert_eq!(sim.transport.position_ticks(), 32 * 240);
    // Continue: from bar 3, in step.
    let at = sim.master.due - 1_000.0;
    sim.master.send(at, &[0xFB]);
    sim.master.running = true;
    sim.master.last = (0.0, 32.0 * 240.0);
    let mut worst = 0.0f64;
    let mut looked = 0;
    sim.run(4.0, |s, song, truth| {
        let Some(truth) = truth.filter(|_| s.transport.is_playing()) else { return };
        looked += 1;
        if looked > 100 {
            worst = worst.max(s.ms(song, truth).abs());
        }
    });
    assert!(looked > 300 && worst < 1.5, "after Continue: {looked} blocks, worst {worst:.3} ms");
    // A song position while running: the master jumps to bar 9.
    let at = sim.master.due - 2_000.0;
    // 128 sixteenths: seven bits in each data byte.
    sim.master.send(at, &[0xF2, 0, 1]);
    sim.master.last = (sim.master.due - sim.master.period(), 128.0 * 240.0 - 40.0);
    let mut worst = 0.0f64;
    let mut looked = 0;
    sim.run(3.0, |s, song, truth| {
        looked += 1;
        if looked > 150 {
            worst = worst.max(s.ms(song, truth.unwrap()).abs());
        }
    });
    assert!(worst < 1.5, "after the relocate: worst {worst:.3} ms");
}

/// The cable is out for a second and a half while the master plays: the
/// song plays on at the last tempo and says the clock is lost; when the
/// ticks come back it is back on the beat within a beat.
#[test]
fn a_dropout_plays_on_and_comes_back_on_the_beat() {
    let mut sim = Sim::new(Master::new(120.0, 1_000.0));
    sim.run(1.0, |_, _, _| {});
    sim.master.start();
    sim.run(5.0, |_, _, _| {});
    sim.master.ticking = false;
    let mut worst_out = 0.0f64;
    sim.run(1.5, |s, song, truth| worst_out = worst_out.max(s.ms(song, truth.unwrap()).abs()));
    assert!(sim.transport.is_playing(), "the song stopped for a dropout");
    assert_eq!(sim.status.state(), FollowState::Lost);
    sim.master.ticking = true;
    let back = sim.now;
    let mut since = None;
    sim.run(3.0, |s, song, truth| {
        let ms = s.ms(song, truth.unwrap());
        match since {
            None if ms.abs() < 1.0 => since = Some(s.now - back),
            Some(_) if ms.abs() >= 1.5 => since = None,
            _ => {}
        }
    });
    let since = since.expect("never back") / 1e6;
    eprintln!("a 1.5 s dropout: at worst {worst_out:.2} ms out while lost, back within 1 ms after {since:.2} s");
    assert_eq!(sim.status.state(), FollowState::Running);
    assert!(worst_out < 5.0 && since < 0.5, "{worst_out:.2} ms out, back after {since:.2} s");
}
