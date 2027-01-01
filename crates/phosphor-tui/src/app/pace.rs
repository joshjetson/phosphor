//! When the screen is drawn: only when something on it can have changed.
//!
//! The loop used to draw the whole screen every 16 ms whatever happened,
//! which kept a core busy with a song sitting still — a few percent on a
//! laptop, far more on a Raspberry Pi. Now each pass of the loop decides,
//! in a handful of comparisons, whether a frame is wanted:
//!
//! - **Something happened** — a key, a click, a paste, a resize: the
//!   screen answers it, and keeps drawing at the full rate for [`HOT_FOR`]
//!   after, so whatever the key set going (an engine's answer, a plugin
//!   loading, a sound ringing out) is seen as it comes.
//! - **Something is moving** — the song playing or recording, a count-in,
//!   a flash draining, a job with a progress bar: the full rate for as
//!   long as it moves.
//! - **Something changed** — a watched value differs from the last pass:
//!   a meter's level or peak tick, a message on the bottom bar, the song
//!   edited, the playhead moved while stopped. The meters fall to nothing
//!   at the full rate, then the screen rests.
//! - **The screen itself moved** — the last frame drawn differed from the
//!   one before. Whatever changes on a screen with nothing above to say so
//!   (a warning blinking, a clock, a card's timer) keeps itself drawn.
//! - **Something is due** — a bottom-bar message runs out at a known
//!   moment, and gets a frame then.
//! - **The safety frame** — at least one a second whatever the rest say,
//!   so nothing can ever sit stale for longer.
//!
//! At rest, the loop waits on the screen's input for up to [`IDLE_TURN`]
//! instead of a frame's time, so a still song costs four passes a second
//! and a frame a second. Some work needs the loop's full pace even with
//! nothing to draw — a computer key held, whose release is timed from the
//! loop — and asks for fast passes without frames.
//!
//! No wall clock is read here: every call is handed `now`, so the rules
//! are tested with time made up.

use std::time::{Duration, Instant};

/// The loop's pace while the screen moves: about sixty frames a second.
pub(crate) const FRAME: Duration = Duration::from_millis(16);

/// How long the screen keeps drawing after the last sign of life. Well
/// over a second, so what changes once a second or so (a warning's blink,
/// an age in the history, a slow LFO's mark on a knob) keeps itself drawn.
pub(crate) const HOT_FOR: Duration = Duration::from_secs(2);

/// The longest the screen goes without a frame.
pub(crate) const SAFETY: Duration = Duration::from_secs(1);

/// The longest a pass waits for input at rest. What needs the loop sooner
/// asks for fast passes instead (`Signs::busy`: a MIDI port open, a
/// plugin loaded, an input listened to), and a timer of the loop's own
/// wakes it on its moment (`Signs::wake`); what is left — a device coming
/// or going, a damaged file's notice, a hangup — is news whenever it
/// comes, seen within this.
pub(crate) const IDLE_TURN: Duration = Duration::from_millis(250);

/// What one pass of the loop saw, for the decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Signs {
    /// An event was handled since the last pass.
    pub input: bool,
    /// Something on the screen is moving of its own accord.
    pub moving: bool,
    /// A watched value changed since the last pass.
    pub changed: bool,
    /// Work that needs the loop's full pace, with or without frames.
    pub busy: bool,
    /// A moment something on the screen is due to change.
    pub due: Option<Instant>,
    /// A moment the loop's own work is due — a timer that may put news on
    /// the screen: a pass then, and a frame only if something changed.
    pub wake: Option<Instant>,
}

/// The decision's memory between passes.
#[derive(Debug, Default)]
pub(crate) struct Pace {
    /// Drawing at the full rate until then.
    hot_until: Option<Instant>,
    /// When the last frame was drawn.
    last_drawn: Option<Instant>,
    /// The pass wants the loop's full pace.
    busy: bool,
    /// The next moment something is due, not yet drawn.
    due: Option<Instant>,
    /// The next moment the loop's own work is due.
    wake: Option<Instant>,
    /// Frames drawn since the run began.
    pub(crate) drawn: u64,
}

impl Pace {
    /// Whether this pass draws a frame, given what it saw at `now`.
    pub(crate) fn wants_frame(&mut self, now: Instant, signs: Signs) -> bool {
        if signs.input || signs.moving || signs.changed {
            self.heat(now);
        }
        self.busy = signs.busy;
        // A timer already run out is the pass's own business, not a wake.
        self.wake = signs.wake.filter(|w| *w > now);
        // A due moment counts until a frame has been drawn at or after it.
        self.due = signs.due.filter(|d| self.last_drawn.is_none_or(|drawn| drawn < *d));
        let hot = self.hot_until.is_some_and(|until| now < until);
        let due = self.due.is_some_and(|d| now >= d);
        let stale = self.last_drawn.is_none_or(|drawn| now.saturating_duration_since(drawn) >= SAFETY);
        hot || due || stale
    }

    /// A frame was drawn at `now`; `moved` says whether it differed from
    /// the one before.
    pub(crate) fn drew(&mut self, now: Instant, moved: bool) {
        self.last_drawn = Some(now);
        self.drawn += 1;
        if moved {
            self.heat(now);
        }
        if self.due.is_some_and(|d| now >= d) {
            self.due = None;
        }
    }

    /// How long the pass after this one may wait for input at `now`: a
    /// frame's time while the screen moves or work is busy, else until the
    /// next due moment, wake or safety frame, and never more than
    /// [`IDLE_TURN`].
    pub(crate) fn wait(&self, now: Instant) -> Duration {
        if self.busy || self.hot_until.is_some_and(|until| now < until) {
            return FRAME;
        }
        let safety = self.last_drawn.map_or(Duration::ZERO, |drawn| (drawn + SAFETY).saturating_duration_since(now));
        let due = self.due.map_or(IDLE_TURN, |d| d.saturating_duration_since(now));
        let wake = self.wake.map_or(IDLE_TURN, |w| w.saturating_duration_since(now));
        IDLE_TURN.min(safety).min(due).min(wake)
    }

    fn heat(&mut self, now: Instant) {
        self.hot_until = Some(now + HOT_FOR);
    }
}

#[cfg(test)]
#[path = "pace_tests.rs"]
mod tests;
