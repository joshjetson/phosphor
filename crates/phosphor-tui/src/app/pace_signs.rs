//! What the redraw decision (`pace`) is told on each pass of the loop,
//! read off the app in a few comparisons.
//!
//! Three kinds of thing can change the screen with no key pressed, and
//! each is named here:
//!
//! - **Values another thread or a timer moves**, watched from pass to
//!   pass: the transport (a stop at the song's end, a locate from a
//!   controller), the bottom bar's message, the song's edit count (a take
//!   landing), the track count, the no-sound and overrun warnings, the
//!   update notice. The meters are read by their own pass, which says
//!   whether any of them shows something.
//! - **Work under way that reports as it goes** — renders, imports, a
//!   scan, a plugin loading, the playground's decks, a count-in — drawn at
//!   the full rate until it ends, as every frame was before.
//! - **Screens that are live by nature** — the practice room running, the
//!   scope, the audio setup's input meters, the note lanes lingering after
//!   a key — drawn at the full rate while they are up.
//!
//! Anything else that moves on its own (a warning's blink, an age ticking
//! in the history, an effect's LFO swinging) keeps itself drawn because
//! the frames differ (`pace`), and is never more than a second late to
//! start.
//!
//! Some work needs the loop's full pace with nothing to draw: a MIDI
//! controller's learned knobs and the deck are acted on by the loop, a
//! CLAP plugin is owed its main-thread pass, and a computer key held
//! without key-up has its end timed by the loop.

use std::time::Instant;

use phosphor_core::transport::TransportSnapshot;

use super::pace::{Pace, Signs};
use super::App;

/// What the screen showed last pass that can change behind its back.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Watched {
    transport: Option<TransportSnapshot>,
    /// When the bottom bar's message was set: a new one, even with the
    /// same words, is a frame.
    status: Option<Instant>,
    edit: u64,
    tracks: usize,
    silent: bool,
    struggling: bool,
    update: bool,
}

/// The decision and what it last saw.
#[derive(Debug, Default)]
pub(crate) struct Redraw {
    pub(crate) pace: Pace,
    watched: Watched,
}

impl App {
    /// This pass's signs at `now`: `input` when an event or a MIDI message
    /// was handled since the last pass, `showing` when a meter shows
    /// something (`MeterHolds::update`).
    pub(crate) fn pace_signs(&mut self, snapshot: &TransportSnapshot, input: bool, showing: bool, now: Instant) -> Signs {
        let watched = Watched {
            transport: Some(*snapshot),
            status: self.status_message.as_ref().map(|(_, at)| *at),
            edit: self.nav.undo_stack.edit_id(),
            tracks: self.nav.tracks.len(),
            silent: self.nav.audio_silent,
            struggling: self.nav.audio_struggling,
            update: self.nav.update_available.is_some(),
        };
        let changed = std::mem::replace(&mut self.redraw.watched, watched) != watched;
        let transport = snapshot.playing || snapshot.recording || snapshot.count_in_remaining > 0;
        let moving = transport
            || showing
            || self.value_flash.heat(now) > 0
            || self.work_under_way()
            || self.live_screen_up();
        let busy = self.midi_inputs.as_ref().is_some_and(crate::midi_in::MidiInputs::any)
            || phosphor_app::plugins::host::live::has_plugins()
            || self.nav.computer_keys.holding();
        // The bottom bar's message goes at a known moment.
        let due = self.status_message.as_ref().map(|(_, at)| *at + Self::STATUS_TIMEOUT);
        Signs { input, moving, changed, busy, due }
    }

    /// Work under way whose progress or result the screen follows.
    fn work_under_way(&self) -> bool {
        self.export_job.is_some()
            || self.freeze_job.is_some()
            || self.bounce_job.is_some()
            || self.print_job.is_some()
            || self.aim_job.is_some()
            || self.note_render.is_some()
            || self.chop_listening.is_some()
            || self.plugin_scan.is_some()
            || self.plugin_wait.is_some()
            || self.table_importing()
            || self.audio_importing()
            || self.stretch.busy()
            || phosphor_app::audio_track::peaks::pending()
            || self.nav.playground.loader.busy()
            || self.nav.playground.meter.busy()
            || self.set_recorder.recording().is_some()
            || self.computer_capture.is_some()
            || self.computer_retry.is_some()
            || self.computer_rest.is_some()
            || self.computer_quiet.is_some()
            || self.nav.recording_grace > 0
            // A click waiting for the frame that shows what it lands on,
            // and a drag scrolling at the screen's edge on a timer.
            || self.mouse.waiting.is_some()
            || self.mouse.grab.as_ref().is_some_and(|g| g.edge_due.is_some() || g.stale)
    }

    /// A screen that moves of its own accord while it is up.
    fn live_screen_up(&self) -> bool {
        (self.nav.practice.open && self.nav.practice.run.is_some())
            || self.nav.motion.scope.is_some()
            || self.nav.audio_setup.open
            || crate::ui::keys_recently_held(&self.nav)
    }
}
