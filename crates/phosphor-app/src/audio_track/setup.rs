//! What the application knows about the audio interface: which devices are
//! in use, whether there is an input and why not, how late recordings
//! arrive, and the player's own correction to that. What the audio setup
//! card (Space G) shows, and what a recording is placed by.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use phosphor_core::audio_input::{InputChoice, InputStatus};
use phosphor_core::cue::{CueOut, CueRoute};

use super::devices::{Chosen, DevicePicker, Side};

/// The config key the latency nudge is kept under: it belongs to this
/// machine and its interface, not to any song.
pub const NUDGE_KEY: &str = "latency_nudge_ms";

/// Where each input device's own nudge is kept, by the device's name: a
/// correction measured on one interface is wrong on another.
pub const NUDGE_BY_INPUT_KEY: &str = "latency_nudge_by_input";

/// The nudge for the input called `name`, from what `config.json` holds
/// under [`NUDGE_BY_INPUT_KEY`] (`by_input`) and [`NUDGE_KEY`] (`single`,
/// from before nudges were per input). An input with its own is given it;
/// with no per-input nudges kept yet, the single one becomes the first
/// input's — the one it was measured on — and the map to keep comes back
/// with it; any other input starts at none.
#[must_use]
pub fn nudge_for(by_input: Option<&serde_json::Value>, single: Option<&serde_json::Value>, name: &str) -> (i32, Option<serde_json::Value>) {
    let as_ms = |v: &serde_json::Value| v.as_i64().map_or(0, |ms| ms.clamp(-i64::from(NUDGE_RANGE_MS), i64::from(NUDGE_RANGE_MS)) as i32);
    match by_input.and_then(serde_json::Value::as_object) {
        Some(map) => (map.get(name).map_or(0, as_ms), None),
        None => {
            let ms = single.map_or(0, as_ms);
            (ms, (ms != 0).then(|| with_nudge(None, name, ms)))
        }
    }
}

/// `by_input` with the input called `name` nudged `ms`.
#[must_use]
pub fn with_nudge(by_input: Option<serde_json::Value>, name: &str, ms: i32) -> serde_json::Value {
    let mut map = by_input.and_then(|v| v.as_object().cloned()).unwrap_or_default();
    map.insert(name.to_string(), serde_json::Value::from(ms));
    serde_json::Value::Object(map)
}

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
    /// How late the mix is heard because of its plugins and pitch shifters,
    /// in frames — the delay compensation's total. A player keeping time with that sound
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
    /// Where the playground's cue goes, shared with the device callback.
    /// See [`phosphor_core::cue`].
    pub cue: Arc<CueOut>,
    /// The outputs the device was opened with, and the most it offers:
    /// what says whether the cue can go to outputs 3/4.
    pub outputs: u16,
    pub most_outputs: u16,
    /// The devices chosen on the card, and whether they are here.
    pub chosen: Chosen,
    /// The card's device list, while it is up.
    pub picker: Option<DevicePicker>,
    /// The card's row under its cursor, an index into [`CardRow::ALL`].
    pub row: usize,
    /// The computer's own sound, as an input. See [`super::computer`].
    pub computer: super::computer::ComputerSetup,
}

/// The card's rows the cursor stops on, top to bottom; Enter does each
/// one's job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardRow {
    /// Enter: the input's device list.
    Input,
    /// Enter: the output's device list.
    Output,
    /// h/l move the nudge, wherever the cursor is.
    Latency,
    /// Enter: the test tone on or off.
    Tone,
    /// Enter: the cue's next route.
    Cue,
    /// Enter: a plugin scan.
    Plugins,
    /// What recording the computer's sound is doing; on a Mac, Enter opens
    /// the system's Screen Recording setting.
    Computer,
}

impl CardRow {
    pub const ALL: [Self; 7] =
        [Self::Input, Self::Output, Self::Latency, Self::Tone, Self::Cue, Self::Computer, Self::Plugins];
}

/// The config key the cue's route is kept under: like the nudge, it
/// belongs to this machine and its interface, not to a song.
pub const CUE_KEY: &str = "cue_output";

/// The key [`AudioSetup::clip_holds`] keeps the interface's own clip under.
pub const INTERFACE: usize = usize::MAX;

/// How long a clip stays lit after the last one.
pub const CLIP_HOLD: std::time::Duration = std::time::Duration::from_secs(2);

/// The short word for each input choice, three characters, in the order
/// of [`InputChoice::to_u8`].
const INPUT_LABELS: [&str; InputChoice::ALL.len()] =
    ["in1", "in2", "1+2", "in3", "in4", "3+4", "in5", "in6", "5+6", "in7", "in8", "7+8"];

/// The short word for an input choice, three characters, as a track's
/// header and the setup card write it.
#[must_use]
pub fn input_label(choice: InputChoice) -> &'static str {
    if choice.is_computer() {
        return super::computer::LABEL;
    }
    INPUT_LABELS[usize::from(choice.to_u8())]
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
        self.latency_of(self.input.as_ref().map(|input| &*input.status), self.nudge_ms)
    }

    /// How late a recording of the computer's own sound arrives, the same
    /// way: the capture's measured lateness and the plugins' delay the
    /// player heard the song through. No nudge — the nudge corrects the
    /// interface's round trip by ear, and the capture is stamped by the
    /// system's own clock.
    #[must_use]
    pub fn computer_latency_frames(&self) -> Option<u64> {
        self.latency_of(self.computer.status(), 0)
    }

    /// Both, for the writer: each take is placed by its own source's.
    #[must_use]
    pub fn lags(&self) -> super::recorder::Lags {
        super::recorder::Lags { interface: self.latency_frames(), computer: self.computer_latency_frames() }
    }

    /// The lateness of a source reporting into `status` — or of none, when
    /// it is not open — moved by `nudge_ms`.
    fn latency_of(&self, status: Option<&InputStatus>, nudge_ms: i32) -> Option<u64> {
        let measured = match status {
            Some(status) => Some(status.round_trip.load(Ordering::Relaxed)).filter(|&f| f > 0)?,
            None => 0,
        };
        let nudge = i64::from(nudge_ms) * i64::from(self.sample_rate) / 1000;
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
    /// 1+2 on a one-channel input, in3 on a two-channel one. A song keeps
    /// its choice — it was made on another interface, and opens on that
    /// one again — and the screen says what is missing here.
    #[must_use]
    pub fn missing_input(&self, choice: InputChoice) -> Option<String> {
        // The computer is not one of the interface's inputs: what may be
        // wrong with it is its own (`ComputerSetup::trouble_for`).
        if choice.is_computer() {
            return None;
        }
        let input = self.input.as_ref()?;
        (input.channels < choice.needs()).then(|| {
            format!("this input has {} channel{}", input.channels, if input.channels == 1 { "" } else { "s" })
        })
    }

    /// The card's row under its cursor.
    #[must_use]
    pub fn card_row(&self) -> CardRow {
        CardRow::ALL[self.row.min(CardRow::ALL.len() - 1)]
    }

    /// The cursor one row down, or up; it stops at either end.
    pub fn step_row(&mut self, down: bool) {
        let last = CardRow::ALL.len() - 1;
        self.row = if down { (self.row + 1).min(last) } else { self.row.min(last).saturating_sub(1) };
    }

    /// What is said when the output has just moved to `name`: that it
    /// plays, or — the cue set for outputs 3/4 and the new device opened
    /// with fewer — that the cue has nowhere to go now, and the way on.
    #[must_use]
    pub fn switched_words(&self, name: &str) -> String {
        let rest = if self.cue.route() == CueRoute::Outs34 && self.outputs < 4 {
            format!(" \u{b7} {} outputs, no cue \u{b7} o for split", self.outputs)
        } else {
            " \u{b7} playing through it".to_string()
        };
        super::devices::fit(name, &rest)
    }

    /// The inputs a track can choose between: the open input's, or the
    /// first two while none is open.
    #[must_use]
    pub fn input_channels(&self) -> u16 {
        self.input.as_ref().map_or(2, |input| input.channels)
    }

    /// What the card says under `side`'s row about the choice made for it,
    /// if anything, in `width` columns, and whether it is trouble (red): a
    /// chosen device not plugged in, or one that waits for the next start.
    #[must_use]
    pub fn device_note(&self, side: Side, width: usize) -> Option<(String, bool)> {
        use super::devices::fit_to;
        let chosen = self.chosen.of(side)?;
        if self.chosen.missing(side) {
            // Not plugged in, or would not open: either way it is not
            // what is heard, and the default is.
            return Some((fit_to(chosen, " unavailable \u{b7} system default", width), true));
        }
        let open = match side {
            Side::Input => self.input.as_ref().map(|i| i.name.as_str()),
            Side::Output => self.output.as_deref(),
        };
        // Open on another device: the choice waits for the restart that
        // opens it at its own rate. An input not open at all says why on
        // its own row.
        open.is_some_and(|open| open != chosen)
            .then(|| (fit_to(chosen, " chosen \u{b7} used after a restart", width), false))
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

    /// The cue's next route round — off, outputs 3/4, split — set at once
    /// for the device callback. Answers it, for the caller to remember
    /// under [`CUE_KEY`] and say in [`AudioSetup::cue_words`].
    pub fn step_cue(&mut self) -> CueRoute {
        let route = self.cue.route().next();
        self.cue.set_route(route);
        route
    }

    /// What the cue's route means on this device, in a line for the card
    /// and the flash that changed it — short enough for the card's row in
    /// a 60-column terminal.
    #[must_use]
    pub fn cue_words(&self) -> String {
        match self.cue.route() {
            CueRoute::Off => "off \u{b7} the playground's cue goes nowhere".into(),
            _ if self.output.is_none() => format!("{} \u{b7} no audio device to send it to", self.cue.route().label()),
            CueRoute::Outs34 if self.outputs >= 4 => "outputs 3/4 \u{b7} the main stays on 1/2".into(),
            CueRoute::Outs34 if self.most_outputs >= 4 => "outputs 3/4 \u{b7} start Phosphor again to open them".into(),
            CueRoute::Outs34 => format!("outputs 3/4 \u{b7} only {} outputs here \u{b7} o for split", self.most_outputs.max(self.outputs)),
            CueRoute::Split if self.outputs > 2 => "split \u{b7} off on 4 outputs \u{b7} o for outputs 3/4".into(),
            CueRoute::Split => "split \u{b7} left ear cue, right ear main (mono)".into(),
        }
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

    /// Every way the cue can be set reads whole on the card's row in a
    /// 60-column terminal, and says what to do on a device that cannot
    /// carry it.
    #[test]
    fn the_cue_says_where_it_goes_in_a_row_that_fits() {
        let mut setup = AudioSetup { output: Some("Speakers".into()), outputs: 2, most_outputs: 2, ..AudioSetup::default() };
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen.push(setup.cue_words());
            setup.step_cue();
        }
        setup.output = None;
        setup.step_cue();
        seen.push(setup.cue_words());
        (setup.outputs, setup.most_outputs, setup.output) = (2, 4, Some("Interface".into()));
        seen.push(setup.cue_words());
        setup.outputs = 4;
        seen.push(setup.cue_words());
        setup.step_cue();
        seen.push(setup.cue_words());
        assert!(seen[6].contains("o for outputs 3/4"), "split on four outputs was offered: {}", seen[6]);
        for words in &seen {
            assert!(words.chars().count() <= 47, "{words}");
        }
        assert!(seen[1].contains("o for split"), "{}", seen[1]);
        assert!(seen[3].contains("no audio device"), "{}", seen[3]);
        assert!(seen[4].contains("start Phosphor again"), "{}", seen[4]);
        assert!(seen[5].contains("main stays on 1/2"), "{}", seen[5]);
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

    /// Past two inputs: the labels, what a narrower interface is missing,
    /// and how many inputs a track may choose from.
    #[test]
    fn a_four_input_interface_has_in3_in4_and_their_pair() {
        let labels: Vec<&str> = InputChoice::ALL.iter().map(|&c| input_label(c)).collect();
        assert_eq!(&labels[..6], ["in1", "in2", "1+2", "in3", "in4", "3+4"]);
        assert!(labels.iter().all(|l| l.chars().count() == 3), "{labels:?}");
        let mut setup = with_input("UMC404HD 192k", "UMC404HD 192k");
        assert_eq!(setup.input_channels(), 1);
        setup.input.as_mut().unwrap().channels = 4;
        assert!(setup.missing_input(InputChoice::from_u8(5)).is_none(), "3+4 refused on four inputs");
        setup.input.as_mut().unwrap().channels = 2;
        assert_eq!(setup.missing_input(InputChoice::from_u8(3)).as_deref(), Some("this input has 2 channels"));
        assert_eq!(AudioSetup::default().input_channels(), 2, "no input open offers in1, in2 and 1+2");
    }

    /// A chosen device not plugged in is said in red under its row; an
    /// output chosen for the next start is said plainly; the system
    /// default says nothing.
    #[test]
    fn the_card_says_what_became_of_a_choice() {
        // The room under a row of the card in a 60-column terminal.
        const ROOM: usize = 47;
        let mut setup = with_input("MacBook Pro Microphone", "MacBook Pro Speakers");
        assert_eq!(setup.device_note(Side::Input, ROOM), None);
        setup.chosen.input = Some("UMC404HD 192k".into());
        setup.chosen.input_missing = true;
        let (words, red) = setup.device_note(Side::Input, ROOM).unwrap();
        assert!(red && words == "UMC404HD 192k unavailable \u{b7} system default", "{words}");
        setup.chosen.output = Some("UMC404HD 192k".into());
        let (words, red) = setup.device_note(Side::Output, ROOM).unwrap();
        assert!(!red && words == "UMC404HD 192k chosen \u{b7} used after a restart", "{words}");
        assert!(words.chars().count() <= ROOM);
        setup.output = Some("UMC404HD 192k".into());
        assert_eq!(setup.device_note(Side::Output, ROOM), None, "an output in use was said to wait");
        // Both chosen for the next start: the input open on the laptop's
        // mic says so too.
        setup.chosen.input_missing = false;
        assert!(setup.device_note(Side::Input, ROOM).is_some_and(|(w, red)| !red && w.contains("restart")));
        setup.input = None;
        assert_eq!(setup.device_note(Side::Input, ROOM), None, "an input not open says why on its own row");
    }

    /// An output switched live with the cue set for outputs 3/4: a device
    /// with four keeps it, one with two says the cue has gone and the way on.
    #[test]
    fn a_live_switch_says_when_the_cue_has_nowhere_to_go() {
        let mut setup = AudioSetup { outputs: 4, ..AudioSetup::default() };
        assert!(setup.switched_words("UMC404HD 192k").ends_with("playing through it"));
        setup.cue.set_route(CueRoute::Outs34);
        assert!(setup.switched_words("UMC404HD 192k").ends_with("playing through it"));
        setup.outputs = 2;
        let words = setup.switched_words("MacBook Pro Speakers");
        assert_eq!(words, "MacBook Pro Speakers \u{b7} 2 outputs, no cue \u{b7} o for split");
        assert!(words.chars().count() <= super::super::devices::MESSAGE_WIDTH);
    }

    /// Each input keeps its own nudge; the single nudge from before goes
    /// to the first input opened, and no other.
    #[test]
    fn the_nudge_belongs_to_its_input() {
        use serde_json::json;
        let old = json!(7);
        let (ms, keep) = nudge_for(None, Some(&old), "MacBook Pro Microphone");
        assert_eq!(ms, 7);
        let map = keep.expect("the old nudge was not given to the input it was measured on");
        assert_eq!(nudge_for(Some(&map), Some(&old), "UMC404HD 192k").0, 0, "the old nudge carried over to another input");
        assert_eq!(nudge_for(Some(&map), Some(&old), "MacBook Pro Microphone"), (7, None));
        let map = with_nudge(Some(map), "UMC404HD 192k", -3);
        assert_eq!(nudge_for(Some(&map), None, "UMC404HD 192k").0, -3);
        assert_eq!(nudge_for(Some(&map), None, "MacBook Pro Microphone").0, 7);
        assert_eq!(nudge_for(None, None, "anything"), (0, None));
    }

    /// The card's cursor walks its rows and stops at the ends.
    #[test]
    fn the_card_cursor_stops_at_its_ends() {
        let mut setup = AudioSetup::default();
        assert_eq!(setup.card_row(), CardRow::Input);
        setup.step_row(false);
        assert_eq!(setup.card_row(), CardRow::Input);
        setup.step_row(true);
        assert_eq!(setup.card_row(), CardRow::Output);
        for _ in 0..10 {
            setup.step_row(true);
        }
        assert_eq!(setup.card_row(), CardRow::Plugins);
    }

    /// A take of the computer is placed by the capture's own measure and
    /// the plugins' delay, never by the interface's round trip or its
    /// nudge; with no capture running there is nothing to wait for.
    #[test]
    fn the_computer_is_placed_by_its_own_lateness() {
        use super::super::computer::OpenComputer;
        let mut setup = with_input("in", "out");
        setup.input.as_ref().unwrap().status.round_trip.store(480, Ordering::Relaxed);
        setup.nudge_ms = 10;
        setup.plugin_delay = 64;
        assert_eq!(setup.computer_latency_frames(), Some(64), "no capture still has the plugins' delay");
        let (_, _, status) = phosphor_core::computer_audio::computer_ring(48_000);
        setup.computer.open = Some(OpenComputer { target: phosphor_core::computer_audio::Target::Everything, status });
        assert_eq!(setup.computer_latency_frames(), None, "a capture not measured yet passed for a measured one");
        setup.computer.status().unwrap().round_trip.store(3_000, Ordering::Relaxed);
        let lags = setup.lags();
        assert_eq!(lags.computer, Some(3_064));
        assert_eq!(lags.interface, Some(480 + 64 + 480));
        assert_eq!(input_label(InputChoice::Computer), "sys");
        assert!(setup.missing_input(InputChoice::Computer).is_none());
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
