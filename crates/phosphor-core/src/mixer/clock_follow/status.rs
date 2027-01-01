//! What the screen reads of the clock follower: two atomics.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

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
    /// How many times the master's Stop has stopped the song: the front
    /// end tidies up after each one, and after nothing else.
    stops: AtomicU32,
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

    /// How many times the master's Stop has stopped the song so far.
    #[must_use]
    pub fn stops(&self) -> u32 {
        self.stops.load(Ordering::Relaxed)
    }

    /// The master's Stop has just stopped the song.
    pub fn count_stop(&self) {
        self.stops.fetch_add(1, Ordering::Relaxed);
    }
}
