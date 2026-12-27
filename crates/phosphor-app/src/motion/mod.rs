//! Motion: the screen moving with the music while it plays, each piece of
//! it saying something — sparks where the playhead strikes a note
//! ([`sparks`]), what the track under the cursor is sounding
//! ([`sounding`]), how busy each kind of track is ([`groups`]), the clips
//! that are playing lit, and the scope's picture of the mix ([`scope`]).
//!
//! One setting, kept in `config.json` as a preference of this computer:
//! off, calm or full. Off draws the screen exactly as it was before any of
//! this — light over SSH and on a Raspberry Pi, and nothing flashing for a
//! player who would rather not. Calm is the default. The scope is a view
//! the player opens, so it works whatever the setting.
//!
//! UI-free: the front end calls [`Motion::follow`] once before each frame
//! and draws from what it holds.

pub mod groups;
pub mod scope;
pub mod sounding;
pub mod sparks;
pub mod strike;

use phosphor_core::transport::TransportSnapshot;

use crate::state::NavState;

/// How much moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Level {
    /// Nothing new: the screen as it always was.
    #[default]
    Off,
    /// The readouts, the glow behind the playhead and on sounding notes,
    /// a modest burst of sparks in the roll.
    Calm,
    /// More sparks, and a flash on the lanes as each note starts.
    Full,
}

/// The `config.json` key.
const KEY: &str = "motion";

/// A frame slower than this throws no sparks: a struggling screen — a
/// Raspberry Pi, a slow link — is not given more to draw.
pub const SLOW_FRAME_MS: u64 = 33;

impl Level {
    /// The setting after this one: off, calm, full and round.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Calm,
            Self::Calm => Self::Full,
            Self::Full => Self::Off,
        }
    }

    /// Whether anything new is drawn at all.
    #[must_use]
    pub fn on(self) -> bool {
        self != Self::Off
    }

    /// The burst a struck note throws in the roll: a modest one on calm,
    /// a spray on full, none off.
    #[must_use]
    pub fn burst(self) -> Option<sparks::Burst> {
        match self {
            Self::Off => None,
            Self::Calm => Some(sparks::Burst { count: 6, reach: (3.0, 5.0) }),
            Self::Full => Some(sparks::Burst { count: 24, reach: (6.0, 11.0) }),
        }
    }

    /// Whether the lanes flash as notes start.
    #[must_use]
    pub fn lane_flashes(self) -> bool {
        self == Self::Full
    }

    /// The word for it, as `config.json` keeps it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Calm => "calm",
            Self::Full => "full",
        }
    }

    /// What the bottom bar says when it is set.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::Off => "motion: off \u{b7} only the playhead moves",
            Self::Calm => "motion: calm \u{b7} glow and a few sparks",
            Self::Full => "motion: full \u{b7} more sparks, lane flashes",
        }
    }

    /// The player's setting, calm when there is none yet.
    #[must_use]
    pub fn load() -> Self {
        match crate::config::read(KEY).as_ref().and_then(|v| v.as_str()) {
            Some("off") => Self::Off,
            Some("full") => Self::Full,
            _ => Self::Calm,
        }
    }

    /// Keep the setting for the next run.
    pub fn save(self) {
        crate::config::write(KEY, self.word().into());
    }
}

/// Everything motion holds between frames.
#[derive(Debug, Default)]
pub struct Motion {
    pub level: Level,
    /// The roll's sparks.
    pub sparks: sparks::Sparks,
    /// The playhead between frames, for what it struck.
    follow: strike::Follow,
    /// The clip the roll's sparks belong to.
    sparks_for: Option<(usize, usize)>,
    pub sounding: sounding::Sounding,
    pub groups: groups::Groups,
    /// The scope's reading, while it is open.
    pub scope: Option<Box<scope::Scope>>,
    /// The frame's clock, for drawing what fades.
    pub now_ms: u64,
}

impl Motion {
    /// Read everything once for the frame about to be drawn: `now_ms` is
    /// the clock, `frame_ms` how long the last frame took.
    pub fn follow(&mut self, nav: &NavState, snap: &TransportSnapshot, now_ms: u64, frame_ms: u64) {
        self.now_ms = now_ms;
        if let Some(scope) = self.scope.as_mut() {
            scope.update(now_ms);
        }
        if !self.level.on() {
            // Turned on again mid-song, the first frame is a start: a
            // stale reading would strike the whole stretch between.
            self.follow.reset();
            return;
        }
        self.sounding.update(nav, snap, now_ms);
        self.groups.update(&nav.tracks, now_ms);
        self.throw_sparks(nav, snap, frame_ms);
    }

    /// Sparks for the notes the playhead struck in the clip the roll shows,
    /// when its track is heard.
    fn throw_sparks(&mut self, nav: &NavState, snap: &TransportSnapshot, frame_ms: u64) {
        if nav.clip_view_target != self.sparks_for {
            self.sparks_for = nav.clip_view_target;
            self.sparks.clear();
            self.follow.reset();
        }
        let looped = (nav.loop_editor.enabled).then_some((nav.loop_editor.start, nav.loop_editor.end));
        let spans = self.follow.step(snap.playing, snap.position_ticks, looped);
        let Some((ti, clip)) = nav.clip_view_target.and_then(|(ti, _)| Some((ti, nav.active_clip()?))) else { return };
        let Some(burst) = self.level.burst() else { return };
        if frame_ms > SLOW_FRAME_MS || !crate::state::groups::heard(&nav.tracks, ti) {
            return;
        }
        let mut strikes = [(0u8, 0i64, 0u8); sparks::MOST_STRIKES];
        let mut n = 0;
        crate::state::note_order::with_order(nav, clip, |order| {
            for span in spans.into_iter().flatten() {
                strike::struck(clip, order, span, |note, start| {
                    if n < strikes.len() {
                        strikes[n] = (note.note, start, note.velocity);
                        n += 1;
                    }
                });
            }
        });
        for &(pitch, start, velocity) in &strikes[..n] {
            self.sparks.strike(pitch, start, burst.count_for(velocity), burst, self.now_ms);
        }
    }

    /// The song ticks a lane's flash lasts at `tick`: 120 ms at the tempo
    /// there, and at least one tick.
    #[must_use]
    pub fn flash_ticks(nav: &NavState, tick: i64) -> i64 {
        let ppq = phosphor_core::transport::Transport::PPQ as f64;
        ((0.12 * nav.tempo.bpm_at(tick) / 60.0 * ppq) as i64).max(1)
    }
}
