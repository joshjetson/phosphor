//! Following a MIDI clock: the song played in time with a drum machine, a
//! sequencer or another DAW.
//!
//! The master's messages come in on the engine's own MIDI ring, stamped
//! with the driver's own time, from the one port the player chose to follow
//! (the input callback keeps every other port's clock away). At the top of
//! each callback they are read through [`phosphor_midi::clock_in`], which
//! says where the master is and what the song should do: roll, stop,
//! locate.
//!
//! # In step
//!
//! The song runs at the master's tempo, and is kept on its beat by
//! comparing where the master is when this block will be heard with where
//! the song is then. Both are counted in the master's ticks from the same
//! start, so the song's own loop going round changes nothing. A song
//! behind is played a little faster until it has caught up, one ahead a
//! little slower, in a few fixed steps — 0.2, 0.5, 1.5 and 4 per cent, the
//! bigger the further out — and otherwise left at the master's tempo. Only
//! the playhead is steered: effects, MIDI effects and the clock sent on
//! are told the master's own tempo, so a synced delay never bends with a
//! correction. Audio clips play on through each change without a seam (see
//! [`super::tempo_history`]).
//!
//! The master's place is read for the moment this block is heard, moved by
//! the player's sync delay for the port — the one thing no one can measure
//! for them is how late their master's own sound is, or the cable.
//!
//! # Start
//!
//! A master whose clock runs before it starts — most do — says when its
//! downbeat will be: the tick after the Start. The song rolls on that
//! moment to the frame, the block split there as the count-in splits its
//! last, rather than on the tick's arrival a block or two late.
//!
//! # The player's own keys
//!
//! Stop is the player's: the song stops while the master runs on, and the
//! count goes on. Play while the master runs comes back in on the next bar
//! line (see `steer`). Play while the master is stopped is the front end's
//! to refuse.
//!
//! Everything is fixed-size state and a handful of arithmetic a block; the
//! only shared thing is the status the screen reads, two atomics.

use std::sync::Arc;

use phosphor_midi::clock_in::follow::{Follower, Motion, Order};
use phosphor_midi::clock_in::{is_clock, Heard};
use phosphor_midi::MidiMessage;

use super::tempo_history::TempoHistory;
use crate::tempo_map::TempoMap;
use crate::transport::Transport;

mod status;
mod steer;

pub use status::{FollowState, FollowStatus};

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
    /// The song's playhead less the master's place: where a join comes
    /// back in.
    offset: f64,
    /// Whether that offset means anything: the song has rolled with the
    /// master, or the master has said where it is. A clock and nothing
    /// else never says.
    anchored: bool,
    /// A join waiting for its bar line, as the master's place to come in
    /// at.
    join_at: Option<f64>,
    /// The correction step in force: its size, signed.
    step: i8,
    /// The master's tempo as the song follows it, in hundredths of a BPM.
    base: Option<u32>,
    /// How much later than the master the song plays, in microseconds:
    /// the player's sync delay for the port.
    delay_us: f64,
    /// When the master's downbeat is due, after a Start: see the module
    /// notes.
    downbeat: Option<f64>,
    /// The downbeat the song rolled on, until its tick has said when it
    /// really came.
    rolled_on: Option<f64>,
    /// Song ticks from this callback's start to the predicted downbeat:
    /// what a note struck just before it is measured against.
    ahead: Option<i64>,
    /// Frames of this callback before the song rolled, which the transport
    /// did not play.
    lead: usize,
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

    /// The player's sync delay for the port followed, in microseconds.
    pub(super) fn set_delay(&mut self, delay_us: i32) {
        self.delay_us = f64::from(delay_us);
    }

    /// The master's own tempo, as effects are told it while following.
    #[must_use]
    pub(super) fn base(&self) -> Option<u32> {
        self.base
    }

    /// Song ticks from this callback's start to a predicted downbeat, while
    /// one is awaited.
    #[must_use]
    pub(super) fn ahead(&self) -> Option<i64> {
        self.ahead
    }

    /// Follow afresh — another port, or the same one again — or stop
    /// following. Either way everything learned is let go. On the audio
    /// thread, so field by field: the history's room is kept, not made
    /// again.
    pub(super) fn set_on(&mut self, on: bool) {
        self.on = on;
        self.follower.reset();
        self.rolling = false;
        self.song = 0.0;
        self.offset = 0.0;
        self.anchored = false;
        self.join_at = None;
        self.step = 0;
        self.base = None;
        self.downbeat = None;
        self.rolled_on = None;
        self.ahead = None;
        self.lead = 0;
        self.history.stop();
        self.status.set(if on { FollowState::Waiting } else { FollowState::Off }, None);
    }

    /// One callback, before it renders: the master's messages acted on,
    /// the player's keys answered, and the song kept in step. Answers the
    /// frame the song rolls on, when that is partway through this callback.
    pub(super) fn block(&mut self, messages: &[MidiMessage], transport: &Transport, b: &FollowBlock) -> Option<usize> {
        // The master's time of this callback's first frame.
        let heard = b.heard - self.delay_us;
        for message in messages.iter().filter(|m| is_clock(m.raw[0])) {
            let Some(said) = Heard::parse(&message.raw[..usize::from(message.len)]) else { continue };
            let time = message.received_micros.unwrap_or(b.now);
            if let Some(order) = self.follower.hear(said, time) {
                self.order(order, transport, (time as f64, heard), b);
            }
        }
        if let Some(est) = self.follower.clock.centibpm() {
            let slack = steer::slack(self.follower.clock.jitter());
            self.base = Some(self.base.filter(|c| c.abs_diff(est) <= slack).unwrap_or(est));
        }
        let period = self.follower.clock.period();
        self.ahead = self.downbeat.zip(period).map(|(at, p)| ((at - heard) / p * 40.0).max(0.0) as i64);
        let roll = self.downbeat_roll(transport, heard, b);
        let master = self.follower.position_at(heard);
        self.players_keys(transport, master, b);
        match master {
            Some(m) if self.rolling => self.steer(transport, m, b.rate),
            // Stopped or sitting out — or rolled on the downbeat's
            // prediction, before its tick has come: the song at the
            // master's tempo all the same.
            _ => {
                if let Some(base) = self.base.filter(|&c| c != transport.tempo_centi()) {
                    transport.set_tempo_centi(base);
                }
            }
        }
        self.publish(b.now);
        roll
    }

    /// What the master said at `said`, done, this callback heard at
    /// `heard` on the master's clock.
    fn order(&mut self, order: Order, transport: &Transport, (said, heard): (f64, f64), b: &FollowBlock) {
        match order {
            Order::Top => {
                transport.pause();
                transport.set_position(0);
                self.rolling = false;
                self.join_at = None;
                // A clock that runs says when the downbeat is: its first
                // tick after the Start.
                let clock = &self.follower.clock;
                self.downbeat = clock
                    .period()
                    .filter(|_| !clock.lost(b.now))
                    .map(|p| clock.last() + p * (((said - clock.last()) / p).floor() + 1.0).max(1.0));
                self.rolled_on = None;
            }
            // Rolled already on the downbeat's prediction: its tick says
            // when it really came — a master that starts its clock afresh
            // at Start puts it elsewhere — and the song's place in the
            // count moves by the difference, for the steering to close.
            Order::Roll { at, first } if self.rolling => {
                if let (Some(predicted), Some(p)) = (self.rolled_on.take(), self.follower.clock.period()) {
                    let moved = (self.follower.place() - first) as f64 / 40.0;
                    let came = at - moved * p;
                    self.song += (predicted - came) / p * 40.0;
                }
            }
            Order::Roll { first, .. } => {
                // The song's playhead is the master's first tick of the
                // run; the song starts from it as this block is heard, and
                // is pulled into step from there.
                let place = first as f64;
                self.roll(place, transport.position_exact(b.rate) - place);
                self.downbeat = None;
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
                    // The front end's stop tidy-up: for this, and for no
                    // other stopping of the transport.
                    self.status.count_stop();
                }
                self.rolling = false;
                self.join_at = None;
                self.downbeat = None;
            }
            Order::Locate { tick } => {
                if !transport.is_playing() {
                    transport.set_position(tick);
                }
                self.offset = 0.0;
                self.anchored = true;
            }
            Order::Relocate { .. } => {
                // The master's place is the new one now; the song goes
                // where the master is as this block is heard.
                self.offset = 0.0;
                self.anchored = true;
                if let (true, Some(m)) = (self.rolling, self.follower.position_at(heard)) {
                    transport.set_position(m.round().max(0.0) as i64);
                    self.song = m.round();
                }
            }
        }
    }

    /// The song rolls with the master at its place `place`, the playhead
    /// `offset` from it.
    fn roll(&mut self, place: f64, offset: f64) {
        self.offset = offset;
        self.anchored = true;
        self.song = place;
        self.rolling = true;
        self.join_at = None;
        self.step = 0;
    }

    /// The downbeat a Start predicted, if it falls by the end of this
    /// callback: the song rolls from the top on its frame — at once, if
    /// the prediction is already past. Answers the frame when it is
    /// partway through; the transport plays from the top there.
    fn downbeat_roll(&mut self, transport: &Transport, heard: f64, b: &FollowBlock) -> Option<usize> {
        let at = self.downbeat?;
        let rate = f64::from(b.rate.max(1));
        let frame = ((at - heard) * rate / 1e6).max(0.0).round() as usize;
        if frame >= b.frames {
            return None;
        }
        self.downbeat = None;
        self.rolled_on = Some(at);
        self.roll(self.follower.place() as f64, 0.0);
        self.lead = frame;
        if frame == 0 {
            transport.play();
            return None;
        }
        Some(frame)
    }

    /// The callback's frames have been played: the song's place in the
    /// master's count moves on by the ticks the transport moved. Answers
    /// how many frames the transport played — all of them, but for those
    /// before a roll partway through.
    pub(super) fn advanced(&mut self, transport: &Transport, frames: usize, rate: u32) -> usize {
        let played = frames.saturating_sub(std::mem::take(&mut self.lead));
        if self.rolling && transport.is_playing() {
            self.song += played as f64 * ticks_per_frame(transport.tempo_centi(), rate);
        }
        played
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
