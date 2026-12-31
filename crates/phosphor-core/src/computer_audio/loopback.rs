//! The computer's sound on Windows and Linux: what the output plays, read
//! back as an input.
//!
//! * **Windows**: the output device opened for recording is WASAPI's
//!   loopback — cpal turns it on by itself for an output device asked for
//!   an input stream.
//! * **Linux**: PulseAudio and PipeWire give every output a "Monitor of …"
//!   source. Where the device list shows one it is opened here; where it
//!   does not (ALSA lists only its own devices), the player is told how to
//!   make one the default input.
//!
//! Either way it is everything the computer plays, Phosphor's own sound
//! included, and there is no choosing one app.

use cpal::traits::{DeviceTrait, HostTrait};

use super::{computer_ring, AppInfo, Availability, Capture, Feed, MakeConvert, OpenError, Opened, Target};

/// The device to read back, its name, and its own setting.
fn source() -> Result<(cpal::Device, String, cpal::SupportedStreamConfig), String> {
    let host = cpal::default_host();
    #[cfg(windows)]
    let (device, config) = {
        let device = host.default_output_device().ok_or("no output to record from")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        (device, config)
    };
    #[cfg(target_os = "linux")]
    let (device, config) = {
        let monitor = host
            .input_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.name().is_ok_and(|n| n.to_lowercase().contains("monitor")))
            .ok_or("no \"Monitor of\" input \u{b7} pick one as the default input in pavucontrol")?;
        let config = monitor.default_input_config().map_err(|e| e.to_string())?;
        (monitor, config)
    };
    let name = device.name().unwrap_or_else(|_| "the output".into());
    Ok((device, name, config))
}

/// Asked at launch, so it looks at nothing it would have to list: on
/// Windows only that there is an output; on Linux nothing — walking the
/// ALSA devices is slow and can print over the screen — and a start where
/// no monitor is found says how to make one.
pub(super) fn availability() -> Availability {
    #[cfg(windows)]
    {
        if cpal::default_host().default_output_device().is_none() {
            return Availability::Unavailable("no output to record from".into());
        }
    }
    Availability::Ready { picks_apps: false, hears_itself: true }
}

pub(super) fn apps() -> Vec<AppInfo> {
    Vec::new()
}

pub(super) fn open(rate: u32, target: &Target, convert: &MakeConvert) -> Result<Opened, OpenError> {
    let (device, name, config) = source().map_err(OpenError::Failed)?;
    let (sender, receiver, status) = computer_ring(rate);
    let (from, channels) = (config.sample_rate().0, usize::from(config.channels().max(1)));
    let mut feed = Feed::new(sender, from, rate, std::sync::Arc::clone(convert));
    let stream = crate::cpal_input::record_stream(&device, &name, &config, move |data, ago| {
        feed.interleaved(data, channels, from, ago);
    })
    .map_err(OpenError::Failed)?;
    tracing::info!("Computer audio: {name}, {channels} channel(s) at {from} Hz");
    // Only everything can be had here, whatever was asked for.
    let _ = target;
    Ok((Capture::new(stream, Target::Everything), receiver, status))
}
