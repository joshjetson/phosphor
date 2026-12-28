//! The instrument panel's clipboard: a run of one instrument's controls,
//! copied with `y` on its page and laid onto another run of the same shape
//! with `p` — an organ's drawbar set, a CS-80's whole channel.
//!
//! One clipboard for every panel, so the organ and the CS-80 copy and paste
//! the same way and a paste can never land a set of drawbars on a channel.
//! A paste is one undo step however many controls it moves, and every
//! value it sets is sent to the audio thread at once.

use std::ops::Range;

use super::*;

/// What `y` took off a panel: whose controls, and their values as stored,
/// part-way ones included.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PanelClip {
    pub(crate) instrument: InstrumentType,
    pub(crate) values: Vec<f32>,
}

impl App {
    /// The panel the keys are on.
    pub(crate) fn panel_params(&self) -> &[f32] {
        self.nav.panel().map_or(&[], |view| view.params)
    }

    /// `y` on a page: the controls in `range` copied.
    pub(crate) fn copy_panel_range(&mut self, range: Range<usize>) {
        let Some(view) = self.nav.panel() else { return };
        let Some(values) = view.params.get(range).map(<[f32]>::to_vec) else { return };
        self.panel_clip = Some(PanelClip { instrument: view.instrument, values });
    }

    /// The copied run, if it was taken from `instrument` and is `len` long:
    /// the only shape `p` lays down where the cursor is.
    pub(crate) fn panel_clip_fitting(&self, instrument: InstrumentType, len: usize) -> Option<Vec<f32>> {
        self.panel_clip.as_ref().filter(|clip| clip.instrument == instrument && clip.values.len() == len).map(|clip| clip.values.clone())
    }

    /// `values` laid onto the panel from control `first`, as one undo step,
    /// every one of them heard at once. A paste goes where it is put: a
    /// control a lane plays is taken off it first, not turned from the
    /// lane's place.
    pub(crate) fn paste_panel_range(&mut self, first: usize, values: &[f32]) {
        let track = self.nav.track_cursor;
        self.as_one_step(|app| {
            for (offset, &value) in values.iter().enumerate() {
                let lane = phosphor_app::envelope::Param::Control(phosphor_app::lfo::Target::Instrument(first + offset));
                app.nav.take_over_lane(track, lane);
                app.nav.set_synth_param(first + offset, value);
                app.send_panel_param(first + offset);
            }
        });
    }

    /// `change`, however many controls it moves, as one press of `u`.
    pub(crate) fn as_one_step(&mut self, change: impl FnOnce(&mut Self)) {
        let mark = self.nav.begin_undo_gesture();
        change(self);
        let _ = self.nav.fold_undo_since(mark);
        self.nav.end_undo_gesture();
    }
}
