//! What the application knows about the audio interface: which devices are
//! in use, whether there is an input and why not, how late recordings
//! arrive, and the player's own correction to that. What the audio setup
//! card (Space G) shows, and what a recording is placed by.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use phosphor_core::audio_input::InputStatus;

/// The config key the latency nudge is kept under: it belongs to this
/// machine and its interface, not to any song.
pub const NUDGE_KEY: &str = "latency_nudge_ms";

/// How far the nudge goes either way, in milliseconds.
pub const NUDGE_RANGE_MS: i32 = 100;

/// The input, once it has been opened.
#[derive(Debug, Clone)]
pub struct OpenInput {
    pub name: String,
    pub channels: u16,
    pub status: Arc<InputStatus>,
}

/// The interface, as the application sees it.
#[derive(Debug, Clone, Default)]
pub struct AudioSetup {
    /// The output device's name; `None` with no audio at all.
    pub output: Option<String>,
    /// The rate everything runs at.
    pub sample_rate: u32,
    /// The input, when it is open.
    pub input: Option<OpenInput>,
    /// Why there is no input, in words — set when opening one failed, or
    /// when there is no audio to open one beside.
    pub no_input: Option<String>,
    /// The player's correction to the measured latency, in milliseconds:
    /// positive moves recordings earlier.
    pub nudge_ms: i32,
    /// How late the mix is heard because of its plugins, in frames — the
    /// delay compensation's total. A player keeping time with that sound
    /// records this much later too, so recordings are placed by it as well.
    pub plugin_delay: usize,
    /// Whether the card's test tone is sounding.
    pub test_tone: bool,
    /// Whether the card (Space G) is on the screen.
    pub open: bool,
    /// Inputs that touched full scale, and until when the screen keeps
    /// saying so: by track mixer id, and [`INTERFACE`] for the interface's
    /// own meters. A clip is over in a sample; the warning has to outlast
    /// it long enough to be read.
    pub clip_holds: std::collections::HashMap<usize, std::time::Instant>,
}

/// The key [`AudioSetup::clip_holds`] keeps the interface's own clip under.
pub const INTERFACE: usize = usize::MAX;

/// How long a clip stays lit after the last one.
pub const CLIP_HOLD: std::time::Duration = std::time::Duration::from_secs(2);

/// The short word for an input choice, three characters, as a track's
/// header and the setup card write it.
#[must_use]
pub fn input_label(choice: phosphor_core::audio_input::InputChoice) -> &'static str {
    use phosphor_core::audio_input::InputChoice;
    match choice {
        InputChoice::One => "in1",
        InputChoice::Two => "in2",
        InputChoice::Stereo => "1+2",
    }
}

impl AudioSetup {
    /// The setup with no audio device at all, and why in words.
    #[must_use]
    pub fn silent(sample_rate: u32, why: &str) -> Self {
        Self { sample_rate, no_input: Some(why.into()), ..Self::default() }
    }

    /// How late a recording arrives, in frames: the measured round trip,
    /// the plugins' delay the player heard the song through, and the nudge,
    /// never below zero — `None` while the input is open
    /// and has not been measured yet. With no input there is nothing to
    /// measure, and the nudge alone places the silence recorded.
    #[must_use]
    pub fn latency_frames(&self) -> Option<u64> {
        let measured = match self.input.as_ref() {
            Some(input) => Some(input.status.round_trip.load(Ordering::Relaxed)).filter(|&f| f > 0)?,
            None => 0,
        };
        let nudge = i64::from(self.nudge_ms) * i64::from(self.sample_rate) / 1000;
        Some((i64::from(measured) + self.plugin_delay as i64 + nudge).max(0) as u64)
    }

    /// [`AudioSetup::plugin_delay`] in milliseconds.
    #[must_use]
    pub fn plugin_delay_ms(&self) -> f32 {
        self.plugin_delay as f32 * 1000.0 / self.sample_rate.max(1) as f32
    }

    /// The measured round trip alone, in milliseconds — `None` until there
    /// is one.
    #[must_use]
    pub fn measured_ms(&self) -> Option<f32> {
        let frames = self.input.as_ref()?.status.round_trip.load(Ordering::Relaxed);
        (frames > 0).then(|| frames as f32 * 1000.0 / self.sample_rate.max(1) as f32)
    }

    /// Why `choice` records silence on the open input, if it does: in2 and
    /// 1+2 on a one-channel input. A song keeps its choice — it was made
    /// on another interface, and opens on that one again — and the screen
    /// says what is missing here.
    #[must_use]
    pub fn missing_input(&self, choice: phosphor_core::audio_input::InputChoice) -> Option<String> {
        let input = self.input.as_ref()?;
        let needs = if choice == phosphor_core::audio_input::InputChoice::One { 1 } else { 2 };
        (input.channels < needs).then(|| {
            format!("this input has {} channel{}", input.channels, if input.channels == 1 { "" } else { "s" })
        })
    }

    /// Whether the input under `key` clipped recently enough to show it.
    #[must_use]
    pub fn clipped(&self, key: usize) -> bool {
        self.clip_holds.get(&key).is_some_and(|until| std::time::Instant::now() < *until)
    }

    /// Note a clip on the input under `key`, to be shown from now on for
    /// [`CLIP_HOLD`].
    pub fn hold_clip(&mut self, key: usize) {
        self.clip_holds.insert(key, std::time::Instant::now() + CLIP_HOLD);
    }

    /// Move the nudge by `steps` milliseconds, inside its range. Answers
    /// the new value.
    pub fn step_nudge(&mut self, steps: i32) -> i32 {
        self.nudge_ms = (self.nudge_ms + steps).clamp(-NUDGE_RANGE_MS, NUDGE_RANGE_MS);
        self.nudge_ms
    }

    /// Why a new audio track should not monitor by default, if it should
    /// not: a computer's own microphone hears its own speakers, and an
    /// armed track that played what it heard would howl.
    #[must_use]
    pub fn feedback_risk(&self) -> Option<&'static str> {
        let input = self.input.as_ref()?.name.to_lowercase();
        let output = self.output.as_deref()?.to_lowercase();
        let built_in = |name: &str| ["built-in", "internal", "macbook", "imac"].iter().any(|w| name.contains(w));
        (built_in(&input) && built_in(&output) && output.contains("speaker"))
            .then_some("monitoring off \u{b7} the built-in mic would hear the speakers \u{b7} use headphones, then i turns it on")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_input(input: &str, output: &str) -> AudioSetup {
        let (_, _, status) = phosphor_core::audio_input::input_ring(48_000);
        AudioSetup {
            output: Some(output.into()),
            sample_rate: 48_000,
            input: Some(OpenInput { name: input.into(), channels: 1, status }),
            ..AudioSetup::default()
        }
    }

    #[test]
    fn a_laptops_own_mic_and_speakers_do_not_monitor() {
        assert!(with_input("MacBook Pro Microphone", "MacBook Pro Speakers").feedback_risk().is_some());
        assert!(with_input("MacBook Pro Microphone", "MacBook Pro Headphones").feedback_risk().is_none());
        assert!(with_input("Scarlett 2i2 USB", "MacBook Pro Speakers").feedback_risk().is_none());
        assert!(with_input("Scarlett 2i2 USB", "Scarlett 2i2 USB").feedback_risk().is_none());
    }

    #[test]
    fn a_one_channel_input_has_no_second_input() {
        use phosphor_core::audio_input::InputChoice;
        let setup = with_input("MacBook Pro Microphone", "MacBook Pro Speakers");
        assert!(setup.missing_input(InputChoice::One).is_none());
        assert_eq!(setup.missing_input(InputChoice::Two).as_deref(), Some("this input has 1 channel"));
        assert!(setup.missing_input(InputChoice::Stereo).is_some());
        assert!(AudioSetup::default().missing_input(InputChoice::Stereo).is_none(), "no input judged");
    }

    #[test]
    fn the_nudge_moves_the_latency_and_stays_in_its_range() {
        let mut setup = with_input("in", "out");
        assert_eq!(setup.latency_frames(), None, "an input not measured yet passed for a measured one");
        setup.input.as_ref().unwrap().status.round_trip.store(480, Ordering::Relaxed);
        assert_eq!(setup.latency_frames(), Some(480));
        setup.step_nudge(5);
        assert_eq!(setup.latency_frames(), Some(480 + 240));
        assert_eq!(setup.step_nudge(1_000), NUDGE_RANGE_MS);
        setup.nudge_ms = -NUDGE_RANGE_MS;
        assert_eq!(setup.latency_frames(), Some(0), "a recording placed before it was made");
        assert!((setup.measured_ms().unwrap() - 10.0).abs() < 1e-3);
    }
}
