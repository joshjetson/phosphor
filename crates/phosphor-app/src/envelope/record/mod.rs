//! Recording knob moves as automation: armed, with the song playing, a turn
//! of any control a lane can draw — by a key, the mouse, a learned knob,
//! the Deck, the mixer — is written into that control's lane, the lane made
//! when there is none.
//!
//! **The arm** is the transport's `write` cell (Space A). Armed, it says
//! the mode: **touch** writes while the control moves and goes back to the
//! lane when it is let go — after [`LET_GO`] with no move for keys and
//! knobs, which have no touch sensor, or as the mouse button comes up —
//! ramping back over [`RETURN`]; **latch** keeps writing the last value
//! until the song stops or the loop goes round. A switch (mute) holds each
//! throw in both. The mode is a preference of this computer; the arm is
//! never saved, so a song never opens writing.
//!
//! **A run** is the song playing while armed, from the start to the stop:
//! one undo step, however many controls it wrote. Points land at the tick
//! the engine was playing when the move arrived — the rule recorded notes
//! follow — read from the transport itself, not the frame's copy.
//!
//! **The setting stays the player's.** A turn while writing goes into the
//! lane only: the change it made to the setting is put back, so the knob's
//! own undo step holds nothing and is dropped, and deleting the lane gives
//! the sound from before the recording. A turn is found by comparing every
//! control's setting with the last look ([`watch`]), as the override watch
//! does for the controls with lanes — whatever road it came by — and it is
//! taken from where the lane had the control, so a key's step from a
//! playing lane moves on from what is heard. An absolute input (a typed
//! value, a learned knob) goes where it was put.
//!
//! UI-free and off the audio thread: a few comparisons a frame while a run
//! is on, nothing at all otherwise.

mod nav;
pub mod thin;
mod touch;
mod watch;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use phosphor_core::transport::Transport;

use super::{Lanes, Param};
pub use touch::{RETURN, STEP_GAP};

/// How long a key or a knob, which has no touch sensor, may rest before a
/// touch lets go: long enough to tap, listen and tap again (Reaper's idle
/// rule for controllers without touch).
pub const LET_GO: Duration = Duration::from_millis(750);

/// The `config.json` key the mode is kept under.
const KEY: &str = "automation_write";

/// What a write does once the control stops moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Goes back to the lane when let go.
    #[default]
    Touch,
    /// Keeps writing the last value until stop or the loop's wrap.
    Latch,
}

impl Mode {
    /// The word on the transport and in `config.json`.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Touch => "touch",
            Self::Latch => "latch",
        }
    }

    /// The other mode.
    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Touch => Self::Latch,
            Self::Latch => Self::Touch,
        }
    }

    /// The mode this computer keeps; touch when none is kept.
    #[must_use]
    pub fn load() -> Self {
        match crate::config::read(KEY).as_ref().and_then(|v| v.as_str()) {
            Some("latch") => Self::Latch,
            _ => Self::Touch,
        }
    }

    /// Kept as this computer's preference.
    pub fn save(self) {
        crate::config::write(KEY, self.word().into());
    }
}

/// The recorder, kept with the automation view.
#[derive(Default)]
pub struct Recorder {
    /// The transport's `write` cell is on.
    pub armed: bool,
    pub mode: Mode,
    /// The transport, for the tick and whether the song plays now — not
    /// as of the last frame. Given by the app once the engine is up.
    clock: Option<Arc<Transport>>,
    run: Option<Run>,
    seen: watch::Seen,
    /// A mouse button is down: a touch moved under it is let go as it
    /// comes up, not after a rest.
    grab: bool,
    /// Controls an absolute input is about to put somewhere, by track id:
    /// the next turn of each goes where it is put.
    absolute: Vec<(usize, Param)>,
    /// A player's input is being handled — a key, the mouse, a learned
    /// knob, the Deck — and the tick it was played at, walked back from its
    /// arrival as a live note is. Only turns made while one is open are
    /// written: a hosted plugin reading back a rounded value, or its panel
    /// arriving, changes a setting with no hand on it.
    input: Option<i64>,
    /// How deep inputs are opened: a click that presses a key opens one
    /// inside another, and only the outer one's close writes.
    depth: u32,
    /// The tracks, by index, a look wrote on since the last undo step took
    /// them: that step keeps the writes out (they are the run's step).
    written_tracks: Vec<usize>,
    /// What the status bar is to say.
    words: Option<String>,
}

/// One run: the song playing while armed.
#[derive(Debug, Default)]
struct Run {
    /// Each track's lanes as they were before the run first wrote on it,
    /// by mixer id: the undo step's before.
    before: Vec<(usize, Lanes)>,
    touches: Vec<touch::Touch>,
    /// Every control written, by track id, in the order first written.
    written: Vec<(usize, Param)>,
    /// The playhead at the last look: where a stop ends what is held.
    last_tick: i64,
    /// The undo stack's newest step when the run began, or last took a
    /// step of its own: a newer one was taken while it wrote.
    mark: u64,
}

/// The transport is a handle; the rest prints as itself.
impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder")
            .field("armed", &self.armed)
            .field("mode", &self.mode)
            .field("run", &self.run)
            .field("grab", &self.grab)
            .finish_non_exhaustive()
    }
}

impl Recorder {
    /// The transport the tick is read from.
    pub fn set_clock(&mut self, clock: Arc<Transport>) {
        self.clock = Some(clock);
    }

    /// Another song opened: a run under way belonged to the tracks that
    /// went — its step would put them back into this one — and a song
    /// always opens unarmed.
    pub fn new_song(&mut self) {
        self.armed = false;
        self.run = None;
        self.seen.forget();
        self.absolute.clear();
        self.grab = false;
        self.input = None;
        self.depth = 0;
        self.written_tracks.clear();
    }

    /// Whether a run is on: what a turn does now is written.
    #[must_use]
    pub fn writing(&self) -> bool {
        self.run.is_some()
    }

    /// Whether `param` of the track with mixer id `id` is being written
    /// now — the lane drawn red while it is.
    #[must_use]
    pub fn writes(&self, id: usize, param: Param) -> bool {
        self.run.as_ref().is_some_and(|run| run.touches.iter().any(|t| t.track == id && t.param == param))
    }

    /// What the status bar is to say, once.
    pub fn take_words(&mut self) -> Option<String> {
        self.words.take()
    }

    /// The tracks a look wrote on since the last call, by index.
    pub fn take_written_tracks(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.written_tracks)
    }

    /// The next turn of `param` on track `id` goes where it is put.
    pub fn mark_absolute(&mut self, id: usize, param: Param) {
        if !self.absolute.contains(&(id, param)) {
            self.absolute.push((id, param));
        }
    }

    /// Whether the next turn of `param` on track `id` was marked absolute;
    /// the mark is used up.
    fn take_absolute(&mut self, id: usize, param: Param) -> bool {
        let before = self.absolute.len();
        self.absolute.retain(|&mark| mark != (id, param));
        self.absolute.len() != before
    }
}
