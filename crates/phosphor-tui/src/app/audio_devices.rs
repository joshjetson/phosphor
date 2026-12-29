//! App methods: choosing the input and output devices on the audio setup
//! card — `i` for the input's list, `O` for the output's — and switching
//! to them while Phosphor runs.
//!
//! What is chosen, what the lists hold and what to say are
//! [`phosphor_app::audio_track::devices`]'s; this opens and closes the
//! streams. Both switches happen here, on the UI thread, never on the
//! audio thread: the new stream is opened beside the old one and handed
//! over, so the engine — every track, every armed track's state, the
//! playhead — carries on as it was.
//!
//! * The input: the new stream's ring goes to the engine down the same
//!   handoff the first one did, and the engine sends the old one back to
//!   be dropped here.
//! * The output: the old stream stops and the new one starts driving the
//!   same engine. Only at the rate the engine was built at — the synths,
//!   the plugins and the recordings are all made at it — so an output at
//!   another rate is kept for the next start and said so.

use std::sync::Arc;

use super::*;

use phosphor_app::audio_track::devices::{self, input_mismatch, output_plan, DevicePicker, OutputPlan, Side};
use phosphor_app::audio_track::setup::{nudge_for, OpenInput, NUDGE_BY_INPUT_KEY, NUDGE_KEY};
use phosphor_core::devices::AudioDevices;

impl App {
    /// `i` or `O` on the card: the device list for `side`, the cursor on
    /// the device in use.
    pub(crate) fn open_device_picker(&mut self, side: Side) {
        let list = self.devices.list();
        let chosen = self.nav.audio_setup.chosen.of(side).map(str::to_string);
        self.nav.audio_setup.picker = Some(DevicePicker::new(side, &list, chosen.as_deref()));
    }

    /// A key while a device list is up: j/k walk it, Enter chooses, Esc
    /// puts it away with nothing changed. It takes every key.
    pub(crate) fn device_picker_key(&mut self, code: KeyCode) {
        let Some(picker) = self.nav.audio_setup.picker.as_mut() else { return };
        match code {
            KeyCode::Esc | KeyCode::Char('q') => self.nav.audio_setup.picker = None,
            KeyCode::Char('j') | KeyCode::Down => picker.step(true),
            KeyCode::Char('k') | KeyCode::Up => picker.step(false),
            KeyCode::Enter => {
                let (side, on_choice) = (picker.side, picker.cursor == picker.chosen);
                let Some(row) = picker.current().cloned() else { return };
                if !row.present {
                    let name = row.name.unwrap_or_default();
                    return self.flash(devices::fit(&name, " is not plugged in \u{b7} plug it in, then pick it"));
                }
                // The choice in force, open and nothing said about it: as
                // it was. One waiting for a restart, or refused, is tried.
                let setup = &mut self.nav.audio_setup;
                setup.picker = None;
                let open = match side {
                    Side::Input => setup.input.is_some(),
                    Side::Output => setup.output.is_some(),
                };
                let in_use = on_choice && open && setup.device_note(side, usize::MAX).is_none();
                if in_use {
                    return self.flash(format!("{} unchanged", side.word()));
                }
                match side {
                    Side::Input => self.choose_input(row.name),
                    Side::Output => self.choose_output(row.name),
                }
            }
            _ => {}
        }
    }

    /// The input `choice` — a device's name, or `None` for the system
    /// default — chosen: switched to now, or, at another rate than the
    /// engine, the fix said and offered.
    pub(crate) fn choose_input(&mut self, choice: Option<String>) {
        if self.engine.transport.is_recording() {
            return self.flash("stop recording first \u{b7} the input can't change mid-take");
        }
        let list = self.devices.list();
        let rate = self.nav.audio_setup.sample_rate;
        if let Some(mismatch) = input_mismatch(&list, choice.as_deref(), rate) {
            if mismatch.both {
                self.pending_both = Some(mismatch.name);
                self.nav.confirm_modal.show(ConfirmKind::BothOnDevice, &mismatch.words);
            } else {
                self.flash(mismatch.words);
            }
            return;
        }
        let name = Side::Input.device(&list, choice.as_deref()).map_or_else(|| "the system default".into(), |d| d.name.clone());
        if self.input_handoff.is_none() {
            // Nothing to try it on this run: kept, and tried at the next.
            self.nav.audio_setup.chosen.set(Side::Input, choice.as_deref());
            return self.flash(self.kept_for_later(&name));
        }
        // Kept only once it has opened: a device that will not open is
        // not one to come back to every launch.
        match self.open_input_device(choice.as_deref()) {
            Ok(()) => {
                self.nav.audio_setup.chosen.set(Side::Input, choice.as_deref());
                let channels = self.nav.audio_setup.input_channels();
                self.flash(devices::fit(&name, &format!(" \u{b7} {channels} in \u{b7} listening")));
                if let Some(reason) = self.guard_monitoring() {
                    self.flash(reason);
                }
            }
            Err(reason) => self.flash(reason),
        }
    }

    /// Open the input called `name` — the system default for `None` — and
    /// hand it to the engine in place of the one it has, if it has one.
    /// The old stream stops here; its ring comes back from the engine to
    /// be dropped off the audio thread. An input that will not open leaves
    /// the one there was running, and the answer is why in words.
    pub(crate) fn open_input_device(&mut self, name: Option<&str>) -> Result<(), String> {
        let Some(handoff) = self.input_handoff.as_ref() else { return Err("no sound this run".into()) };
        // One handover at a time: a ring not yet taken would otherwise be
        // passed by the one after it, and the card would name a device the
        // engine is not listening to.
        if handoff.is_full() {
            return Err("the input is still changing \u{b7} try again".into());
        }
        let (input, receiver, status) = self.devices.open_input(self.nav.audio_setup.sample_rate, name)?;
        if handoff.try_send(receiver).is_err() {
            return Err("the input is still changing \u{b7} try again".into());
        }
        crate::debug_log::log("AUDIO", &format!("input: {}, {} channel(s)", input.device.name, input.device.channels));
        // This input's own latency nudge: one measured on another device
        // is wrong here.
        let (ms, keep) = nudge_for(
            phosphor_app::config::read(NUDGE_BY_INPUT_KEY).as_ref(),
            phosphor_app::config::read(NUDGE_KEY).as_ref(),
            &input.device.name,
        );
        if let Some(map) = keep {
            phosphor_app::config::write(NUDGE_BY_INPUT_KEY, map);
        }
        self.nav.audio_setup.nudge_ms = ms;
        self.nav.audio_setup.input = Some(OpenInput { name: input.device.name.clone(), channels: input.device.channels, status });
        self.nav.audio_setup.no_input = None;
        self.audio_input = Some(input);
        Ok(())
    }

    /// The output `choice` chosen: switched to now when it runs at the
    /// engine's rate, else kept for the next start. Refused while a take
    /// records: the switch is a gap in what is heard, and in the take.
    pub(crate) fn choose_output(&mut self, choice: Option<String>) {
        let list = self.devices.list();
        let name = Side::Output.device(&list, choice.as_deref()).map_or_else(|| "the system default".into(), |d| d.name.clone());
        if self.engine.transport.is_recording() {
            return self.flash("stop recording first \u{b7} the output can't change mid-take");
        }
        let rate = self.nav.audio_setup.sample_rate;
        if let OutputPlan::NextStart(words) = output_plan(&list, choice.as_deref(), rate) {
            self.nav.audio_setup.chosen.set(Side::Output, choice.as_deref());
            return self.flash(words);
        }
        // Only a device that is running hands over live: with none, the
        // silent clock keeps time and would keep it over the new one too.
        let running = self.sound.expected() && self._audio_backend.is_some();
        let Some(drive) = self.drive.clone().filter(|_| running) else {
            self.nav.audio_setup.chosen.set(Side::Output, choice.as_deref());
            return self.flash(self.kept_for_later(&name));
        };
        match self.switch_output(&drive, choice.as_deref()) {
            Ok(()) => {
                self.nav.audio_setup.chosen.set(Side::Output, choice.as_deref());
                let shown = self.nav.audio_setup.output.clone().unwrap_or(name);
                self.flash(self.nav.audio_setup.switched_words(&shown));
                if let Some(reason) = self.guard_monitoring() {
                    self.flash(reason);
                }
            }
            Err(words) => self.flash(words),
        }
    }

    /// The output stream moved to the device called `name`, driving the
    /// same engine. The new one is opened first, and only once it is known
    /// to run at the engine's rate and fit its buffers is the old one
    /// stopped; a new one that will not start gives way to the old device
    /// again. The engine waits through the few milliseconds between — the
    /// playhead stands still rather than skipping.
    fn switch_output(&mut self, drive: &Arc<EngineDrive>, name: Option<&str>) -> Result<(), String> {
        let rate = self.nav.audio_setup.sample_rate;
        let shown = name.unwrap_or("the system default");
        let wide = self.nav.audio_setup.cue.route() == phosphor_core::cue::CueRoute::Outs34;
        // A device that will not open wide for the cue opens as it is; the
        // outputs it came with say what became of the cue (`switched_words`).
        let (opened, _) = phosphor_core::cpal_backend::wide_or_as_is(wide, |w| CpalBackend::open(self.request, w, name));
        let mut fresh = opened.map_err(|e| devices::fit(&format!("{e}"), " \u{b7} the output is as it was"))?;
        if fresh.sample_rate() != rate {
            self.nav.audio_setup.chosen.set(Side::Output, name);
            return Err(devices::next_start_words(shown, fresh.sample_rate()));
        }
        // The engine's buffers were made for the device it started on; a
        // device that may hand it longer blocks would make it grow them on
        // the audio thread.
        if fresh.max_buffer_frames() as usize > self.max_buffer_frames {
            self.nav.audio_setup.chosen.set(Side::Output, name);
            return Err(devices::fit(shown, " needs bigger buffers \u{b7} used when Phosphor restarts"));
        }
        let previous = self.nav.audio_setup.output.clone();
        // Stopped before the new one starts: two streams driving one
        // engine would each move the playhead.
        self._audio_backend = None;
        if start_stream(&mut fresh, drive, &self.nav.audio_setup.cue) {
            let setup = &mut self.nav.audio_setup;
            setup.output = Some(fresh.device_name());
            setup.outputs = fresh.channels();
            setup.most_outputs = fresh.most_outputs();
            self._audio_backend = Some(fresh);
            return Ok(());
        }
        drop(fresh);
        // Back to the device it was on, by name, at the engine's rate.
        let back = CpalBackend::open(self.request, wide, previous.as_deref()).ok().filter(|b| b.sample_rate() == rate);
        if let Some(mut back) = back {
            if start_stream(&mut back, drive, &self.nav.audio_setup.cue) {
                self._audio_backend = Some(back);
                return Err(devices::fit(shown, " would not start \u{b7} the output is as it was"));
            }
        }
        Err(devices::fit(shown, " would not start \u{b7} no sound \u{b7} Space+G"))
    }

    /// What is said of a device chosen when nothing can be switched now:
    /// with no sound this run (`--no-audio`), or with no device running.
    fn kept_for_later(&self, name: &str) -> String {
        let when = if self.sound.expected() { " chosen \u{b7} start Phosphor again to use it" } else { " chosen \u{b7} no sound this run" };
        devices::fit(name, when)
    }

    /// Yes to using the input's device for both: it is chosen for the
    /// input and the output, and — being at another rate than the engine
    /// was built at — both are opened on it when Phosphor starts again,
    /// the engine at its rate. Nothing changes this run, so nothing the
    /// player is doing is interrupted.
    pub(crate) fn accept_both_on_device(&mut self) {
        let Some(name) = self.pending_both.take() else { return };
        let chosen = &mut self.nav.audio_setup.chosen;
        chosen.set(Side::Input, Some(&name));
        chosen.set(Side::Output, Some(&name));
        self.flash(devices::fit(&name, " for both \u{b7} start Phosphor again to use it"));
    }

    /// No to it: the input stays as it was, and the fix outside Phosphor
    /// is said.
    pub(crate) fn decline_both_on_device(&mut self) {
        self.pending_both = None;
        self.flash(format!("input kept \u{b7} {}", devices::outside_fix()));
    }
}

/// Start `backend` driving the engine through `drive`, its cue beside it.
/// Whether it started: one that would not is no device at all.
pub(super) fn start_stream(backend: &mut CpalBackend, drive: &Arc<EngineDrive>, cue: &Arc<phosphor_core::cue::CueOut>) -> bool {
    let drive = Arc::clone(drive);
    backend
        .start(Arc::clone(cue), move |data: &mut [f32], cue: &mut [f32], heard_in| {
            drive.device_block_cued(data, cue, heard_in);
        })
        .inspect_err(|e| tracing::warn!("Failed to start audio stream: {e}"))
        .is_ok()
}

/// The device to open for `side` at launch: the one this computer chose
/// if it is plugged in, else the system default (`None`) with the choice
/// kept and marked missing. The devices are listed only when there is a
/// choice to look for.
pub(super) fn resolve_saved(chosen: &mut phosphor_app::audio_track::devices::Chosen, side: Side, devices: &dyn AudioDevices) -> Option<String> {
    chosen.of(side)?;
    chosen.resolve(side, &devices.list())
}
