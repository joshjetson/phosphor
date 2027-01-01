//! App methods: following a MIDI clock — choosing the input (`f` on the
//! setup card's MIDI tab, `F` back to internal, `[` `]` its sync delay),
//! telling the engine and the input callbacks, what the player's play and
//! record do while a master runs the song, and the tidy-up a stop from the
//! master needs.
//!
//! The words are [`phosphor_app::midi_sync`]'s; the following itself is the
//! engine's (`phosphor_core::mixer::clock_follow`).

use super::transport::Roll;
use super::*;
use phosphor_app::midi_sync::{MidiSync, DELAY_PREF, PREF};

/// What following remembers between frames.
#[derive(Debug, Default)]
pub(crate) struct SyncMemory {
    /// The master's Stops the engine has counted, as last seen: one more
    /// is a stop to tidy up after.
    stops: u32,
    /// R, with re-record on, cleared the loop range for a take that waits
    /// for the master's Start: R again puts it back.
    pub(crate) cleared: bool,
    /// The master's tempo offered for the song, going back to internal.
    offer: Option<u32>,
}

impl App {
    /// At launch: the input this computer follows, if it follows one, and
    /// each input's sync delay, as `config.json` keeps them — the engine and
    /// the callbacks told.
    pub(crate) fn start_following(&mut self) {
        if cfg!(test) {
            return;
        }
        self.nav.midi_sync.delays = MidiSync::delays_from_pref(phosphor_app::config::read(DELAY_PREF));
        let port = MidiSync::from_pref(phosphor_app::config::read(PREF).as_ref());
        if port.is_some() {
            self.follow_clock_from(port, false);
        }
    }

    /// Follow the clock of `port`, or the song's own with `None`: kept for
    /// this computer, the input callbacks pointed at it and the engine
    /// told — afresh on every change of port, so nothing learned of one
    /// master carries over to another. `say` puts what changed on the bar.
    pub(crate) fn follow_clock_from(&mut self, port: Option<String>, say: bool) {
        let was = self.nav.midi_sync.port.clone();
        // What the master was at, for the song to take if it likes.
        let master = self.nav.midi_sync.status.centibpm().filter(|_| was.is_some());
        self.nav.midi_sync.port = port;
        if !cfg!(test) {
            phosphor_app::config::write(PREF, self.nav.midi_sync.to_pref());
        }
        if let Some(inputs) = self.midi_inputs.as_mut() {
            inputs.follow(self.nav.midi_sync.port.as_deref());
        }
        let now = self.nav.midi_sync.following();
        if self.nav.midi_sync.port != was {
            let tx = &self.engine.shared.mixer_command_tx;
            let _ = tx.send(MixerCommand::FollowDelay(i32::from(self.nav.midi_sync.delay_tenths()) * 100));
            let _ = tx.send(MixerCommand::FollowClock(now));
        }
        if !now && was.is_some() {
            // The song's own tempo again, where the playhead is — and, if
            // the master's was another, the offer of it: what was played
            // and recorded against the master stays in time only at its
            // tempo.
            self.push_tempo_map();
            if say {
                self.offer_master_tempo(master);
                return;
            }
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

    /// `F` on the setup card's MIDI tab: straight back to the song's own
    /// clock.
    pub(crate) fn sync_internal(&mut self) {
        if !self.nav.midi_sync.following() {
            return self.flash("tempo is already the song's own");
        }
        self.follow_clock_from(None, true);
    }

    /// Back on the song's own clock, from a master at `master`: if that
    /// was not the song's tempo, ask whether the song takes it; else say
    /// the tempo is the song's own again.
    fn offer_master_tempo(&mut self, master: Option<u32>) {
        let playhead = self.engine.transport.position_ticks();
        let song = self.nav.tempo.centibpm_at(playhead);
        match master.filter(|&m| m.abs_diff(song) >= 5) {
            Some(m) => {
                self.sync.offer = Some(m);
                let words = format!("use the master's tempo ({:.1}) for the song?  y/n", f64::from(m) / 100.0);
                self.nav.confirm_modal.show(ConfirmKind::MasterTempo, &words);
            }
            None => self.flash(format!("tempo is the song's own again \u{b7} {} bpm", phosphor_core::tempo_map::bpm_words(song))),
        }
    }

    /// Yes: the song's tempo where the playhead is becomes the master's —
    /// one undo step, as a tempo nudge is.
    pub(crate) fn take_master_tempo(&mut self) {
        let Some(master) = self.sync.offer.take() else { return };
        let playhead = self.engine.transport.position_ticks();
        let song = i64::from(self.nav.tempo.centibpm_at(playhead));
        let (map, _) = crate::state::ruler::nudge(&self.nav.tempo, playhead, i64::from(master) - song);
        self.change_tempo_map(map, "tempo", None);
        self.flash(format!("tempo {:.1} bpm \u{b7} the master's \u{b7} u undoes", f64::from(master) / 100.0));
    }

    /// `[` / `]` on the setup card's MIDI tab, by half a millisecond — `{`
    /// / `}` by five: the followed input's sync delay, kept for this
    /// computer and the engine told.
    pub(crate) fn step_sync_delay(&mut self, by: i16) {
        if !self.nav.midi_sync.following() {
            return self.flash("follow an input first \u{b7} f");
        }
        if self.nav.midi_sync.step_delay(by) {
            if !cfg!(test) {
                phosphor_app::config::write(DELAY_PREF, self.nav.midi_sync.delays_pref());
            }
            let us = i32::from(self.nav.midi_sync.delay_tenths()) * 100;
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::FollowDelay(us));
        }
        self.flash(self.nav.midi_sync.delay_words());
    }

    /// Once a frame while following: the screen's tempo is the master's;
    /// the card's input list kept current while the card is up; and each
    /// Stop of the master's that stopped the song — counted by the engine,
    /// so a join held for its bar line or any other pause is not one —
    /// tidied up as the player's own stop is: the take landed, hardware
    /// notes let go, the count-in gone.
    pub(crate) fn poll_midi_sync(&mut self) {
        if self.nav.audio_setup.open && self.nav.midi_out.setup_midi {
            self.refresh_midi_inputs();
        }
        if !self.nav.midi_sync.following() {
            return;
        }
        if let Some(c) = self.nav.midi_sync.status.centibpm() {
            self.nav.tempo_bpm = c as f32 / 100.0;
        }
        let stops = self.nav.midi_sync.status.stops();
        if std::mem::replace(&mut self.sync.stops, stops) != stops {
            self.stop_playback();
        }
        if self.engine.transport.is_playing() {
            self.sync.cleared = false;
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
            // disarms: the switch R throws is the record switch. A range
            // re-record cleared for the take goes back, as when a count-in
            // is called off.
            if waiting.is_some() && transport.is_recording() {
                transport.toggle_record();
                let cleared = std::mem::take(&mut self.sync.cleared);
                if self.restore_re_record_clear(cleared) {
                    self.flash("rec off \u{b7} nothing recorded or cleared");
                } else {
                    self.flash("rec off");
                }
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
