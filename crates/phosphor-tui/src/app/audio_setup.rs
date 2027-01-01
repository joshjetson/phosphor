//! App methods: the audio interface's input — opening it when something
//! first needs it, the settings the audio setup card changes — and the
//! recorder's writer, from a track's tap to a take on the timeline.

use super::*;

use phosphor_app::audio_track::devices::{input_mismatch, Side};
use phosphor_app::audio_track::recorder::{Event, Landed};
use phosphor_app::audio_track::setup::{CardRow, CUE_KEY, NUDGE_KEY};


impl App {
    /// Open the interface's input if it is not open yet, and answer whether
    /// there is one.
    ///
    /// Not at launch: opening an input is what makes macOS ask for the
    /// microphone, and a player who never records should never be asked.
    /// The first audio track, or the setup card, opens it instead.
    pub(crate) fn ensure_input(&mut self) -> bool {
        if self.nav.audio_setup.input.is_some() {
            return true;
        }
        if self.input_handoff.is_none() {
            return false;
        }
        // The input this computer chose, if it is plugged in; else the
        // system default, and the choice kept for when it is back.
        let name = super::audio_devices::resolve_saved(&mut self.nav.audio_setup.chosen, Side::Input, self.devices.as_ref());
        let mut tried = name;
        let mut opened = self.open_input_device(tried.as_deref());
        // A chosen input that is here but will not open — busy, or now at
        // another rate — gives way to the system default, as a missing one
        // does: shown red, and kept for when it works. Never no input
        // because of a preference.
        if let (Err(reason), Some(chosen)) = (&opened, tried.as_deref()) {
            crate::debug_log::log("AUDIO", &format!("chosen input {chosen}: {reason}"));
            self.nav.audio_setup.chosen.input_missing = true;
            tried = None;
            opened = self.open_input_device(None);
        }
        match opened {
            Ok(()) => {
                if cfg!(target_os = "macos") {
                    self.flash(format!(
                        "listening to {} \u{b7} macOS asks for microphone access the first time",
                        self.nav.audio_setup.input.as_ref().map_or("", |i| i.name.as_str())
                    ));
                }
                // Now there is an input, whether it hears the speakers is
                // known: a song's tracks monitoring through them would howl.
                if let Some(reason) = self.guard_monitoring() {
                    self.flash(reason);
                }
                true
            }
            Err(reason) => {
                // A rate the engine does not run at: the fix, in a line.
                let list = self.devices.list();
                let reason = input_mismatch(&list, tried.as_deref(), self.nav.audio_setup.sample_rate)
                    .map_or(reason, |m| m.reason);
                crate::debug_log::log("AUDIO", &format!("no input: {reason}"));
                self.flash(reason.clone());
                self.nav.audio_setup.no_input = Some(reason);
                false
            }
        }
    }

    /// Move the latency nudge `steps` milliseconds and remember it for this
    /// machine — for the open input, by its name, or with none open, as the
    /// one nudge there was before.
    pub(crate) fn step_latency_nudge(&mut self, steps: i32) {
        use phosphor_app::audio_track::setup::{with_nudge, NUDGE_BY_INPUT_KEY};
        let ms = self.nav.audio_setup.step_nudge(steps);
        match self.nav.audio_setup.input.as_ref() {
            Some(input) => {
                let map = with_nudge(phosphor_app::config::read(NUDGE_BY_INPUT_KEY), &input.name, ms);
                phosphor_app::config::write(NUDGE_BY_INPUT_KEY, map);
            }
            None => phosphor_app::config::write(NUDGE_KEY, serde_json::Value::from(ms)),
        }
        self.flash(format!("latency nudge {ms:+} ms \u{b7} recordings land {}", match ms {
            0 => "where measured".to_string(),
            ms if ms > 0 => format!("{ms} ms earlier"),
            ms => format!("{} ms later", -ms),
        }));
    }

    /// Give a new audio track its tap, and the writer the other end of it.
    /// Nothing to do without an audio device, where nothing records.
    pub(crate) fn connect_recorder(&self, track_id: usize) {
        let Some(recorder) = self.recorder.as_ref() else { return };
        let (tap, reader, keep) = phosphor_core::record_tap::record_tap(self.nav.audio_setup.sample_rate);
        // Kept here until both ends are gone, so neither the writer's drop
        // nor the audio thread's — when the track goes — is the free.
        for part in keep.into_parts() {
            self.audio_pins.hold_any(part);
        }
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetRecordTap { track_id, tap });
        recorder.add_track(track_id, reader);
    }

    /// A track that is going stops being read; a take in progress on it is
    /// finished with what it has, and lands nowhere.
    pub(crate) fn disconnect_recorder(&self, track_id: usize) {
        if let Some(recorder) = self.recorder.as_ref() {
            recorder.forget(track_id);
        }
    }

    /// Point the recorder at [`App::recordings_folder`].
    pub(crate) fn point_recorder_at_song(&self) {
        let Some(recorder) = self.recorder.as_ref() else { return };
        recorder.set_folder(self.recordings_folder());
    }

    /// Once a frame: tell the writer how late recordings arrive, and put
    /// whatever it has finished on the timeline.
    pub(crate) fn poll_recorder(&mut self) {
        let Some(recorder) = self.recorder.as_ref() else { return };
        recorder.set_latency(self.nav.audio_setup.lags());
        let mut events = Vec::new();
        while let Some(event) = recorder.try_event() {
            events.push(event);
        }
        self.hear_recorder(events);
    }

    /// What the writer said: takes onto the timeline, and the trouble it
    /// had in words.
    pub(crate) fn hear_recorder(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Landed(landed) => self.land_audio_take(landed),
                Event::Failed { reason, .. } => {
                    crate::debug_log::log("RECORD", &reason);
                    self.flash(format!(
                        "the disk refused a recording \u{b7} {reason} \u{b7} the take is kept and the next save writes it"
                    ));
                }
                Event::Lost { frames, marks, .. } => {
                    let ms = frames * 1000 / u64::from(self.nav.audio_setup.sample_rate.max(1));
                    crate::debug_log::log("RECORD", &format!("lost {frames} frame(s) and {marks} mark(s)"));
                    self.flash(if marks > 0 {
                        "disk too slow \u{b7} where a take starts or ends was lost \u{b7} check the newest takes".to_string()
                    } else {
                        format!("disk too slow \u{b7} {ms} ms of the take was lost (filled with silence)")
                    });
                }
            }
        }
    }

    /// A finished take, onto its track: stacked on the clip it was recorded
    /// over or a clip of its own, one undo step, and the engine told.
    pub(crate) fn land_audio_take(&mut self, mut landed: Landed) {
        landed.take.path =
            phosphor_app::sampler::sidecar::stored_path(self.session_path.as_deref(), &landed.take.path);
        // What the engine holds of the track before the landing: a comp
        // the take is stacked into may come back cut or joined.
        let before = self.nav.tracks.iter().position(|t| t.mixer_id == Some(landed.track_id)).map_or_else(Vec::new, |i| self.clip_spans(i));
        let heard = landed.take.pcm.as_ref().map_or(0, |p| p.frames()).saturating_sub(landed.take.skip.max(0) as u64);
        let Some((track_idx, placed)) = self.nav.receive_audio_take(landed) else {
            crate::debug_log::log("RECORD", "a take landed for a track that has gone");
            return;
        };
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let from_computer = track.input.is_computer();
        let (Some(mixer_id), name) = (track.mixer_id, phosphor_app::state::elide_right(&track.name, 12)) else { return };
        let takes_at = |index: usize| track.clips.get(index).and_then(|c| c.audio.as_ref()).map_or(0, |a| a.takes.len());
        let message = match placed {
            phosphor_app::state::Placed::Stacked(index) | phosphor_app::state::Placed::Folded(index) => {
                let takes = takes_at(index);
                self.tell_clips(track_idx, &before);
                self.nav.clamp_clip_selection(track_idx);
                format!("take {takes} on {name} \u{b7} e on the clip comps \u{b7} u undoes")
            }
            phosphor_app::state::Placed::New(index) => {
                if let Some(clip) = track.clips.get(index) {
                    self.send_built(|out| engine_build::new_clip(mixer_id, index, clip, &self.nav.tempo, out));
                }
                format!("take on {name} \u{b7} u undoes")
            }        };
        // A take of the computer is a sample to chop: the way there.
        let message = if from_computer { self.computer_take_words(&name, heard) } else { message };
        self.flash(message);
        // The take lanes follow the comp the take landed in.
        self.reconcile_takes();
    }

    /// Before a take: an armed audio track with no input to hear records
    /// silence, so say so and why — once, as the take starts. Answers
    /// whether it did.
    pub(crate) fn warn_if_audio_has_no_input(&mut self) -> bool {
        // A track on the computer needs its capture, not the interface:
        // opening the interface for it would ask for the microphone.
        let mut warned = false;
        if self.nav.tracks.iter().any(|t| t.armed && t.is_audio() && t.input.is_computer()) {
            if !self.ensure_computer() {
                return true;
            }
            warned = self.warn_computer_take();
        }
        let armed_interface = self.nav.tracks.iter().any(|t| t.armed && t.is_audio() && !t.input.is_computer());
        if armed_interface && !self.ensure_input() {
            let why = self.nav.audio_setup.no_input.clone().unwrap_or_default();
            self.flash(format!("no input \u{b7} armed audio tracks record silence \u{b7} {why}"));
            return true;
        }
        warned
    }

    /// Which audio tracks a take starting now records, for the flash that
    /// starts it — every armed one records, not only the one under the
    /// cursor, so the player is told: " · audio on vox, gtr", or nothing.
    pub(crate) fn audio_takes_note(&self) -> String {
        let names: Vec<&str> =
            self.nav.tracks.iter().filter(|t| t.armed && t.is_audio()).map(|t| t.name.as_str()).collect();
        if names.is_empty() {
            String::new()
        } else {
            format!(" \u{b7} audio on {}", names.join(", "))
        }
    }

    /// Open the input as soon as an armed audio track needs it — a song
    /// opened, a track armed, one brought back by undo — rather than at the
    /// first R, where the take would start before the input's round trip
    /// had been measured. Not again after a refusal: that was said, and
    /// Space G tries again.
    pub(crate) fn open_input_if_armed(&mut self) {
        let setup = &self.nav.audio_setup;
        let wanted = self.nav.tracks.iter().any(|t| t.armed && t.is_audio() && !t.input.is_computer());
        if wanted && setup.input.is_none() && setup.no_input.is_none() {
            self.ensure_input();
        }
    }

    /// Arm or disarm the track under the cursor.
    pub(crate) fn toggle_arm(&mut self) {
        self.toggle_arm_at(self.nav.track_cursor);
    }

    /// `r` on a strip, from the tracks pane or the mixer: armed, or a
    /// refusal in words where nothing can record.
    pub(crate) fn arm_key(&mut self) {
        if self.nav.current_track().is_some_and(|t| t.is_group()) {
            self.flash("a group records nothing \u{00b7} arm a track in it");
        } else if self.nav.current_track().is_some_and(|t| t.is_bus()) {
            self.flash("a return or the master records nothing \u{00b7} arm a track");
        } else {
            self.toggle_arm();
        }
    }

    /// `n` on a strip, from the tracks pane or the mixer: the shared rename
    /// box over its name, or why it keeps it.
    pub(crate) fn rename_key(&mut self) {
        let Some(track) = self.nav.tracks.get(self.nav.track_cursor) else { return };
        if track.is_live() || track.is_group() || track.return_slot().is_some() {
            let current = self.nav.strip_name(self.nav.track_cursor);
            self.nav.input_modal.open_rename(&current);
        } else if track.is_master() {
            self.flash("the master keeps its name");
        }
    }

    /// `s` on a strip, from the tracks pane or the mixer: soloed, or a
    /// refusal in words on a strip that is always heard.
    pub(crate) fn solo_key(&mut self) {
        if let Some(refusal) = self.nav.toggle_solo() {
            self.flash(refusal);
        }
    }

    /// Arm or disarm the track at `track_idx`, opening the input if an
    /// audio track now wants it.
    pub(crate) fn toggle_arm_at(&mut self, track_idx: usize) {
        if let Some(track) = self.nav.tracks.get(track_idx).filter(|t| t.frozen.is_some() && !t.armed) {
            let words = super::freeze::record_refusal(&track.name);
            return self.flash(words);
        }
        // One capture of the computer at a time: a track on another app
        // than one already armed waits until that one is disarmed.
        if let Some(track) = self.nav.tracks.get(track_idx).filter(|t| !t.armed && t.is_audio() && t.input.is_computer()) {
            let setup = &self.nav.audio_setup.computer;
            if let Some(why) = phosphor_app::audio_track::computer::refusal(setup, &self.nav.tracks, track_idx, &track.computer) {
                return self.flash(why);
            }
        }
        // A track on sys armed starts no capture yet: R does, so the
        // system's question never comes from a key meant for the arm.
        self.nav.toggle_arm_at(track_idx);
        self.open_input_if_armed();
    }

    /// A song saved with monitoring on, opened where the computer's own mic
    /// hears its own speakers, would howl: monitoring goes off on its audio
    /// tracks, and the answer is why, to be said.
    pub(crate) fn guard_monitoring(&mut self) -> Option<&'static str> {
        let reason = self.nav.audio_setup.feedback_risk()?;
        let mut turned_off = false;
        for track in self.nav.tracks.iter_mut().filter(|t| t.is_audio() && t.monitor) {
            track.monitor = false;
            track.sync_to_audio();
            turned_off = true;
        }
        turned_off.then_some(reason)
    }

    /// Space G: the card, with the input opened so its meters move.
    pub(crate) fn open_audio_setup(&mut self) {
        self.ensure_input();
        self.nav.audio_setup.open = true;
    }

    /// The card's keys: j/k a row and Enter its job — the input's and the
    /// output's device lists among them — or each job's own letter; h/l the
    /// nudge; and out. Closing it stops the tone — a tone left sounding
    /// under the song is nobody's intention.
    pub(crate) fn handle_audio_setup_keys(&mut self, key: crossterm::event::KeyEvent) {
        let key = capital(key, Arrows::Across);
        // A device list up has every key until a device is picked or Esc.
        if self.nav.audio_setup.picker.is_some() {
            return self.device_picker_key(key.code);
        }
        if key.code == KeyCode::Tab || key.code == KeyCode::BackTab {
            self.nav.midi_out.setup_midi = !self.nav.midi_out.setup_midi;
            if self.nav.midi_out.setup_midi {
                self.rescan_midi_out();
                self.refresh_midi_inputs();
            }
            return;
        }
        if self.nav.midi_out.setup_midi && self.midi_setup_keys(key.code) {
            return;
        }
        match key.code {
            // A scan started here is stopped here first, as in the list.
            KeyCode::Esc if self.plugin_scan.is_some() => {
                if let Some((scanning, _)) = &self.plugin_scan {
                    scanning.cancel();
                }
            }
            KeyCode::Esc | KeyCode::Char('q' | 'g') => {
                if self.nav.audio_setup.test_tone {
                    self.toggle_test_tone();
                }
                self.nav.audio_setup.open = false;
            }
            KeyCode::Char('h') | KeyCode::Left => self.step_latency_nudge(-1),
            KeyCode::Char('l') | KeyCode::Right => self.step_latency_nudge(1),
            KeyCode::Char('H') => self.step_latency_nudge(-10),
            KeyCode::Char('L') => self.step_latency_nudge(10),
            KeyCode::Char('t') => self.toggle_test_tone(),
            // The same scan as the rescan row at the top of the plugin list.
            KeyCode::Char('s') => self.start_plugin_scan(true),
            KeyCode::Char('o') => self.step_cue_output(),
            // The devices: `o` is where the cue goes, `O` the heavier
            // choice of where everything goes. Enter on their rows too.
            KeyCode::Char('i') => self.open_device_picker(Side::Input),
            KeyCode::Char('O') => self.open_device_picker(Side::Output),
            KeyCode::Char('j') | KeyCode::Down => self.nav.audio_setup.step_row(true),
            KeyCode::Char('k') | KeyCode::Up => self.nav.audio_setup.step_row(false),
            KeyCode::Enter => self.enter_on_card_row(),
            _ => {}
        }
    }

    /// Enter on the card's row under the cursor: that row's job, the same
    /// one its letter does.
    fn enter_on_card_row(&mut self) {
        match self.nav.audio_setup.card_row() {
            CardRow::Input => self.open_device_picker(Side::Input),
            CardRow::Output => self.open_device_picker(Side::Output),
            CardRow::Latency => self.flash("h/l nudge the latency \u{b7} H/L by 10 ms"),
            CardRow::Tone => self.toggle_test_tone(),
            CardRow::Cue => self.step_cue_output(),
            CardRow::Computer => self.open_screen_recording_setting(),
            CardRow::Plugins => self.start_plugin_scan(true),
        }
    }

    /// The setup card's MIDI tab: j/k a port, Enter its clock (off, while
    /// playing, always), h/l its offset (H/L by a millisecond); `f` which
    /// clock the song follows — its own, or an input's — `F` straight back
    /// to its own, and `[` `]` the followed input's sync delay (`{` `}` by
    /// 5 ms). Answers
    /// whether the key was one of these; Esc and the rest are the card's.
    fn midi_setup_keys(&mut self, code: KeyCode) -> bool {
        let rows = self.nav.midi_out.setup_ports().len();
        let row = self.nav.midi_out.setup_row.min(rows.saturating_sub(1));
        let port = self.nav.midi_out.setup_port();
        match code {
            KeyCode::Char('f') => self.cycle_sync(),
            KeyCode::Char('F') => self.sync_internal(),
            KeyCode::Char('[') => self.step_sync_delay(-5),
            KeyCode::Char(']') => self.step_sync_delay(5),
            KeyCode::Char('{') => self.step_sync_delay(-50),
            KeyCode::Char('}') => self.step_sync_delay(50),
            KeyCode::Char('j') | KeyCode::Down => self.nav.midi_out.setup_row = (row + 1).min(rows.saturating_sub(1)),
            KeyCode::Char('k') | KeyCode::Up => self.nav.midi_out.setup_row = row.saturating_sub(1),
            KeyCode::Enter | KeyCode::Char('c') => {
                let Some(port) = port else { return true };
                let mode = self.nav.midi_out.clock.cycle(&port, false);
                self.save_clock_prefs();
                let words = phosphor_app::midi_out::clock::mode_label(mode);
                self.flash(format!("clock to {port}: {words}"));
            }
            KeyCode::Char('h' | 'l' | 'H' | 'L') | KeyCode::Left | KeyCode::Right => {
                let Some(port) = port else { return true };
                let up = matches!(code, KeyCode::Char('l' | 'L') | KeyCode::Right);
                let big = matches!(code, KeyCode::Char('H' | 'L'));
                if self.nav.midi_out.clock.of(&port).mode == phosphor_midi::out::schedule::ClockMode::Off {
                    self.flash("turn its clock on first \u{b7} enter");
                } else if self.nav.midi_out.clock.step_offset(&port, up, big) {
                    self.save_clock_prefs();
                    let tenths = self.nav.midi_out.clock.of(&port).offset_us / 100;
                    self.flash(format!("clock offset {}", phosphor_app::midi_out::field::latency_words(tenths as i16)));
                }
            }
            _ => return false,
        }
        true
    }

    /// The playground's cue to its next route, kept for this machine.
    pub(crate) fn step_cue_output(&mut self) {
        let route = self.nav.audio_setup.step_cue();
        phosphor_app::config::write(CUE_KEY, serde_json::Value::from(route.label()));
        let words = self.nav.audio_setup.cue_words();
        self.flash(format!("cue {words}"));
    }

    /// Turn the setup card's test tone on or off.
    pub(crate) fn toggle_test_tone(&mut self) {
        let on = !self.nav.audio_setup.test_tone;
        self.nav.audio_setup.test_tone = on;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetTestTone { on });
        self.flash(if on { "test tone on \u{b7} 440 Hz in both speakers" } else { "test tone off" });
    }
}
