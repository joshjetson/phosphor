//! What the track meters hold between frames: the peak tick, the peak
//! number and the clip light.
//!
//! The audio thread publishes each strip's level with its fall already
//! applied (`phosphor_core::engine::VuLevels`); what a meter *remembers* is
//! the screen's business and lives here, read once a frame:
//!
//! * the **peak tick** stands at the loudest level of the last
//!   [`HOLD_MS`] and then drops to where the level is, so a hit leaves a
//!   mark the eye can find after the bar has fallen;
//! * the **peak number** is the loudest level since playback last started
//!   from stop — the number a musician reads to set a gain;
//! * the **clip light** latches when a block reached full scale (the
//!   audio side's own latch, so a clip between two frames is not missed)
//!   and stays lit until playback starts again, as Pro Tools clears its
//!   clip indicators. No key for it: starting the song is the clear.
//!
//! Kept by row, with each row's handle id beside it, so a frame where the
//! rows are as they were costs one comparison a row; a row added, removed
//! or moved finds its own memory again by id.
//!
//! UI-free: the front end calls [`MeterHolds::update`] before it draws.

use super::TrackState;

/// How long the peak tick stands before it drops to the level.
pub const HOLD_MS: u64 = 1_500;

/// One meter's memory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    /// The handle this belongs to, so a row that moved keeps its own.
    id: usize,
    /// The peak tick, linear, and when it was set.
    tick: f32,
    tick_at: u64,
    /// The loudest level since playback started, linear.
    pub max: f32,
    /// A block reached full scale since playback started.
    pub clipped: bool,
}

impl Held {
    fn new(id: usize) -> Self {
        Self { id, tick: 0.0, tick_at: 0, max: 0.0, clipped: false }
    }

    /// The tick, linear.
    #[must_use]
    pub fn tick(&self) -> f32 {
        self.tick
    }

    fn note(&mut self, level: f32, over: bool, now_ms: u64) {
        let level = if level.is_finite() { level.max(0.0) } else { 0.0 };
        if level >= self.tick || now_ms.saturating_sub(self.tick_at) > HOLD_MS {
            self.tick = level;
            self.tick_at = now_ms;
        }
        self.max = self.max.max(level);
        self.clipped |= over;
    }

    fn clear(&mut self) {
        *self = Self::new(self.id);
    }
}

/// Every row's memory, in row order.
#[derive(Debug, Default)]
pub struct MeterHolds {
    rows: Vec<Held>,
    was_playing: bool,
}

impl MeterHolds {
    /// Read every strip's level once: called before each frame is drawn.
    /// Playback starting from stop clears the peaks and the clip lights.
    pub fn update(&mut self, tracks: &[TrackState], playing: bool, now_ms: u64) {
        let restart = playing && !self.was_playing;
        self.was_playing = playing;
        self.follow_rows(tracks);
        for (held, track) in self.rows.iter_mut().zip(tracks) {
            if restart {
                held.clear();
            }
            let Some(handle) = track.handle.as_ref() else { continue };
            let (l, r) = handle.vu.get();
            held.note(l.max(r), handle.vu.take_over(), now_ms);
        }
    }

    /// The memory of row `index`, or an empty one.
    #[must_use]
    pub fn at(&self, index: usize) -> Held {
        self.rows.get(index).copied().unwrap_or(Held::new(usize::MAX))
    }

    /// Line the rows up with `tracks`: untouched when every row still has
    /// its own handle, which is every frame but the ones after an edit.
    fn follow_rows(&mut self, tracks: &[TrackState]) {
        let id = |t: &TrackState| t.handle.as_ref().map_or(usize::MAX, |h| h.id);
        let same = self.rows.len() == tracks.len() && self.rows.iter().zip(tracks).all(|(h, t)| h.id == id(t));
        if same {
            return;
        }
        let old = std::mem::take(&mut self.rows);
        self.rows = tracks
            .iter()
            .map(|t| {
                let want = id(t);
                old.iter().find(|h| h.id == want).copied().unwrap_or(Held::new(want))
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::project::{TrackHandle, TrackKind};
    use std::sync::Arc;

    fn track(id: usize) -> TrackState {
        let mut t = TrackState::new("t", 0, false, TrackKind::Instrument, vec![]);
        t.handle = Some(Arc::new(TrackHandle::new(id, TrackKind::Instrument)));
        t
    }

    fn level(t: &TrackState, v: f32) {
        t.handle.as_ref().unwrap().vu.set(v, v);
    }

    /// The tick stands for the hold time, then comes down to the level;
    /// the number keeps the loudest since playback started.
    #[test]
    fn the_tick_holds_then_drops_and_the_number_keeps_the_most() {
        let tracks = vec![track(1)];
        let mut holds = MeterHolds::default();
        level(&tracks[0], 0.5);
        holds.update(&tracks, true, 0);
        level(&tracks[0], 0.1);
        holds.update(&tracks, true, HOLD_MS);
        assert_eq!(holds.at(0).tick(), 0.5, "the tick fell inside its hold");
        holds.update(&tracks, true, HOLD_MS + 1);
        assert_eq!(holds.at(0).tick(), 0.1, "the tick never dropped");
        assert_eq!(holds.at(0).max, 0.5);
    }

    /// A clip latches, survives stopping, and clears when the song starts
    /// again — with the peak number.
    #[test]
    fn a_clip_holds_until_playback_starts_again() {
        let tracks = vec![track(1)];
        let mut holds = MeterHolds::default();
        holds.update(&tracks, true, 0);
        let release = phosphor_core::engine::vu_release(256, 48_000.0);
        tracks[0].handle.as_ref().unwrap().vu.publish(1.2, 0.3, release);
        holds.update(&tracks, true, 10);
        assert!(holds.at(0).clipped);
        holds.update(&tracks, false, 20);
        holds.update(&tracks, false, 5_000);
        assert!(holds.at(0).clipped, "stopping cleared the light");
        level(&tracks[0], 0.0);
        holds.update(&tracks, true, 6_000);
        assert!(!holds.at(0).clipped, "starting again did not clear it");
        assert_eq!(holds.at(0).max, 0.0);
    }

    /// A row added above keeps every other row's memory with its own track.
    #[test]
    fn a_moved_row_keeps_its_own_memory() {
        let mut tracks = vec![track(1), track(2)];
        let mut holds = MeterHolds::default();
        level(&tracks[1], 0.7);
        holds.update(&tracks, true, 0);
        tracks.insert(0, track(3));
        level(&tracks[2], 0.0);
        holds.update(&tracks, true, 10);
        assert_eq!(holds.at(2).max, 0.7, "track 2's peak did not follow it");
        assert_eq!(holds.at(0).max, 0.0);
        assert_eq!(holds.at(9).max, 0.0, "past the end is an empty meter");
    }
}
