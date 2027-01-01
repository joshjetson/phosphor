//! What the audio thread says about the players, read by the screen: each
//! player's view, the crossfader and the automatic mix's progress — atomics
//! written once a block, never a lock.

use std::sync::atomic::{AtomicU32, Ordering};

use super::{PlayerId, Views};

/// A player as the screen sees it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerView {
    pub slot: Option<u16>,
    /// Waiting for its quantum: a slot, or a stop (`Some(None)`).
    pub queued: Option<Option<u16>>,
    /// Where the playing loop is, 0..1: the ring that drains.
    pub phase: f32,
    /// Ticks since the playing loop started — its times round and where
    /// in this one, from its true start, nudges and all.
    pub ticks: f32,
}

/// What the audio thread says about the players, read by the screen: four
/// atomics a player, and the crossfader and the automatic mix's progress,
/// written once a block.
#[derive(Debug)]
pub struct PlaygroundMeter {
    pub(super) players: [MeterSlot; PlayerId::COUNT],
    pub(super) crossfader: AtomicU32,
    /// The automatic mix's progress, 0..1; below zero while none runs.
    pub(super) mix: AtomicU32,
}

impl Default for PlaygroundMeter {
    fn default() -> Self {
        Self { players: Default::default(), crossfader: AtomicU32::new(0), mix: AtomicU32::new((-1.0f32).to_bits()) }
    }
}

#[derive(Debug, Default)]
pub(super) struct MeterSlot {
    /// The slot playing, plus one; zero for none.
    slot: AtomicU32,
    /// The slot waiting, plus two; one for a stop waiting; zero for none.
    queued: AtomicU32,
    phase: AtomicU32,
    ticks: AtomicU32,
    /// The last placed launch it began, by its placement; zero for none.
    pub(super) landed: AtomicU32,
}

impl PlaygroundMeter {
    /// Every player's view at once: what a frame of the screen reads.
    #[must_use]
    pub fn views(&self) -> Views {
        PlayerId::ALL.map(|p| self.view(p))
    }

    /// Whether anything is going on the screen must follow: a player
    /// playing or waiting for its quantum, or the automatic mix running.
    #[must_use]
    pub fn busy(&self) -> bool {
        let active = |m: &MeterSlot| m.slot.load(Ordering::Relaxed) != 0 || m.queued.load(Ordering::Relaxed) != 0;
        self.players.iter().any(active) || f32::from_bits(self.mix.load(Ordering::Relaxed)) >= 0.0
    }

    #[must_use]
    pub fn view(&self, player: PlayerId) -> PlayerView {
        let m = &self.players[player.index()];
        let slot = m.slot.load(Ordering::Relaxed);
        let queued = m.queued.load(Ordering::Relaxed);
        PlayerView {
            slot: slot.checked_sub(1).map(|s| s as u16),
            queued: match queued {
                0 => None,
                1 => Some(None),
                q => Some(Some((q - 2) as u16)),
            },
            phase: f32::from_bits(m.phase.load(Ordering::Relaxed)),
            ticks: f32::from_bits(m.ticks.load(Ordering::Relaxed)),
        }
    }

    /// The placement of the last placed launch `player` began (see
    /// [`super::PlaygroundCommand::LaunchAt`]); zero for none.
    #[must_use]
    pub fn landed(&self, player: PlayerId) -> u32 {
        self.players[player.index()].landed.load(Ordering::Relaxed)
    }

    /// The crossfader as the audio thread has it — an automatic mix's
    /// moving included.
    #[must_use]
    pub fn crossfader(&self) -> f32 {
        f32::from_bits(self.crossfader.load(Ordering::Relaxed))
    }

    /// How far the automatic mix running has come, 0..1.
    #[must_use]
    pub fn mix(&self) -> Option<f32> {
        Some(f32::from_bits(self.mix.load(Ordering::Relaxed))).filter(|m| *m >= 0.0)
    }

    pub(super) fn publish(&self, player: usize, view: PlayerView) {
        let m = &self.players[player];
        m.slot.store(view.slot.map_or(0, |s| u32::from(s) + 1), Ordering::Relaxed);
        m.queued.store(
            match view.queued {
                None => 0,
                Some(None) => 1,
                Some(Some(s)) => u32::from(s) + 2,
            },
            Ordering::Relaxed,
        );
        m.phase.store(view.phase.to_bits(), Ordering::Relaxed);
        m.ticks.store(view.ticks.to_bits(), Ordering::Relaxed);
    }
}
