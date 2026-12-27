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
        // The page's held level lets go when the keys leave the page.
        if !self.nav.master_page_shown() || self.nav.focused_pane != Pane::ClipView {
            self.nav.master.held = false;
        }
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

    /// A key on the master's page: `j`/`k` walk its controls; Enter holds
    /// the level for `h`/`l` (`H`/`L` in fives) until Esc, as a track's
    /// fader holds, and on the others throws mute or mono or measures the
    /// loudness again; `m` mutes from anywhere on it. Answers whether the
    /// key was the page's.
    pub(crate) fn master_page_key(&mut self, code: KeyCode) -> bool {
        use phosphor_app::master_meter::PageRow;
        let Some(master) = self.nav.tracks.iter().position(phosphor_app::state::TrackState::is_master) else { return false };
        let level = |app: &mut Self, steps| app.step_mix(master, phosphor_app::midi_learn::Mix::Volume, steps);
        if self.nav.master.held {
            match code {
                KeyCode::Char('h') | KeyCode::Left => level(self, -1),
                KeyCode::Char('l') | KeyCode::Right => level(self, 1),
                KeyCode::Char('H') => level(self, -5),
                KeyCode::Char('L') => level(self, 5),
                KeyCode::Esc | KeyCode::Enter => self.nav.master.held = false,
                // Every other key goes where it would: Space still opens
                // its menu with the level held.
                _ => return false,
            }
            return true;
        }
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.nav.master.row = self.nav.master.row.step(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.master.row = self.nav.master.row.step(-1),
            KeyCode::Char('m') => self.nav.toggle_mute(),
            KeyCode::Enter => match self.nav.master.row {
                PageRow::Level => {
                    self.nav.master.held = true;
                    self.flash("master level: h/l turns \u{00b7} esc lets go");
                }
                PageRow::Mute => self.nav.toggle_mute(),
                PageRow::Mono => self.toggle_mono(),
                PageRow::Loudness => self.reset_master_reading(),
            },
            _ => return false,
        }
        true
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
