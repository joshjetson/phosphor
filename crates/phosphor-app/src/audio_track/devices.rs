//! Which sound devices this computer listens and plays through: the
//! player's choice on the setup card (Space+G, `i` and `O`), the list it
//! is chosen from, and what to say when a choice cannot be used.
//!
//! A choice belongs to the computer, not the song, so it is kept in
//! `config.json` — by the device's name, the one thing about it that stays
//! the same from one launch to the next. No choice is the system default,
//! which follows whatever the computer is set to. A chosen device that is
//! not plugged in is never forgotten: the system default stands in for it,
//! the card says so in red, and it is used again once it is back.
//!
//! The rule the choice runs into is the rate. The engine is built at the
//! output's rate when Phosphor starts, and an input at any other rate is
//! refused rather than resampled or switched — on a Mac, setting a
//! device's rate sets it for every other application too. So an input at
//! another rate is told in a line how to fix it, and offered the one fix
//! that needs nothing outside Phosphor: the same device for both.

use phosphor_core::devices::{rate_words, rates_apart, DeviceInfo, DeviceList};

use crate::state::elide_right;

/// Where the input's choice is kept in `config.json`.
pub const INPUT_KEY: &str = "audio_input_device";
/// Where the output's choice is kept.
pub const OUTPUT_KEY: &str = "audio_output_device";

/// The widest a message about devices is: the smallest terminal's width.
pub const MESSAGE_WIDTH: usize = 60;

/// Which of the two a choice is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Input,
    Output,
}

impl Side {
    /// Its key in `config.json`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Input => INPUT_KEY,
            Self::Output => OUTPUT_KEY,
        }
    }

    /// The word for it on the card and in messages.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
        }
    }

    /// The channels `device` has this way.
    #[must_use]
    pub const fn channels(self, device: &DeviceInfo) -> u16 {
        match self {
            Self::Input => device.inputs,
            Self::Output => device.outputs,
        }
    }

    /// The rate `device` runs at this way, if it says.
    #[must_use]
    pub const fn rate(self, device: &DeviceInfo) -> Option<u32> {
        match self {
            Self::Input => device.input_rate,
            Self::Output => device.output_rate,
        }
    }

    /// The device the system uses this way when nothing is chosen.
    #[must_use]
    pub fn default_in(self, list: &DeviceList) -> Option<&str> {
        match self {
            Self::Input => list.default_input.as_deref(),
            Self::Output => list.default_output.as_deref(),
        }
    }

    /// The device that `choice` — a name, or `None` for the default —
    /// means on `list`, when it is there and works this way.
    #[must_use]
    pub fn device<'a>(self, list: &'a DeviceList, choice: Option<&str>) -> Option<&'a DeviceInfo> {
        let name = choice.or_else(|| self.default_in(list))?;
        list.named(name).filter(|d| self.channels(d) > 0)
    }
}

/// The player's choices, as kept and as they turned out this run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chosen {
    /// The input chosen, by name; `None` is the system default.
    pub input: Option<String>,
    pub output: Option<String>,
    /// A chosen input that was not plugged in when it was wanted: the
    /// system default stands in, and the card says so in red.
    pub input_missing: bool,
    pub output_missing: bool,
}

impl Chosen {
    /// The choices kept in `config.json`.
    #[must_use]
    pub fn saved() -> Self {
        let read = |side: Side| {
            crate::config::read(side.key()).and_then(|v| v.as_str().map(str::to_string)).filter(|n| !n.is_empty())
        };
        Self { input: read(Side::Input), output: read(Side::Output), ..Self::default() }
    }

    /// The choice for `side`.
    #[must_use]
    pub fn of(&self, side: Side) -> Option<&str> {
        match side {
            Side::Input => self.input.as_deref(),
            Side::Output => self.output.as_deref(),
        }
    }

    /// Whether `side`'s choice is missing this run.
    #[must_use]
    pub const fn missing(&self, side: Side) -> bool {
        match side {
            Side::Input => self.input_missing,
            Side::Output => self.output_missing,
        }
    }

    /// Choose `name` for `side` — `None` for the system default — and keep
    /// it for this computer.
    pub fn set(&mut self, side: Side, name: Option<&str>) {
        let name = name.map(str::to_string);
        crate::config::write(side.key(), name.clone().map_or(serde_json::Value::Null, serde_json::Value::from));
        match side {
            Side::Input => (self.input, self.input_missing) = (name, false),
            Side::Output => (self.output, self.output_missing) = (name, false),
        }
    }

    /// What to open for `side` on `list`: the chosen device, or — for no
    /// choice, or one that is not plugged in — the system default, `None`.
    /// A choice not plugged in is noted as missing and kept as it was.
    pub fn resolve(&mut self, side: Side, list: &DeviceList) -> Option<String> {
        let choice = self.of(side).map(str::to_string);
        let here = choice.as_deref().is_some_and(|name| side.device(list, Some(name)).is_some());
        let missing = choice.is_some() && !here;
        match side {
            Side::Input => self.input_missing = missing,
            Side::Output => self.output_missing = missing,
        }
        choice.filter(|_| here)
    }
}

/// One line of a device list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The device it chooses; `None` for the system default.
    pub name: Option<String>,
    /// What the line says.
    pub text: String,
    /// Plugged in now. A chosen device that is not is listed, red, so it
    /// can be seen and chosen again.
    pub present: bool,
}

/// The device list while it is up: Enter on a line chooses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePicker {
    pub side: Side,
    pub rows: Vec<Row>,
    pub cursor: usize,
    /// The line of the choice in force.
    pub chosen: usize,
}

impl DevicePicker {
    /// The list for `side`: the system default first — naming what it is
    /// now — then every device that works that way, then the choice in
    /// force if it is not plugged in. The cursor starts on the choice.
    #[must_use]
    pub fn new(side: Side, list: &DeviceList, choice: Option<&str>) -> Self {
        let default = side.default_in(list).map_or_else(|| "none found".to_string(), str::to_string);
        let mut rows = vec![Row { name: None, text: format!("system default \u{b7} {default}"), present: true }];
        rows.extend(list.devices.iter().filter(|d| side.channels(d) > 0).map(|d| Row {
            name: Some(d.name.clone()),
            text: row_words(side, d),
            present: true,
        }));
        if let Some(name) = choice.filter(|name| !rows.iter().any(|r| r.name.as_deref() == Some(*name))) {
            rows.push(Row { name: Some(name.to_string()), text: format!("{name} (gone)"), present: false });
        }
        let chosen = rows.iter().position(|r| r.name.as_deref() == choice).unwrap_or(0);
        Self { side, rows, cursor: chosen, chosen }
    }

    /// One line down, or up; it stops at either end.
    pub fn step(&mut self, down: bool) {
        self.cursor = if down { (self.cursor + 1).min(self.rows.len().saturating_sub(1)) } else { self.cursor.saturating_sub(1) };
    }

    /// The line the cursor is on.
    #[must_use]
    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }
}

/// A device's line in the list: its name, its channels this way, and the
/// rate it runs at — `UMC404HD 192k · 4 in · 44.1k`.
#[must_use]
pub fn row_words(side: Side, device: &DeviceInfo) -> String {
    let way = match side {
        Side::Input => "in",
        Side::Output => "out",
    };
    let rate = side.rate(device).map(|r| format!(" \u{b7} {}", rate_words(r))).unwrap_or_default();
    format!("{} \u{b7} {} {way}{rate}", device.name, side.channels(device))
}

/// `name` fitted in front of `rest` in a message no wider than
/// [`MESSAGE_WIDTH`]: the name gives way, the words that say what to do
/// never do.
#[must_use]
pub fn fit(name: &str, rest: &str) -> String {
    fit_to(name, rest, MESSAGE_WIDTH)
}

/// [`fit`] in `width` columns.
#[must_use]
pub fn fit_to(name: &str, rest: &str, width: usize) -> String {
    let room = width.saturating_sub(rest.chars().count()).max(4);
    format!("{}{rest}", elide_right(name, room))
}

/// Why the input `choice` cannot be used beside an engine at `rate`, if
/// it cannot: it runs at another rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// The device, by name.
    pub name: String,
    /// The message, the fix in it, no wider than [`MESSAGE_WIDTH`].
    pub words: String,
    /// The same, said when the input is refused rather than chosen — at
    /// launch, or when something first wants the input — with where to
    /// fix it.
    pub reason: String,
    /// The one-key fix: the same device as the output, when it has
    /// outputs. Asked as a question, y/n.
    pub both: bool,
}

/// The rate check for the input `choice` on `list`, against the engine's
/// `rate`. `None` when it can be used, or when the list cannot say.
#[must_use]
pub fn input_mismatch(list: &DeviceList, choice: Option<&str>, rate: u32) -> Option<Mismatch> {
    let device = Side::Input.device(list, choice)?;
    let theirs = device.input_rate.filter(|&r| r != rate)?;
    let rates = rates_apart(theirs, rate);
    let both = device.outputs > 0;
    let fix = if both { " \u{b7} use it for both? y/n" } else { " \u{b7} set both to one rate" };
    Some(Mismatch {
        name: device.name.clone(),
        words: fit(&device.name, &format!("{rates}{fix}")),
        reason: fit(&device.name, &format!("{rates} \u{b7} Space+G, i to fix")),
        both,
    })
}

/// The fix for a rate mismatch the player has to make outside Phosphor,
/// named for where it is made.
#[must_use]
pub fn outside_fix() -> &'static str {
    if cfg!(target_os = "macos") {
        "set both to one rate in Audio MIDI Setup"
    } else {
        "set both to one rate"
    }
}

/// What choosing the output `choice` comes to, with the engine at `rate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputPlan {
    /// The device runs at the engine's rate: switched now.
    Now,
    /// It runs at another: kept, and opened when Phosphor starts again,
    /// at its own rate. The words say so.
    NextStart(String),
}

/// See [`OutputPlan`]. A device the list cannot give a rate for is tried
/// now: opening it says what it runs at.
#[must_use]
pub fn output_plan(list: &DeviceList, choice: Option<&str>, rate: u32) -> OutputPlan {
    match Side::Output.device(list, choice).and_then(|d| Some((d, d.output_rate.filter(|&r| r != rate)?))) {
        Some((device, theirs)) => OutputPlan::NextStart(next_start_words(&device.name, theirs)),
        None => OutputPlan::Now,
    }
}

/// An output kept for the next start, because it runs at another rate
/// than the engine was built at.
#[must_use]
pub fn next_start_words(name: &str, rate: u32) -> String {
    fit(name, &format!(" runs at {} \u{b7} used when Phosphor restarts", rate_words(rate)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's desk: a laptop's own microphone and speakers at 48k,
    /// and a four-in, four-out interface at 44.1k.
    fn desk() -> DeviceList {
        DeviceList {
            devices: vec![
                DeviceInfo { name: "MacBook Pro Microphone".into(), inputs: 1, outputs: 0, input_rate: Some(48_000), output_rate: None },
                DeviceInfo { name: "MacBook Pro Speakers".into(), inputs: 0, outputs: 2, input_rate: None, output_rate: Some(48_000) },
                DeviceInfo { name: "UMC404HD 192k".into(), inputs: 4, outputs: 4, input_rate: Some(44_100), output_rate: Some(44_100) },
                DeviceInfo { name: "Yeti Stereo Microphone".into(), inputs: 2, outputs: 0, input_rate: Some(44_100), output_rate: None },
            ],
            default_input: Some("MacBook Pro Microphone".into()),
            default_output: Some("MacBook Pro Speakers".into()),
        }
    }

    #[test]
    fn each_list_has_the_default_first_and_only_its_own_side() {
        let list = desk();
        let inputs = DevicePicker::new(Side::Input, &list, None);
        let texts: Vec<&str> = inputs.rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts[0], "system default \u{b7} MacBook Pro Microphone");
        assert!(texts.contains(&"UMC404HD 192k \u{b7} 4 in \u{b7} 44.1k"), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("Speakers")), "speakers in the input list: {texts:?}");
        assert_eq!((inputs.cursor, inputs.chosen), (0, 0), "no choice is the default");

        let outputs = DevicePicker::new(Side::Output, &list, Some("UMC404HD 192k"));
        let texts: Vec<&str> = outputs.rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["system default \u{b7} MacBook Pro Speakers", "MacBook Pro Speakers \u{b7} 2 out \u{b7} 48k", "UMC404HD 192k \u{b7} 4 out \u{b7} 44.1k"]);
        assert_eq!(outputs.current().and_then(|r| r.name.as_deref()), Some("UMC404HD 192k"), "the cursor is not on the choice");
    }

    #[test]
    fn a_chosen_device_unplugged_is_listed_red_and_never_forgotten() {
        let mut list = desk();
        list.devices.retain(|d| !d.name.starts_with("UMC"));
        let picker = DevicePicker::new(Side::Input, &list, Some("UMC404HD 192k"));
        let gone = picker.rows.last().unwrap();
        assert!(!gone.present && gone.text == "UMC404HD 192k (gone)", "{gone:?}");
        assert_eq!(picker.chosen, picker.rows.len() - 1);

        let mut chosen = Chosen { input: Some("UMC404HD 192k".into()), ..Chosen::default() };
        assert_eq!(chosen.resolve(Side::Input, &list), None, "a missing device was opened by name");
        assert!(chosen.input_missing);
        assert_eq!(chosen.input.as_deref(), Some("UMC404HD 192k"), "the choice was lost");
        // Back again: opened by name, and no longer missing.
        assert_eq!(chosen.resolve(Side::Input, &desk()).as_deref(), Some("UMC404HD 192k"));
        assert!(!chosen.input_missing);
        // Nothing chosen is never missing.
        assert_eq!(Chosen::default().resolve(Side::Output, &list), None);
    }

    #[test]
    fn a_device_without_that_side_is_not_a_choice_for_it() {
        let mut chosen = Chosen { output: Some("MacBook Pro Microphone".into()), ..Chosen::default() };
        assert_eq!(chosen.resolve(Side::Output, &desk()), None);
        assert!(chosen.output_missing);
    }

    #[test]
    fn an_input_at_another_rate_says_how_to_fix_it_in_sixty_columns() {
        let list = desk();
        assert_eq!(input_mismatch(&list, None, 48_000), None, "the laptop's mic at the engine's rate");
        let umc = input_mismatch(&list, Some("UMC404HD 192k"), 48_000).unwrap();
        // The name gives way to the fix in sixty columns.
        assert_eq!(umc.words, "UMC404HD \u{2026} runs at 44.1k \u{b7} output 48k \u{b7} use it for both? y/n");
        assert!(umc.both, "an interface with outputs was not offered for both");
        let yeti = input_mismatch(&list, Some("Yeti Stereo Microphone"), 48_000).unwrap();
        assert!(!yeti.both && yeti.words.ends_with("set both to one rate"), "{}", yeti.words);
        assert_eq!(input_mismatch(&list, Some("UMC404HD 192k"), 44_100), None);
        let long = DeviceList {
            devices: vec![DeviceInfo {
                name: "A Very Long Interface Name With Many Words In It".into(),
                inputs: 2,
                outputs: 2,
                input_rate: Some(96_000),
                output_rate: Some(96_000),
            }],
            ..DeviceList::default()
        };
        let words = input_mismatch(&long, Some("A Very Long Interface Name With Many Words In It"), 44_100).unwrap().words;
        assert_eq!(umc.reason, "UMC404HD 192k runs at 44.1k \u{b7} output 48k \u{b7} Space+G, i to fix");
        for words in [&umc.words, &umc.reason, &yeti.words, &words] {
            assert!(words.chars().count() <= MESSAGE_WIDTH, "{words}");
        }
        assert!(words.ends_with("use it for both? y/n"), "the fix was cut: {words}");
    }

    #[test]
    fn an_output_at_the_engines_rate_switches_now_and_another_waits() {
        let list = desk();
        assert_eq!(output_plan(&list, None, 48_000), OutputPlan::Now);
        assert_eq!(output_plan(&list, Some("MacBook Pro Speakers"), 48_000), OutputPlan::Now);
        match output_plan(&list, Some("UMC404HD 192k"), 48_000) {
            OutputPlan::NextStart(words) => {
                assert_eq!(words, "UMC404HD 192k runs at 44.1k \u{b7} used when Phosphor restarts");
                assert!(words.chars().count() <= MESSAGE_WIDTH);
            }
            OutputPlan::Now => panic!("an output at another rate was switched live"),
        }
        // A device the list says nothing about is tried.
        assert_eq!(output_plan(&list, Some("Something New"), 48_000), OutputPlan::Now);
    }

    #[test]
    fn picker_cursor_stops_at_the_ends() {
        let mut picker = DevicePicker::new(Side::Input, &desk(), None);
        picker.step(false);
        assert_eq!(picker.cursor, 0);
        for _ in 0..10 {
            picker.step(true);
        }
        assert_eq!(picker.cursor, picker.rows.len() - 1);
    }
}
