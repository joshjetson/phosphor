//! Following a MIDI clock: the song played in time with a drum machine, a
//! sequencer or another DAW.
//!
//! The master's messages come in on the engine's own MIDI ring, stamped as
//! they arrived, from the one port the player chose to follow (the input
//! callback keeps every other port's clock away). At the top of each
//! callback they are read through [`phosphor_midi::clock_in`], which says
//! where the master is and what the song should do: roll, stop, locate.
//!
//! # In step
//!
//! The song runs at the master's tempo, and is kept on its beat by
//! comparing where the master is when this block will be heard with where
//! the song is then. Both are counted in the master's ticks from the same
//! start, so the song's own loop going round changes nothing. A song
//! behind is played a little faster until it has caught up, one ahead a
//! little slower, in a few fixed steps — 0.2, 0.5, 1.5 and 4 per cent, the
//! bigger the further out — and otherwise left at the master's tempo. The
//! tempo changes only when a step does, every few seconds once locked, and
//! by a fifth of a per cent then, too little to hear; audio clips play on
//! through each change without a seam (see [`super::tempo_history`]).
//!
//! The master's place is read for the moment this block is heard, so what
//! leaves the speakers is on the master's beat; the cable's own delay, a
//! millisecond or so, is the one thing no one can know.
//!
//! # The player's own keys
//!
//! Stop is the player's: the song stops while the master runs on, and the
//! count goes on. Play while the master runs comes back in on the next bar
//! line, where the song would have been had it played on. Play while the
//! master is stopped is the front end's to refuse.
//!
//! Everything is fixed-size state and a handful of arithmetic a block; the
//! only shared thing is the status the screen reads, two atomics.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;

use phosphor_midi::clock_in::follow::{Follower, Motion, Order};
use phosphor_midi::clock_in::{is_clock, Heard};
use phosphor_midi::MidiMessage;

use super::audio_clips::fold;
use super::tempo_history::TempoHistory;
use crate::tempo_map::TempoMap;
use crate::transport::Transport;

/// The correction steps, as a share of the tempo, and how far out (in
/// milliseconds) the song must be to take each: each closes what it is
/// taken for in about a quarter of a second, so the song comes into step
/// roughly as fast from any distance. A step gives way to the one below
/// once the song is within half its reach, and the smallest to none within
/// [`SETTLED_MS`]; the smallest's reach is kept above what the jitter left
/// in the master's place can fake.
const STEPS: [f64; 5] = [0.0, 0.002, 0.005, 0.015, 0.04];
const REACH_MS: [f64; 5] = [0.0, 0.75, 1.5, 4.0, 10.0];
const SETTLED_MS: f64 = 0.15;

/// Further out than a beat, and the song is put where the master is at
/// once: after a long dropout the master went on at another tempo.
const JUMP_TICKS: f64 = Transport::PPQ as f64;

/// The master's tempo moves the song's only when it has moved this far, in
/// hundredths of a BPM: a reading's last digit wobbling is not a change.
const SLACK: u32 = 2;

/// What the follower is doing, as the screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FollowState {
    /// Not following: the song's own tempo.
    Off = 0,
    /// Following, but no clock has come yet — or the port is not there.
    Waiting = 1,
    /// The clock comes; the master is stopped.
    Stopped = 2,
    /// A clock with no Start or Stop: ticks to play along to.
    Free = 3,
    Running = 4,
    /// The ticks stopped coming while the master ran: the song rides on at
    /// its last tempo.
    Lost = 5,
}

/// What the screen reads of the follower.
#[derive(Debug, Default)]
pub struct FollowStatus {
    state: AtomicU8,
    /// The master's tempo, in hundredths of a BPM; 0 while unknown.
    centibpm: AtomicU32,
}

impl FollowStatus {
    #[must_use]
    pub fn state(&self) -> FollowState {
        match self.state.load(Ordering::Relaxed) {
            1 => FollowState::Waiting,
            2 => FollowState::Stopped,
            3 => FollowState::Free,
            4 => FollowState::Running,
            5 => FollowState::Lost,
            _ => FollowState::Off,
        }
    }

    /// The master's tempo, once a clock has said it.
    #[must_use]
    pub fn centibpm(&self) -> Option<u32> {
        Some(self.centibpm.load(Ordering::Relaxed)).filter(|&c| c > 0)
    }

    /// Say what the follower is doing and the master's tempo, if known:
    /// the engine's word, once a callback. Two stores.
    pub fn set(&self, state: FollowState, centibpm: Option<u32>) {
        self.state.store(state as u8, Ordering::Relaxed);
        self.centibpm.store(centibpm.unwrap_or(0), Ordering::Relaxed);
    }
}

/// What a callback is, as the follower reads it.
pub(super) struct FollowBlock<'a> {
    /// The clock when the callback began, on the MIDI input's clock.
    pub(super) now: u64,
    /// When the callback's first frame is heard, on the same clock.
    pub(super) heard: f64,
    pub(super) frames: usize,
    pub(super) rate: u32,
    /// The song's bars, for a join to come in on one.
    pub(super) bars: &'a TempoMap,
}

/// The follower's state between callbacks.
#[derive(Default)]
pub(super) struct Follow {
    on: bool,
    follower: Follower,
    status: Arc<FollowStatus>,
    /// The song is rolling with the master — started by it, or by a join —
    /// rather than stopped, or sitting out while the master runs.
    rolling: bool,
    /// Where the song is in the master's count at the start of the next
    /// block, unfolded: the master's place when it rolled, and every tick
    /// played since.
    song: f64,
    /// The song's playhead less the master's place, as of the last roll:
    /// where a join comes back in.
    offset: f64,
    /// A join waiting for its bar line, as the master's place to come in
    /// at.
    join_at: Option<f64>,
    /// The correction step in force: its size, signed.
    step: i8,
    /// The master's tempo as the song follows it, in hundredths of a BPM.
    base: Option<u32>,
    /// The tempos the song has played at: see [`super::tempo_history`].
    pub(super) history: TempoHistory,
}

impl Follow {
    #[must_use]
    pub(super) fn on(&self) -> bool {
        self.on
    }

    /// The status the screen reads, handed out before the mixer moves to
    /// the audio thread.
    pub(super) fn set_status(&mut self, status: Arc<FollowStatus>) {
        self.status = status;
    }

    /// Follow, or stop following. Either way everything learned is let go:
    /// the next clock is read afresh. On the audio thread, so field by
    /// field: the history's room is kept, not made again.
    pub(super) fn set_on(&mut self, on: bool) {
        self.on = on;
        self.follower.reset();
        self.rolling = false;
        self.song = 0.0;
        self.offset = 0.0;
        self.join_at = None;
        self.step = 0;
        self.base = None;
        self.history.stop();
        self.status.set(if on { FollowState::Waiting } else { FollowState::Off }, None);
    }

    /// One callback, before it renders: the master's messages acted on,
    /// the player's keys answered, and the song kept in step.
    pub(super) fn block(&mut self, messages: &[MidiMessage], transport: &Transport, b: &FollowBlock) {
        for message in messages.iter().filter(|m| is_clock(m.raw[0])) {
            let Some(heard) = Heard::parse(&message.raw[..usize::from(message.len)]) else { continue };
            let time = message.received_micros.unwrap_or(b.now);
            if let Some(order) = self.follower.hear(heard, time) {
                self.order(order, transport, b);
            }
        }
        if let Some(est) = self.follower.clock.centibpm() {
            self.base = Some(self.base.filter(|c| c.abs_diff(est) <= SLACK).unwrap_or(est));
        }
        let master = self.follower.position_at(b.heard);
        self.players_keys(transport, master, b);
        match master {
            Some(m) if self.rolling => self.steer(transport, m, b.rate),
            // Stopped or sitting out: the song at the master's tempo all
            // the same, for what runs while it is stopped.
            _ => {
                if let Some(base) = self.base.filter(|&c| c != transport.tempo_centi()) {
                    transport.set_tempo_centi(base);
                }
            }
        }
        self.publish(b.now);
    }

    /// What the master said, done.
    fn order(&mut self, order: Order, transport: &Transport, b: &FollowBlock) {
        match order {
            Order::Top => {
                transport.pause();
                transport.set_position(0);
                self.rolling = false;
                self.join_at = None;
            }
            Order::Roll { .. } => {
                // The master is at its place as of that tick; the song
                // starts from its playhead as this block is heard, and is
                // pulled into step from there.
                let place = self.follower.place() as f64;
                self.offset = transport.position_exact(b.rate) - place;
                self.song = place;
                self.rolling = true;
                self.join_at = None;
                self.step = 0;
                transport.play();
            }
            Order::Halt { at } => {
                if self.rolling && transport.is_playing() {
                    // Back to where the master stopped — the song has run a
                    // block or so past it — so a Continue carries on from
                    // the same place: back round the loop's start, when the
                    // loop went round in that block.
                    let back = transport.position_ticks() - (self.song - at as f64).round() as i64;
                    let place = match loop_of(transport) {
                        Some((start, end)) if back < start => end - (start - back),
                        _ => back.max(0),
                    };
                    transport.pause();
                    transport.set_position(place);
                }
                self.rolling = false;
                self.join_at = None;
            }
            Order::Locate { tick } => {
                if !transport.is_playing() {
                    transport.set_position(tick);
                }
                self.offset = 0.0;
            }
            Order::Relocate { .. } => {
                // The master's place is the new one now; the song goes
                // where the master is as this block is heard.
                self.offset = 0.0;
                if let (true, Some(m)) = (self.rolling, self.follower.position_at(b.heard)) {
                    transport.set_position(m.round().max(0.0) as i64);
                    self.song = m.round();
                }
            }
        }
    }

    /// The player's play and stop. The song rolls only when the master
    /// says so or a join comes in: a play the front end let through is
    /// taken back at once — before a frame of this block is made — and
    /// becomes a join on the next bar line; a stop leaves the song sitting
    /// out while the count goes on.
    fn players_keys(&mut self, transport: &Transport, master: Option<f64>, b: &FollowBlock) {
        if self.rolling && !transport.is_playing() {
            self.rolling = false;
        }
        if !self.rolling && transport.is_playing() {
            transport.pause();
            if let Some(m) = master.filter(|_| self.join_at.is_none()) {
                self.join_at = Some(m + self.to_bar_line(m, transport, b.bars));
            }
        }
        let Some(m) = master else {
            self.join_at = None;
            return;
        };
        let Some(at) = self.join_at else { return };
        if m + b.frames as f64 * ticks_per_frame(transport.tempo_centi(), b.rate) >= at {
            // The bar line falls inside this block: the song comes in a
            // moment before it, on the master's beat.
            transport.set_position(self.playhead_for(m, transport));
            transport.play();
            self.song = m;
            self.rolling = true;
            self.join_at = None;
            self.step = 0;
        }
    }

    /// Where the song's playhead is for the master's place `m`: the
    /// place moved by the last roll's offset, round the loop when it is on.
    fn playhead_for(&self, m: f64, transport: &Transport) -> i64 {
        fold((m + self.offset).round().max(0.0) as i64, loop_of(transport))
    }

    /// How far the song has to go from the master's place `m` to its next
    /// bar line — or to the loop's end, which is one too.
    fn to_bar_line(&self, m: f64, transport: &Transport, bars: &TempoMap) -> f64 {
        let here = self.playhead_for(m, transport);
        let line = match loop_of(transport) {
            Some((_, end)) if here < end => bars.bar_at_or_after(here).min(end),
            _ => bars.bar_at_or_after(here),
        };
        (line - here) as f64
    }

    /// Keep the rolling song on the master's beat, the master at `m` as
    /// this block is heard.
    fn steer(&mut self, transport: &Transport, m: f64, rate: u32) {
        let Some(base) = self.base else { return };
        let error = m - self.song;
        if error.abs() > JUMP_TICKS {
            let exact = transport.position_exact(rate);
            let to = (exact + error).round();
            transport.set_position(to as i64);
            self.song += to - exact;
            self.step = 0;
        }
        let ms = (m - self.song) / ticks_per_frame(base, 1000);
        let size = usize::from(self.step.unsigned_abs());
        let sign = if ms < 0.0 { -1 } else { 1 };
        let reach = REACH_MS.iter().rposition(|&r| ms.abs() > r).unwrap_or(0);
        if reach > size || (size > 0 && sign != self.step.signum()) {
            // Further out than this step reaches, or the other way now.
            self.step = sign * reach as i8;
        } else if size > 1 && ms.abs() < REACH_MS[size] / 2.0 {
            self.step -= self.step.signum();
        } else if size == 1 && ms.abs() < SETTLED_MS {
            // In step. The smallest step was needed because the master's
            // tempo sits between two hundredths: the song's moves a
            // hundredth its way, so the next is needed later.
            let est = self.follower.clock.centibpm().unwrap_or(base);
            let nudged = base.saturating_add_signed(i32::from(self.step.signum()));
            if nudged.abs_diff(est) <= SLACK {
                self.base = Some(nudged);
            }
            self.step = 0;
        }
        let base = self.base.unwrap_or(base);
        let share = STEPS[usize::from(self.step.unsigned_abs())] * f64::from(self.step.signum());
        let tempo = (f64::from(base) * (1.0 + share)).round() as u32;
        if tempo != transport.tempo_centi() {
            transport.set_tempo_centi(tempo);
        }
    }

    /// The block's frames have been played: the song's place in the
    /// master's count moves on by the ticks the transport moved.
    pub(super) fn advanced(&mut self, transport: &Transport, frames: usize, rate: u32) {
        if self.rolling && transport.is_playing() {
            self.song += frames as f64 * ticks_per_frame(transport.tempo_centi(), rate);
        }
    }

    /// The screen's copy: what the master is doing and its tempo.
    fn publish(&self, now: u64) {
        let clock = &self.follower.clock;
        let state = match self.follower.motion() {
            _ if !clock.running() => FollowState::Waiting,
            Motion::Stopped | Motion::Armed => FollowState::Stopped,
            Motion::Free | Motion::Running if clock.lost(now) => FollowState::Lost,
            Motion::Free => FollowState::Free,
            Motion::Running => FollowState::Running,
        };
        self.status.set(state, self.base);
    }
}

/// Song ticks a frame is worth at `centibpm` and `rate` frames a second —
/// or, with a rate of 1000, a millisecond.
fn ticks_per_frame(centibpm: u32, rate: u32) -> f64 {
    f64::from(centibpm) * Transport::PPQ as f64 / (6000.0 * f64::from(rate.max(1)))
}

/// The loop's start and end while the loop is on.
fn loop_of(transport: &Transport) -> Option<(i64, i64)> {
    (transport.is_looping() && transport.loop_end() > transport.loop_start())
        .then(|| (transport.loop_start(), transport.loop_end()))
}
