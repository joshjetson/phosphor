//! App methods: the effects browser's processes — auto chop, run on what
//! the cursor is at.
//!
//! Auto chop is the chop screen opened on the clip at hand (see
//! `phosphor_app::sampler::chop::source`): an audio clip's sound onto a new
//! sampler track, as `C` on the clip does, or — on a sampler — a recording
//! picked to chop across its keys, as `C` on the pad map does. One screen,
//! whichever door: the settings it shows are the preview, and nothing
//! changes until it lands.

use super::*;

use phosphor_app::sampler::chop::source::{self, ChopSource};
use phosphor_app::state::fx_browser::{Entry, Process};

impl App {
    /// A process chosen in the effects browser.
    pub(crate) fn run_process(&mut self, process: Process) {
        match process {
            Process::AutoChop => self.auto_chop(),
        }
    }

    /// Auto chop on the clip at hand — or, refused, why not.
    pub(crate) fn auto_chop(&mut self) {
        let found = source::source(&self.nav);
        if found.is_ok() {
            self.nav.fx_menu.added(Entry::Process(Process::AutoChop));
        }
        match found {
            Ok(ChopSource::Audio { track, clip }) => {
                self.nav.track_cursor = track;
                self.chop_audio_clip(clip);
            }
            Ok(ChopSource::File { track }) => {
                // The pads first: the screen opens over them.
                self.nav.track_cursor = track;
                self.nav.show_current_track_controls();
                self.open_chop_picker();
            }
            Err(why) => self.flash(why),
        }
    }
}
