//! A made-up master for the clock-following tests, and the mixer run
//! against it at a made-up steady pace (`process_at`). The master sends
//! ticks as a real one does — jittery, on a driver's poll grid, in clumps,
//! held back, from a crystal that drifts — and knows where it truly is, so
//! the song's place as each block is heard can be held against the truth.

use super::tests::{apply_all, setup_mixer};
use super::*;
use phosphor_midi::message::MidiMessage;

pub(super) const RATE: u32 = 44_100;
pub(super) const FRAMES: usize = 256;

pub(super) fn block_us() -> f64 {
    FRAMES as f64 * 1e6 / f64::from(RATE)
}

/// A cheap repeatable noise in 0..1.
fn uniform(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*seed >> 11) as f64 / (1u64 << 53) as f64
}

/// How a master's messages reach the computer.
#[derive(Clone, Copy, Debug)]
pub(super) enum Jitter {
    /// Each up to this many microseconds either side of when it was sent.
    Uniform(f64),
    /// Picked up by a driver polling every this many microseconds.
    Poll(f64),
    /// That poll grid, then up to so many microseconds more.
    PollPlus(f64, f64),
    /// Three or four ticks at a time, sent when the last of them is due.
    Clump,
}

/// A master: a clock at `bpm`, each message reaching the computer as its
/// `jitter` has it, in order, and where it truly is.
pub(super) struct Master {
    pub(super) bpm: f64,
    /// A slow wander of the tempo: its share and its period in seconds.
    pub(super) wander: (f64, f64),
    pub(super) jitter: Jitter,
    seed: u64,
    /// When the next tick is sent, truly.
    pub(super) due: f64,
    /// Sending ticks at all: off for a dropout.
    pub(super) ticking: bool,
    /// Running: its place moves on with its ticks.
    pub(super) running: bool,
    /// The last tick's true time and place, while running.
    pub(super) last: (f64, f64),
    period_now: f64,
    /// What is on its way, with when it arrives, in order.
    wire: Vec<(f64, Vec<u8>)>,
    arrived_last: f64,
    /// Ticks waiting for the rest of their clump, when the last of them was
    /// due, and how many more.
    held: Vec<Vec<u8>>,
    held_until: f64,
    pub(super) clump_left: u32,
    /// One clump only, then back to ±0.5 ms: a single stall.
    pub(super) once: bool,
}

impl Master {
    /// A master at `bpm` whose messages arrive up to `jitter` either side.
    pub(super) fn new(bpm: f64, jitter: f64) -> Self {
        Self::with(bpm, Jitter::Uniform(jitter))
    }

    pub(super) fn with(bpm: f64, jitter: Jitter) -> Self {
        Self {
            bpm,
            wander: (0.0, 1.0),
            jitter,
            seed: 99,
            due: 1_000_000.0,
            ticking: true,
            running: false,
            last: (0.0, 0.0),
            period_now: 60e6 / (bpm * 24.0),
            wire: Vec::new(),
            arrived_last: 0.0,
            held: Vec::new(),
            held_until: 0.0,
            clump_left: 0,
            once: false,
        }
    }

    pub(super) fn period(&self) -> f64 {
        self.period_now
    }

    fn period_at(&self, t: f64) -> f64 {
        let f = 1.0 + self.wander.0 * (std::f64::consts::TAU * t / 1e6 / self.wander.1).sin();
        60e6 / (self.bpm * f * 24.0)
    }

    /// Send `bytes` at `at`: one cable keeps its messages in order.
    pub(super) fn send(&mut self, at: f64, bytes: &[u8]) {
        let arrives = match self.jitter {
            Jitter::Uniform(j) => at + (uniform(&mut self.seed) * 2.0 - 1.0) * j,
            Jitter::Poll(p) => (at / p).ceil() * p,
            Jitter::PollPlus(p, j) => (at / p).ceil() * p + uniform(&mut self.seed) * j,
            Jitter::Clump if bytes[0] == 0xF8 => {
                if self.clump_left == 0 {
                    self.clump_left = 3 + (uniform(&mut self.seed) * 2.0) as u32;
                }
                self.held.push(bytes.to_vec());
                self.held_until = at;
                self.clump_left -= 1;
                if self.clump_left > 0 {
                    return;
                }
                let arrives = at.max(self.arrived_last);
                self.arrived_last = arrives;
                for held in std::mem::take(&mut self.held) {
                    self.wire.push((arrives, held));
                }
                if self.once {
                    self.jitter = Jitter::Uniform(500.0);
                }
                return;
            }
            // Anything else goes behind the ticks held before it — one
            // queue, one cable — and lets them go as the last of them was
            // due.
            Jitter::Clump => {
                let arrives = self.held_until.max(self.arrived_last);
                for held in std::mem::take(&mut self.held) {
                    self.wire.push((arrives, held));
                }
                self.arrived_last = arrives;
                self.clump_left = 0;
                at
            }
        };
        let arrives = arrives.max(self.arrived_last);
        self.arrived_last = arrives;
        self.wire.push((arrives, bytes.to_vec()));
    }

    /// Every tick due up to `until`.
    pub(super) fn tick_until(&mut self, until: f64) {
        while self.due <= until {
            let t = self.due;
            self.period_now = self.period_at(t);
            if self.running {
                let place = if self.last.0 == 0.0 { self.last.1 } else { self.last.1 + 40.0 };
                self.last = (t, place);
            }
            if self.ticking {
                self.send(t, &[0xF8]);
            }
            self.due += self.period_now;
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
    pub(super) fn stop(&mut self) {
        let at = self.due - self.period_now * 0.5;
        self.send(at, &[0xFC]);
        self.running = false;
    }

    /// Where it truly is at `t`.
    pub(super) fn place_at(&self, t: f64) -> f64 {
        self.last.1 + (t - self.last.0) / self.period_now * 40.0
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
    pub(super) mixer: Mixer,
    pub(super) tx: Sender<MixerCommand>,
    pub(super) transport: Arc<Transport>,
    pub(super) master: Master,
    pub(super) status: Arc<FollowStatus>,
    /// The start of the next block, on the input's clock.
    pub(super) now: f64,
    /// Tempo changes the song made while playing.
    pub(super) changes: usize,
}

impl Sim {
    pub(super) fn new(master: Master) -> Self {
        let (mut mixer, tx, _takes, transport) = setup_mixer();
        let status = Arc::new(FollowStatus::default());
        mixer.set_follow_status(Arc::clone(&status));
        tx.send(MixerCommand::FollowClock(true)).unwrap();
        apply_all(&mut mixer);
        Self { mixer, tx, transport, master, status, now: 1_000_000.0, changes: 0 }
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
