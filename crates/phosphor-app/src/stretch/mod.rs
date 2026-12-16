//! Time-stretch, the app's side: what a sound's `sync` setting is, the
//! guess at a loop's own tempo, and the renders that make it follow the
//! song's.
//!
//! The stretching itself is phosphor-dsp's ([`phosphor_dsp::stretch`]):
//! pure functions of a recording and a warp. What lives here is everything
//! that knows about songs — which tempo a sound should follow, which
//! recording it was made at, where its hits are — and the bookkeeping that
//! keeps a render off the audio thread and hands it over when it is ready.

pub mod clip;
pub mod follow;
pub mod guess;
pub mod job;
pub mod renders;

pub use follow::Follow;
pub use job::{Job, Made, RenderKey};
pub use renders::{Renders, Table};

/// How a sound follows the song's tempo.
///
/// The names are the ones a player coming from Ableton already knows, and
/// they are the setting's whole vocabulary: one word on the panel, one in
/// the session file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SyncMode {
    /// Plays at its own speed whatever the tempo. What a one-shot and a
    /// recording made in this song are.
    #[default]
    Off,
    /// Cut at the hits and moved, each hit played at its own speed — drum
    /// loops. What a loaded loop starts on.
    Beats,
    /// Stretched in the spectrum, pitch kept — pads, chords, voices.
    Smooth,
    /// Sped up or slowed down, pitch moving with it — a turntable.
    Repitch,
}

impl SyncMode {
    /// In the order `h`/`l` walk them.
    pub const ALL: [SyncMode; 4] = [SyncMode::Off, SyncMode::Beats, SyncMode::Smooth, SyncMode::Repitch];

    /// The word on the panel and in the session.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Beats => "beats",
            Self::Smooth => "smooth",
            Self::Repitch => "repitch",
        }
    }

    /// The mode a session's word names. Anything unknown — a file from a
    /// build with a mode this one lacks — plays unstretched rather than
    /// failing to open.
    #[must_use]
    pub fn from_label(word: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.label() == word).unwrap_or_default()
    }

    /// `steps` along [`Self::ALL`], stopping at either end.
    #[must_use]
    pub fn step(self, steps: i32) -> Self {
        let at = Self::ALL.iter().position(|&m| m == self).unwrap_or(0) as i32;
        Self::ALL[(at + steps).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    /// `steps` along [`Self::ALL`], going round: from repitch on is off.
    /// For a key that has no partner to step back with — the deck sends
    /// `w` but not `W` — so every mode, off included, is one key away.
    #[must_use]
    pub fn cycle(self, steps: i32) -> Self {
        let at = Self::ALL.iter().position(|&m| m == self).unwrap_or(0) as i32;
        Self::ALL[(at + steps).rem_euclid(Self::ALL.len() as i32) as usize]
    }

    /// For the session's `skip_serializing_if`: off is what a sound is
    /// without the field.
    #[must_use]
    pub fn is_off(word: &str) -> bool {
        word.is_empty() || word == Self::Off.label()
    }
}

/// The lowest and highest tempo a loop's own bpm can be set to. Wider than
/// the guess looks (see [`guess`]): a player who knows the loop is 60 bpm
/// half-time has to be able to say so.
pub const SOURCE_BPM_RANGE: std::ops::RangeInclusive<f64> = 20.0..=999.0;

/// The way a sound follows the tempo and the tempo it was made at, or
/// `None` when it plays its recording whatever the song does.
#[must_use]
pub fn synced(sync: SyncMode, bpm: Option<f64>) -> Option<(SyncMode, f64)> {
    bpm.filter(|_| sync != SyncMode::Off).map(|bpm| (sync, bpm))
}

/// A loop's own tempo a step on: a BPM a step, or half or double with the
/// stride — a guess is wrong by an octave far more often than by a beat.
/// The pad's `bpm` control and an audio clip's keys both step by this.
#[must_use]
pub fn step_bpm(bpm: f64, delta: i32, stride: bool) -> f64 {
    let next = if stride { bpm * 2f64.powi(delta.signum()) } else { bpm + f64::from(delta) };
    clamp_source_bpm(next)
}

/// Where a loop's tempo sits on its dial: evenly by octave across the
/// range, so 60, 120 and 240 are equally far apart, as they are to the ear.
#[must_use]
pub fn bpm_frac(bpm: f64) -> f64 {
    let (lo, hi) = (*SOURCE_BPM_RANGE.start(), *SOURCE_BPM_RANGE.end());
    ((bpm / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
}

/// A sound's own tempo as the screen prints it: `100`, or `92.5` — the
/// map's own words, from the hundredths a tempo is kept in.
#[must_use]
pub fn bpm_label(bpm: f64) -> String {
    phosphor_core::tempo_map::bpm_words(job::centi(bpm))
}

/// A sound's sync in a sentence, the same on a clip's panel and in the
/// flash that changed it: what it does, and the tempo it is made at.
#[must_use]
pub fn sync_words(sync: SyncMode, bpm: Option<f64>) -> String {
    let made = bpm.map_or_else(String::new, |bpm| format!(" \u{00b7} made at {} bpm", bpm_label(bpm)));
    match sync {
        SyncMode::Off => format!("sync off \u{00b7} plays at its own speed{made}"),
        mode => format!("sync {}{made} \u{00b7} follows the tempo", mode.label()),
    }
}

/// What a flash adds when sync was turned on for a sound whose tempo
/// nothing could tell: it was given the song's, so nothing moved, and the
/// player is told how to give it the real one.
pub const UNKNOWN_TEMPO: &str = " \u{00b7} its tempo is unknown \u{00b7} type it on bpm";

/// A loop's own tempo held inside [`SOURCE_BPM_RANGE`], rounded to the
/// hundredth of a BPM the song's tempo map keeps.
#[must_use]
pub fn clamp_source_bpm(bpm: f64) -> f64 {
    if !bpm.is_finite() {
        return 120.0;
    }
    (bpm.clamp(*SOURCE_BPM_RANGE.start(), *SOURCE_BPM_RANGE.end()) * 100.0).round() / 100.0
}

/// A sound's sync and tempo as a session stores them: the sync left out
/// while it is off, the tempo whenever the sound has one — a tempo the
/// player typed is kept for the day sync goes back on. A sound only has a
/// tempo once something said it (a loop's guess, the player), so a
/// session that never used sync reads back byte for byte.
#[must_use]
pub fn to_session(sync: SyncMode, bpm: Option<f64>) -> (String, Option<f64>) {
    match sync {
        SyncMode::Off => (String::new(), bpm),
        mode => (mode.label().into(), bpm),
    }
}

/// And back, the tempo held to its range.
#[must_use]
pub fn from_session(word: &str, bpm: Option<f64>) -> (SyncMode, Option<f64>) {
    (SyncMode::from_label(word), bpm.map(clamp_source_bpm))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_walk_in_order_and_read_back_from_their_words() {
        assert_eq!(SyncMode::Off.step(1), SyncMode::Beats);
        assert_eq!(SyncMode::Repitch.step(1), SyncMode::Repitch, "walked off the end");
        assert_eq!(SyncMode::Beats.step(-5), SyncMode::Off);
        for mode in SyncMode::ALL {
            assert_eq!(SyncMode::from_label(mode.label()), mode);
        }
        assert_eq!(SyncMode::from_label("warp-9"), SyncMode::Off, "an unknown word refused to open");
        assert!(SyncMode::is_off("") && SyncMode::is_off("off") && !SyncMode::is_off("beats"));
    }

    #[test]
    fn cycling_goes_round_and_stepping_stops() {
        assert_eq!(SyncMode::Repitch.cycle(1), SyncMode::Off);
        assert_eq!(SyncMode::Off.cycle(-1), SyncMode::Repitch);
        assert_eq!(SyncMode::Beats.cycle(1), SyncMode::Smooth);
        assert_eq!(step_bpm(100.0, 1, true), 200.0);
        assert_eq!(step_bpm(100.0, -1, true), 50.0);
        assert_eq!(step_bpm(100.0, -1, false), 99.0);
        assert_eq!(step_bpm(15.0, 1, false), 20.0, "held to the range");
    }

    #[test]
    fn a_source_tempo_is_held_to_its_range_and_the_maps_hundredths() {
        assert_eq!(clamp_source_bpm(92.456), 92.46);
        assert_eq!(clamp_source_bpm(5.0), 20.0);
        assert_eq!(clamp_source_bpm(f64::NAN), 120.0);
    }
}
