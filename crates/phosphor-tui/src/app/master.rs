//! App methods: the master's monitoring — the mono check, and the loudness
//! reading its panel shows. See `phosphor_app::master_meter`.

use super::*;
use phosphor_app::master_meter::MasterMeter;

impl App {
    /// Before each frame: the master's reading taken while its clip view is
    /// up and let go of when it is not, so a closed panel costs the audio
    /// thread nothing. The scope reads through the same tap and is never
    /// up beside it, standing in the clip view's place; the scope's own
    /// opening and closing send theirs.
    pub(crate) fn follow_master(&mut self, playing: bool) {
        let shown = self.nav.master_view_up();
        let from_stop = playing && !self.nav.master.was_playing;
        self.nav.master.was_playing = playing;
        match (self.nav.master.meter.as_mut(), shown) {
            (Some(meter), true) => {
                // A play from stop is a new pass: the integrated loudness
                // and the held true peak start over with it.
                if from_stop {
                    meter.reset();
                }
                meter.update();
            }
            (None, true) => {
                let (meter, tap, keep) = MasterMeter::open(self.nav.sample_rate);
                for part in keep.into_parts() {
                    self.audio_pins.hold_any(part);
                }
                self.nav.master.meter = Some(Box::new(meter));
                self.send_built(|out| out.push(MixerCommand::SetScopeTap(Some(tap))));
            }
            (Some(_), false) => {
                self.nav.master.meter = None;
                if !self.nav.scope_open() {
                    self.send_built(|out| out.push(MixerCommand::SetScopeTap(None)));
                }
            }
            (None, false) => {}
        }
    }

    /// The master's integrated loudness and held true peak from now: Enter
    /// on its page, or a click on the reading.
    pub(crate) fn reset_master_reading(&mut self) {
        if let Some(meter) = self.nav.master.meter.as_mut() {
            meter.reset();
            self.flash("loudness: measuring again from now");
        }
    }

    /// The mono check on or off: the speakers play the mix summed to mono,
    /// to hear what a phone or a club's mono PA will do to it. A listening
    /// check — not saved, not an undo step, never in an export.
    pub(crate) fn toggle_mono(&mut self) {
        let on = !self.nav.master.mono;
        self.nav.master.mono = on;
        self.send_built(|out| out.push(MixerCommand::SetMonoCheck(on)));
        self.flash(if on { "mono check on \u{00b7} the export stays stereo" } else { "mono check off \u{00b7} stereo again" });
    }
}
