//! The computer's sound on Windows and Linux: what the output plays, read
//! back as an input.
//!
//! * **Windows**: the output device opened for recording is WASAPI's
//!   loopback — cpal turns it on by itself for an output device asked for
//!   an input stream.
//! * **Linux**: PulseAudio and PipeWire give every output a "Monitor of …"
//!   source. Where the device list shows one it is opened here; where it
//!   does not (ALSA lists only its own devices), the default input is —
//!   which the player sets to a monitor in pavucontrol — and the player is
//!   told so.
//!
//! Either way it is everything the computer plays, Phosphor's own sound
//! included, and there is no choosing one app.

use cpal::traits::{DeviceTrait, HostTrait};

use super::{computer_ring, AppInfo, Availability, Capture, Feed, MakeConvert, OpenError, Opened, Target};

/// The device to read back, its name, its own setting, and what to tell
/// the player about it.
type Source = (cpal::Device, String, cpal::SupportedStreamConfig, Option<&'static str>);

fn source() -> Result<Source, String> {
    let host = cpal::default_host();
    #[cfg(windows)]
    let (device, config, note) = {
        let device = host.default_output_device().ok_or("no output to record from")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        (device, config, None)
    };
    #[cfg(target_os = "linux")]
    let (device, config, note) = {
        // ALSA says what it cannot open on the terminal's own stream,
        // over the screen: kept quiet while the devices are walked.
        let mut devices: Vec<cpal::Device> = quietly(|| host.input_devices().map(Iterator::collect)).map_err(|e| e.to_string())?;
        let names: Vec<String> = devices.iter().map(|d| d.name().unwrap_or_default()).collect();
        let (device, note) = match super::monitor_or_default(&names) {
            (Some(at), note) => (devices.swap_remove(at), note),
            (None, note) => (quietly(|| host.default_input_device()).ok_or("no input to record from")?, note),
        };
        let config = device.default_input_config().map_err(|e| e.to_string())?;
        (device, config, note)
    };
    let name = device.name().unwrap_or_else(|_| "the output".into());
    Ok((device, name, config, note))
}

/// `work` with the process's standard error sent nowhere, and put back
/// after: the screen is drawn on the terminal, and a library printing to
/// it would scribble over it.
#[cfg(target_os = "linux")]
fn quietly<T>(work: impl FnOnce() -> T) -> T {
    use std::os::raw::{c_char, c_int};
    extern "C" {
        fn open(path: *const c_char, flags: c_int, ...) -> c_int;
        fn dup(fd: c_int) -> c_int;
        fn dup2(from: c_int, to: c_int) -> c_int;
        fn close(fd: c_int) -> c_int;
    }
    const STDERR: c_int = 2;
    const O_WRONLY: c_int = 1;
    // SAFETY: plain file-descriptor calls on the process's own standard
    // error, each checked; it is put back whatever `work` does.
    unsafe {
        let nowhere = open(c"/dev/null".as_ptr(), O_WRONLY);
        let saved = dup(STDERR);
        if nowhere < 0 || saved < 0 {
            if nowhere >= 0 {
                close(nowhere);
            }
            return work();
        }
        dup2(nowhere, STDERR);
        close(nowhere);
        let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        dup2(saved, STDERR);
        close(saved);
        answer.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }
}

/// Asked at launch, so it looks at nothing it would have to list: on
/// Windows only that there is an output; on Linux nothing — walking the
/// ALSA devices is slow — and a start where no monitor is found records
/// the default input and says how to make that one.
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
    let (device, name, config, note) = source().map_err(OpenError::Failed)?;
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
    Ok((Capture::new(stream, Target::Everything).noted(note.map(str::to_string)), receiver, status))
}
