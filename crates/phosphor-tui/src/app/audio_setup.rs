//! App methods: the audio interface's input — opening it when something
//! first needs it, and the settings the audio setup card changes.

use super::*;

use phosphor_app::audio_track::setup::{OpenInput, NUDGE_KEY};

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
        let Some(handoff) = self.input_handoff.as_ref() else { return false };
        match phosphor_core::cpal_input::CpalInput::open(self.nav.audio_setup.sample_rate) {
            Ok((input, receiver, status)) => {
                let _ = handoff.try_send(receiver);
                crate::debug_log::log(
                    "AUDIO",
                    &format!("input: {}, {} channel(s)", input.device.name, input.device.channels),
                );
                self.nav.audio_setup.input = Some(OpenInput {
                    name: input.device.name.clone(),
                    channels: input.device.channels,
                    status,
                });
                self.nav.audio_setup.no_input = None;
                self.audio_input = Some(input);
                if cfg!(target_os = "macos") {
                    self.flash(format!(
                        "listening to {} \u{b7} macOS asks for microphone access the first time",
                        self.nav.audio_setup.input.as_ref().map_or("", |i| i.name.as_str())
                    ));
                }
                true
            }
            Err(reason) => {
                crate::debug_log::log("AUDIO", &format!("no input: {reason}"));
                self.flash(reason.clone());
                self.nav.audio_setup.no_input = Some(reason);
                false
            }
        }
    }

    /// Move the latency nudge `steps` milliseconds and remember it for this
    /// machine.
    pub(crate) fn step_latency_nudge(&mut self, steps: i32) {
        let ms = self.nav.audio_setup.step_nudge(steps);
        phosphor_app::config::write(NUDGE_KEY, serde_json::Value::from(ms));
        self.flash(format!("latency nudge {ms:+} ms \u{b7} recordings land {}", match ms {
            0 => "where measured".to_string(),
            ms if ms > 0 => format!("{ms} ms earlier"),
            ms => format!("{} ms later", -ms),
        }));
    }

    /// Turn the setup card's test tone on or off.
    pub(crate) fn toggle_test_tone(&mut self) {
        let on = !self.nav.audio_setup.test_tone;
        self.nav.audio_setup.test_tone = on;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetTestTone { on });
        self.flash(if on { "test tone on \u{b7} 440 Hz in both speakers" } else { "test tone off" });
    }
}
