//! How busy each kind of track is, for the transport's little bars:
//! drums, instruments, audio and the effect returns — `DR▆ IN▃ AU▁ FX▅`.
//!
//! Read from the meters the strips already publish, once a frame: each
//! kind's level is its loudest track's, after the fader, so a muted track
//! adds nothing. It jumps up at once and falls over about 300 ms, which
//! keeps a bar from flickering between hits. No bass bar: nothing on a
//! track says it is the bass, and a guessed label is worse than none.
//! Groups and the master are left out — they are sums of the rest.

use crate::state::{InstrumentType, TrackState};

/// The kinds, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Drums,
    Instruments,
    Audio,
    Fx,
}

impl Group {
    pub const ALL: [Self; 4] = [Self::Drums, Self::Instruments, Self::Audio, Self::Fx];

    /// Its two letters on the transport.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Drums => "DR",
            Self::Instruments => "IN",
            Self::Audio => "AU",
            Self::Fx => "FX",
        }
    }

    /// The kind a track is, or `None` for a group or the master.
    #[must_use]
    pub fn of(track: &TrackState) -> Option<Self> {
        if track.is_bus() {
            Some(Self::Fx)
        } else if track.is_audio() {
            Some(Self::Audio)
        } else if !track.is_live() {
            None
        } else if track.instrument_type == Some(InstrumentType::DrumRack) {
            Some(Self::Drums)
        } else {
            Some(Self::Instruments)
        }
    }
}

/// How fast a bar falls: a time constant of 100 ms, so it is all but gone
/// 300 ms after the last hit.
const FALL_MS: f32 = 100.0;

/// Each kind's level, linear, and whether the song has any of the kind.
#[derive(Debug, Default, Clone, Copy)]
pub struct Groups {
    level: [f32; 4],
    present: [bool; 4],
    last_ms: u64,
}

impl Groups {
    /// Read every track's meter once, for the frame about to be drawn.
    pub fn update(&mut self, tracks: &[TrackState], now_ms: u64) {
        let dt = now_ms.saturating_sub(self.last_ms) as f32;
        self.last_ms = now_ms;
        let fall = (-dt / FALL_MS).exp();
        let mut peak = [0.0f32; 4];
        self.present = [false; 4];
        for track in tracks {
            if let Some(g) = Group::of(track) {
                let (l, r) = track.vu_levels();
                let level = l.max(r);
                peak[g as usize] = peak[g as usize].max(if level.is_finite() { level } else { 0.0 });
                self.present[g as usize] = true;
            }
        }
        for (held, now) in self.level.iter_mut().zip(peak) {
            *held = now.max(*held * fall);
        }
    }

    /// The kind's level, linear.
    #[must_use]
    pub fn level(&self, group: Group) -> f32 {
        self.level[group as usize]
    }

    /// Whether the song has a track of the kind: a kind it has none of is
    /// not drawn.
    #[must_use]
    pub fn present(&self, group: Group) -> bool {
        self.present[group as usize]
    }

    /// Hold `level` for `group` as if its loudest track read it — for a
    /// test with no audio thread behind its meters.
    #[cfg(test)]
    pub(crate) fn hit(&mut self, group: Group, level: f32) {
        self.level[group as usize] = self.level[group as usize].max(level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar jumps to a hit and falls back over about 300 ms.
    #[test]
    fn a_bar_jumps_and_falls() {
        let mut groups = Groups::default();
        groups.update(&[], 1_000);
        groups.hit(Group::Drums, 0.8);
        groups.update(&[], 1_016);
        let soon = groups.level(Group::Drums);
        assert!(soon > 0.6 && soon <= 0.8, "fell to {soon} in a frame");
        groups.update(&[], 1_316);
        assert!(groups.level(Group::Drums) < 0.05, "still up after 300 ms");
        assert_eq!(groups.level(Group::Fx), 0.0);
    }
}
