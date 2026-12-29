//! The sound devices this computer has, for choosing which one plays and
//! which one listens.
//!
//! Only looking: nothing here opens a stream, so listing the devices never
//! asks macOS for the microphone and never takes a device from another
//! application. What is listed is behind [`AudioDevices`], so everything
//! that decides from the list — which device to open, what to say when a
//! chosen one is missing or runs at another rate — is tried on lists made
//! up for the purpose, with no sound card involved.

use cpal::traits::{DeviceTrait, HostTrait};

/// One device, as the system describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Its name, which is how a choice of it is remembered.
    pub name: String,
    /// The channels it records, at its own setting: none for a device that
    /// only plays.
    pub inputs: u16,
    /// The channels it plays.
    pub outputs: u16,
    /// The rate its input runs at now, if it has one.
    pub input_rate: Option<u32>,
    /// The rate its output runs at now, if it has one.
    pub output_rate: Option<u32>,
}

/// Every device, and which the system uses when nothing is chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceList {
    pub devices: Vec<DeviceInfo>,
    pub default_input: Option<String>,
    pub default_output: Option<String>,
}

impl DeviceList {
    /// The device called `name`, if it is here.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&DeviceInfo> {
        self.devices.iter().find(|d| d.name == name)
    }

    /// What `--list-devices` prints: the inputs, the outputs, and where to
    /// choose one.
    #[must_use]
    pub fn listing(&self) -> String {
        let mut out = String::new();
        let section = |out: &mut String, title: &str, input: bool| {
            out.push_str(title);
            out.push('\n');
            let default = if input { self.default_input.as_deref() } else { self.default_output.as_deref() };
            let mut any = false;
            for device in &self.devices {
                let (channels, rate) =
                    if input { (device.inputs, device.input_rate) } else { (device.outputs, device.output_rate) };
                if channels == 0 {
                    continue;
                }
                any = true;
                let mark = if default == Some(device.name.as_str()) { "  (system default)" } else { "" };
                let way = if input { "in" } else { "out" };
                let rate = rate.map_or_else(|| "?".to_string(), rate_words);
                out.push_str(&format!("  {:<32} {channels:>2} {way:<3}  {rate:>6}{mark}\n", device.name));
            }
            if !any {
                out.push_str("  none found\n");
            }
        };
        section(&mut out, "inputs", true);
        section(&mut out, "outputs", false);
        out.push_str("choose them in Phosphor: Space+G, then i for the input, O for the output\n");
        out
    }
}

/// Where a list of devices comes from, and where an input is opened: the
/// system's, or a made-up one.
pub trait AudioDevices {
    fn list(&self) -> DeviceList;

    /// Open the input called `name` — the default for `None` — at `rate`.
    /// The error is a sentence for the player.
    fn open_input(&self, rate: u32, name: Option<&str>) -> Result<crate::cpal_input::Opened, String>;
}

/// A list is its own source: what tests, and a run with no audio, use. Its
/// inputs open with no stream behind them, refused as the system's would
/// be — not there, or at another rate.
impl AudioDevices for DeviceList {
    fn list(&self) -> DeviceList {
        self.clone()
    }

    fn open_input(&self, rate: u32, name: Option<&str>) -> Result<crate::cpal_input::Opened, String> {
        let wanted = name.or(self.default_input.as_deref()).ok_or("no input found")?;
        let device = self.named(wanted).filter(|d| d.inputs > 0).ok_or_else(|| format!("{wanted} is not plugged in"))?;
        match device.input_rate {
            Some(theirs) if theirs != rate => Err(rate_mismatch(&device.name, theirs, rate)),
            _ => Ok(crate::cpal_input::CpalInput::without_stream(crate::cpal_input::InputDevice {
                name: device.name.clone(),
                channels: device.inputs,
                sample_rate: rate,
            })),
        }
    }
}

/// The devices the system has now, asked for each time.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemDevices;

impl AudioDevices for SystemDevices {
    fn list(&self) -> DeviceList {
        let host = cpal::default_host();
        let named = |d: Option<cpal::Device>| d.and_then(|d| d.name().ok());
        let devices = host
            .devices()
            .map(|all| {
                all.filter_map(|device| {
                    let name = device.name().ok()?;
                    let input = device.default_input_config().ok();
                    let output = device.default_output_config().ok();
                    Some(DeviceInfo {
                        name,
                        inputs: input.as_ref().map_or(0, cpal::SupportedStreamConfig::channels),
                        outputs: output.as_ref().map_or(0, cpal::SupportedStreamConfig::channels),
                        input_rate: input.map(|c| c.sample_rate().0),
                        output_rate: output.map(|c| c.sample_rate().0),
                    })
                })
                .collect()
            })
            .unwrap_or_default();
        DeviceList { devices, default_input: named(host.default_input_device()), default_output: named(host.default_output_device()) }
    }

    fn open_input(&self, rate: u32, name: Option<&str>) -> Result<crate::cpal_input::Opened, String> {
        crate::cpal_input::CpalInput::open(rate, name)
    }
}

/// The system's device called `name` that records (`input`) or plays.
pub(crate) fn find(host: &cpal::Host, name: &str, input: bool) -> Option<cpal::Device> {
    let mut all = if input { host.input_devices().ok()? } else { host.output_devices().ok()? };
    all.find(|d| d.name().is_ok_and(|n| n == name))
}

/// A rate the way a musician says it: 44.1k, 48k, 96k.
#[must_use]
pub fn rate_words(rate: u32) -> String {
    let khz = format!("{:.2}", f64::from(rate) / 1000.0);
    let khz = khz.trim_end_matches('0').trim_end_matches('.');
    format!("{khz}k")
}

/// Why an input at `input_rate` cannot be used beside an output at
/// `output_rate`, in a line: Phosphor never sets a device's rate, because
/// on a Mac that changes it for every other application too.
#[must_use]
pub fn rate_mismatch(name: &str, input_rate: u32, output_rate: u32) -> String {
    format!("{name}{}", rates_apart(input_rate, output_rate))
}

/// [`rate_mismatch`] after the name: ` runs at 44.1k · output 48k`.
#[must_use]
pub fn rates_apart(input_rate: u32, output_rate: u32) -> String {
    format!(" runs at {} \u{b7} output {}", rate_words(input_rate), rate_words(output_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_read_as_a_musician_says_them() {
        assert_eq!(rate_words(44_100), "44.1k");
        assert_eq!(rate_words(48_000), "48k");
        assert_eq!(rate_words(96_000), "96k");
        assert_eq!(rate_words(22_050), "22.05k");
        assert_eq!(rate_mismatch("UMC404HD", 44_100, 48_000), "UMC404HD runs at 44.1k \u{b7} output 48k");
    }

    #[test]
    fn the_listing_shows_each_side_and_the_default() {
        let list = DeviceList {
            devices: vec![
                DeviceInfo { name: "MacBook Pro Microphone".into(), inputs: 1, outputs: 0, input_rate: Some(48_000), output_rate: None },
                DeviceInfo { name: "UMC404HD 192k".into(), inputs: 4, outputs: 4, input_rate: Some(44_100), output_rate: Some(44_100) },
            ],
            default_input: Some("MacBook Pro Microphone".into()),
            default_output: None,
        };
        let text = list.listing();
        let outputs = text.split("outputs").nth(1).unwrap();
        assert!(text.contains("MacBook Pro Microphone") && text.contains("(system default)"), "{text}");
        assert!(!outputs.contains("Microphone"), "a microphone was listed as an output:\n{text}");
        assert!(outputs.contains("UMC404HD 192k") && outputs.contains("44.1k"), "{text}");
        assert!(text.contains("Space+G"), "{text}");
        assert_eq!(list.list(), list, "a list is not its own source");
        assert!(DeviceList::default().listing().contains("none found"));
    }
}
