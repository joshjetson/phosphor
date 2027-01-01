//! Where the master is, and what the song should do about it.
//!
//! The MIDI spec's follower, the one [`crate::out`]'s clock is written
//! for: Start puts the master at the top, a song position puts it at that
//! sixteenth, and from the first tick after a Start or a Continue each
//! tick is a 24th of a beat further on. Stop holds it where it is, for a
//! Continue to carry on from.
//!
//! A song position is honoured while the master is stopped, as the spec
//! has it, and while it runs too: some masters send one as they go round
//! their own loop, and Phosphor's own clock out sends a Stop, the position
//! and a Continue for the same reason — either way the song goes there.
//!
//! Some clocks are only ever ticks — a sync box, a synth's arpeggiator
//! clock — and never say Start. Until a master has said anything but
//! ticks, it counts as running from its first tick ([`Motion::Free`]), so
//! the player can start the song against it and stay on its beat.

use super::tick_clock::TickClock;
use super::{Heard, SONG_TICKS_PER_CLOCK, SONG_TICKS_PER_SIXTEENTH};

/// What the master is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Motion {
    /// Ticks only, no Start, Stop or Continue yet: a clock to play along
    /// to, counted from its first tick.
    #[default]
    Free,
    /// Stopped: a Continue carries on from where it is.
    Stopped,
    /// Started or continued: the next tick is the first of the run.
    Armed,
    Running,
}

impl Motion {
    /// Whether the master's place moves on with its ticks.
    #[must_use]
    pub fn counts(self) -> bool {
        matches!(self, Self::Free | Self::Running)
    }
}

/// What the song is to do about a message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    /// Start: stop, and the playhead to the top, ready for the first tick.
    Top,
    /// The first tick after a Start or a Continue, heard at `at` (filtered,
    /// on the input's clock): the song plays from where its playhead is,
    /// that being the master's place `first` — the run's first tick, which
    /// a reading that brought several at once was not.
    Roll { at: f64, first: i64 },
    /// Stop, while running: the master holds at song tick `at`, where its
    /// next tick would have been.
    Halt { at: i64 },
    /// A song position while stopped: the playhead to `tick`.
    Locate { tick: i64 },
    /// A song position while running: the master's next tick is at `tick`.
    Relocate { tick: i64 },
}

/// The follower: the tick loop and the master's place.
#[derive(Debug, Clone, Copy, Default)]
pub struct Follower {
    pub clock: TickClock,
    motion: Motion,
    /// Song ticks (960 a beat) at the master's last tick while it counts;
    /// stopped, where its next tick will be.
    at: i64,
}

impl Follower {
    /// A message heard at `time` (on the input's clock). Answers what the
    /// song is to do, if anything.
    pub fn hear(&mut self, heard: Heard, time: u64) -> Option<Order> {
        match heard {
            Heard::Tick => {
                // A free clock's first tick is its place 0.
                let first = self.clock.count() == 0;
                let moved = self.clock.tick(time);
                match self.motion {
                    Motion::Armed => {
                        // The first tick of the run is where the master
                        // stood; the gap before it is not the song's. A
                        // reading that brings several ticks at once is the
                        // last of them, the first its downbeat.
                        self.motion = Motion::Running;
                        let first = self.at;
                        self.at += SONG_TICKS_PER_CLOCK * moved.saturating_sub(1) as i64;
                        return Some(Order::Roll { at: self.clock.last(), first });
                    }
                    Motion::Free if first => {}
                    Motion::Running | Motion::Free => self.at += SONG_TICKS_PER_CLOCK * moved as i64,
                    Motion::Stopped => {}
                }
                None
            }
            Heard::Start => {
                self.motion = Motion::Armed;
                self.at = 0;
                self.clock.start_count(time);
                Some(Order::Top)
            }
            Heard::Continue => {
                if matches!(self.motion, Motion::Stopped | Motion::Free) {
                    self.motion = Motion::Armed;
                    self.clock.start_count(time);
                }
                None
            }
            Heard::Stop => match self.motion {
                Motion::Running => {
                    self.motion = Motion::Stopped;
                    self.at += SONG_TICKS_PER_CLOCK;
                    Some(Order::Halt { at: self.at })
                }
                // Stopped before its first tick, or a bare clock stopped:
                // still a Stop — the song may have rolled already, on the
                // downbeat's prediction or joined by the player.
                Motion::Armed | Motion::Free => {
                    self.motion = Motion::Stopped;
                    Some(Order::Halt { at: self.at })
                }
                Motion::Stopped => None,
            },
            Heard::Position(sixteenths) => {
                let tick = i64::from(sixteenths) * SONG_TICKS_PER_SIXTEENTH;
                if self.motion == Motion::Running {
                    // The tick before the one at the new place.
                    self.at = tick - SONG_TICKS_PER_CLOCK;
                    Some(Order::Relocate { tick })
                } else {
                    // A master that says where it is says it is a
                    // transport, not a free clock: stopped until it starts.
                    self.motion = if self.motion == Motion::Armed { Motion::Armed } else { Motion::Stopped };
                    self.at = tick;
                    Some(Order::Locate { tick })
                }
            }
        }
    }

    #[must_use]
    pub fn motion(&self) -> Motion {
        self.motion
    }

    /// The master's place, in song ticks, as of its last tick — or, while
    /// it is stopped, where its next will be.
    #[must_use]
    pub fn place(&self) -> i64 {
        self.at
    }

    /// Where the master is at `time`, in song ticks, fractions and all,
    /// while its place moves on: its last tick's place and how far on from
    /// it. While the clock is lost this rides on at the last tempo, as the
    /// song does.
    #[must_use]
    pub fn position_at(&self, time: f64) -> Option<f64> {
        (self.motion.counts() && self.clock.running())
            .then(|| self.at as f64 + self.clock.since_last(time) * SONG_TICKS_PER_CLOCK as f64)
    }

    /// Forget everything: following turned off, or onto another port.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
