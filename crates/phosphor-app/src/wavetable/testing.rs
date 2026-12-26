//! The wavetable tests' shared setting: a track playing the synth at Init,
//! its panel open with the keys.

use phosphor_core::project::TrackKind;
use phosphor_dsp::wavetable::bank::patch;
use phosphor_dsp::wavetable::panel::SLOTS;

use crate::state::{ClipTab, ClipViewFocus, InstrumentType, NavState, Pane, TrackState};

/// The Init patch with its matrix emptied — its macros' routings taken
/// out — so a test of the matrix starts from nothing routed.
pub(crate) fn unrouted() -> Vec<f32> {
    let mut params = patch(0).to_vec();
    for slot in 0..SLOTS {
        for (index, value) in super::routing::clearing(slot) {
            params[index] = value;
        }
    }
    params
}

/// A wavetable track at Init, its matrix emptied, its panel open, the
/// cursor on `knob`.
pub(crate) fn nav_on(knob: usize) -> NavState {
    let mut nav = NavState::new(crate::state::initial_tracks());
    let mut track = TrackState::new("wt", 0, true, TrackKind::Instrument, vec![]);
    track.instrument_type = Some(InstrumentType::Wavetable);
    track.synth_params = unrouted();
    nav.tracks.insert(0, track);
    nav.track_cursor = 0;
    nav.focused_pane = Pane::ClipView;
    nav.clip_view.clip_tab = ClipTab::InstConfig;
    nav.clip_view.focus = ClipViewFocus::PianoRoll;
    nav.clip_view.synth_param_cursor = knob;
    nav
}
