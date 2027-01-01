//! App methods: following a MIDI clock — choosing the input (`f` on the
//! setup card's MIDI tab), telling the engine and the input callbacks, and
//! what the player's play and record do while a master runs the song.
//!
//! The words are [`phosphor_app::midi_sync`]'s; the following itself is the
//! engine's (`phosphor_core::mixer::clock_follow`).

use super::transport::Roll;
use super::*;
use phosphor_app::midi_sync::{MidiSync, PREF};

impl App {
    /// At launch: the input this computer follows, if it follows one, as
    /// `config.json` keeps it — the engine and the callbacks told.
    pub(crate) fn start_following(&mut self) {
        if cfg!(test) {
            return;
        }
        let port = MidiSync::from_pref(phosphor_app::config::read(PREF).as_ref());
        if port.is_some() {
            self.follow_clock_from(port, false);
        }
    }

    /// Follow the clock of `port`, or the song's own with `None`: kept for
    /// this computer, the input callbacks pointed at it and the engine
    /// told. `say` puts what changed on the bar.
    pub(crate) fn follow_clock_from(&mut self, port: Option<String>, say: bool) {
        let was = self.nav.midi_sync.following();
        self.nav.midi_sync.port = port;
        if !cfg!(test) {
            phosphor_app::config::write(PREF, self.nav.midi_sync.to_pref());
        }
        if let Some(inputs) = self.midi_inputs.as_mut() {
            inputs.follow(self.nav.midi_sync.port.as_deref());
        }
        let now = self.nav.midi_sync.following();
        if now != was {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::FollowClock(now));
        }
        if !now && was {
            // The song's own tempo again, where the playhead is.
            self.push_tempo_map();
        }
        if say {
            let words = match self.nav.midi_sync.port.as_deref() {
                // The clock out to the master held says so first: it is the
                // one thing that changed without being asked.
                Some(port) if self.nav.midi_out.clock.ports.iter().any(|p| self.nav.midi_sync.holds_clock_out(&p.port)) => {
                    format!("sync: follow {port} \u{b7} its clock out held")
                }
                Some(port) => format!("sync: follow {port} \u{b7} tempo, play and stop come from it"),
                None => "sync: internal \u{b7} the song's own tempo".to_string(),
            };
            self.flash(phosphor_app::state::elide_right(&words, 60));
        }
    }

    /// `f` on the setup card's MIDI tab: internal, then each input in turn.
    pub(crate) fn cycle_sync(&mut self) {
        self.refresh_midi_inputs();
        let next = self.nav.midi_sync.next_port();
        if next.is_none() && !self.nav.midi_sync.following() {
            return self.flash("no MIDI inputs found \u{b7} plug the master in");
        }
        self.follow_clock_from(next, true);
    }

    /// The inputs there are, for the setup card: read while it is open.
    pub(crate) fn refresh_midi_inputs(&mut self) {
        if let Some(inputs) = self.midi_inputs.as_ref() {
            let names = inputs.input_names();
            if names != self.nav.midi_sync.inputs {
                self.nav.midi_sync.inputs = names;
            }
        }
    }

    /// Once a frame while following: the screen's tempo is the master's.
    /// And the card's input list kept current while the card is up.
    pub(crate) fn poll_midi_sync(&mut self) {
        if self.nav.audio_setup.open && self.nav.midi_out.setup_midi {
            self.refresh_midi_inputs();
        }
        if let Some(c) = self.nav.midi_sync.status.centibpm().filter(|_| self.nav.midi_sync.following()) {
            self.nav.tempo_bpm = c as f32 / 100.0;
        }
    }

    /// Play, or R, from stopped while following: the master decides when
    /// the song rolls, so there is no count-in. While it runs, play joins
    /// it on the next bar line; while it is stopped, R arms recording for
    /// its Start and play says to press play there. `None` when not
    /// following: the song starts as ever.
    pub(crate) fn roll_following(&mut self, roll: Roll) -> Option<bool> {
        let port = self.nav.midi_sync.port.clone()?;
        let transport = &self.engine.transport;
        let waiting = self.nav.midi_sync.play_refusal();
        if roll == Roll::LoopRecord {
            // R arms, and R again while the master has not started
            // disarms: the switch R throws is the record switch.
            if waiting.is_some() && transport.is_recording() {
                transport.toggle_record();
                self.flash("rec off");
                return Some(false);
            }
            if !transport.is_recording() {
                transport.toggle_record();
            }
        }
        let words = match waiting {
            Some(_) if transport.is_recording() => format!("rec armed \u{b7} starts with {port}'s play"),
            Some(refusal) => refusal,
            None => {
                transport.play();
                format!("joins {port} on the next bar line")
            }
        };
        self.flash(phosphor_app::state::elide_right(&words, 60));
        Some(false)
    }
}
