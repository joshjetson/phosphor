//! App methods: the signal through the open effect — the analyser aimed
//! at the slot whose panel is on the screen before each frame, and `i`
//! stepping what the panels show. See `phosphor_app::analyser`.

use super::*;
use phosphor_app::analyser::{Analyser, View, VIEW_PREF};
use phosphor_core::fx::tap::TapAt;
use phosphor_core::fx::FxTarget;

impl App {
    /// Before each frame: the analyser listening where a panel is open —
    /// moved when the panel moves to another slot or strip, let go of when
    /// none is, so a closed panel costs the audio thread nothing — and its
    /// reading of what came.
    pub(crate) fn follow_analyser(&mut self, now_ms: u64) {
        let wanted = self.nav.analyser_aim();
        if wanted != self.nav.analyser.as_ref().map(|a| a.aim()) {
            match wanted {
                Some(aim) => {
                    let (analyser, tap, keep) = Analyser::open(aim, self.nav.sample_rate);
                    // The rings the mixer's end shares, held here as the
                    // scope's are: the audio thread's drop is never their
                    // free.
                    for part in keep.into_iter().flat_map(|k| k.into_parts()) {
                        self.audio_pins.hold_any(part);
                    }
                    self.send_built(|out| out.push(MixerCommand::SetFxTap { at: aim.at, tap: Some(tap) }));
                    self.nav.analyser = Some(Box::new(analyser));
                }
                None => {
                    self.nav.analyser = None;
                    // Wherever the tap is, it comes out: the place only
                    // says where a new one goes.
                    let at = TapAt::Strip(FxTarget::Master);
                    self.send_built(|out| out.push(MixerCommand::SetFxTap { at, tap: None }));
                }
            }
        }
        if let Some(analyser) = self.nav.analyser.as_mut() {
            analyser.update(now_ms);
        }
    }

    /// `i` on an effect's panel: in and out, out alone, or nothing — one
    /// view for every panel, kept for the next run.
    pub(crate) fn step_analyser_view(&mut self) {
        let view: View = self.nav.analyser_view.next();
        self.nav.analyser_view = view;
        if !cfg!(test) {
            phosphor_app::config::write(VIEW_PREF, view.to_pref());
        }
        self.flash(view.words());
    }
}
