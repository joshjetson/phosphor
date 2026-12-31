//! The interface's input stream, opened beside the output.
//!
//! The chosen input device — the system's default unless the setup card
//! chose another — at its own setting, when that is the rate the output
//! already runs at. A device at another rate is refused, in words,
//! rather than resampled behind the player's back or switched to the
//! output's rate — pinning a rate on CoreAudio changes it for every other
//! application as well, and recording is not consent to that.
//!
//! On macOS the first input stream an application opens is what makes the
//! system ask for microphone access. Until the player says yes the stream
//! runs and delivers silence, which the setup card's meters make visible.

use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};

use crate::audio_input::{ring_width, wide_input_ring, InputReceiver, InputStatus};

/// What input was opened.
#[derive(Debug, Clone)]
pub struct InputDevice {
    /// The device's name, as the system calls it.
    pub name: String,
    /// Its own channel count; the tracks see up to
    /// [`crate::audio_input::MAX_INPUTS`] of them.
    pub channels: u16,
    pub sample_rate: u32,
}

/// A running input stream. Dropping it stops the input.
pub struct CpalInput {
    /// `None` for an input a made-up device list opened — see
    /// [`crate::devices::AudioDevices::open_input`].
    _stream: Option<Stream>,
    pub device: InputDevice,
}

/// An input opened: the stream, the ring's far end for the engine, and
/// what both ends report into.
pub type Opened = (CpalInput, InputReceiver, Arc<InputStatus>);

/// The largest device block the conversion scratch is sized for up front.
const SCRATCH_FRAMES: usize = 8192;

impl CpalInput {
    /// Open the input called `name` — the system's default for `None` —
    /// at `rate`, and push every block it delivers into a ring of its own.
    /// The error is a sentence for the player.
    pub fn open(rate: u32, name: Option<&str>) -> Result<Opened, String> {
        let host = cpal::default_host();
        let device = match name {
            Some(name) => crate::devices::find(&host, name, true).ok_or_else(|| format!("{name} is not plugged in"))?,
            None => host.default_input_device().ok_or("no input found \u{b7} plug in an interface or a microphone")?,
        };
        let name = device.name().unwrap_or_else(|_| "input".into());
        let default = device.default_input_config().map_err(|e| format!("{name}: {e}"))?;
        if default.sample_rate().0 != rate {
            return Err(crate::devices::rate_mismatch(&name, default.sample_rate().0, rate));
        }
        let channels = default.channels();
        let (mut tx, rx, status) = wide_input_ring(rate, ring_width(channels));
        let width = usize::from(channels.max(1));
        let stream = record_stream(&device, &name, &default, move |data, ago| tx.push(data, width, ago))?;
        tracing::info!("Audio input: {name}, {channels} channel(s) at {rate} Hz");
        let device = InputDevice { name, channels, sample_rate: rate };
        Ok((Self { _stream: Some(stream), device }, rx, status))
    }

    /// An input with no stream behind it, its ring as wide as `device`'s
    /// channels: what a made-up device list opens, so the choosing can be
    /// tried with no sound card.
    #[must_use]
    pub fn without_stream(device: InputDevice) -> Opened {
        let (_, rx, status) = wide_input_ring(device.sample_rate, ring_width(device.channels));
        (Self { _stream: None, device }, rx, status)
    }
}

/// A recording stream on `device` (called `name`) at its own setting
/// `config`, started, handing every block to `deliver` as floats — the
/// device's channels interleaved — with how long ago its first frame was
/// captured. A device that sends 16-bit samples is converted into a
/// scratch made here, never in the callback. The error is a sentence for
/// the player.
pub(crate) fn record_stream(
    device: &cpal::Device,
    name: &str,
    config: &cpal::SupportedStreamConfig,
    mut deliver: impl FnMut(&[f32], std::time::Duration) + Send + 'static,
) -> Result<Stream, String> {
    let (channels, format, rate) = (config.channels(), config.sample_format(), config.sample_rate().0);
    if !matches!(format, SampleFormat::F32 | SampleFormat::I16) {
        return Err(format!("{name} sends {format:?} samples, which this build cannot read"));
    }
    let stream_config = StreamConfig { channels, sample_rate: cpal::SampleRate(rate), buffer_size: cpal::BufferSize::Default };
    let width = usize::from(channels.max(1));
    let mut promoted = false;
    let mut promote = move |frames: usize| {
        // The same request the output callback makes for itself on
        // Linux, once, from the only place that is this thread.
        if !promoted {
            promoted = true;
            #[cfg(target_os = "linux")]
            crate::realtime::promote_current_thread(frames as u32, rate);
            #[cfg(not(target_os = "linux"))]
            let _ = frames;
        }
    };
    let error = |e| tracing::error!("Audio input error: {e}");
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], info: &cpal::InputCallbackInfo| {
                promote(data.len() / width);
                deliver(data, captured_ago(info));
            },
            error,
            None,
        ),
        _ => {
            let mut scratch = vec![0.0f32; SCRATCH_FRAMES * width];
            device.build_input_stream(
                &stream_config,
                move |data: &[i16], info: &cpal::InputCallbackInfo| {
                    promote(data.len() / width);
                    // A device past its own block size: one allocation
                    // rather than a lost block.
                    if scratch.len() < data.len() {
                        scratch.resize(data.len(), 0.0);
                    }
                    let floats = &mut scratch[..data.len()];
                    for (f, &s) in floats.iter_mut().zip(data) {
                        *f = f32::from(s) / 32_768.0;
                    }
                    deliver(floats, captured_ago(info));
                },
                error,
                None,
            )
        }
    }
    .map_err(|e| format!("{name}: {e}"))?;
    stream.play().map_err(|e| format!("{name}: {e}"))?;
    Ok(stream)
}

/// How long ago the first frame of this block was captured, by the
/// device's own stamps.
fn captured_ago(info: &cpal::InputCallbackInfo) -> std::time::Duration {
    let stamp = info.timestamp();
    stamp.callback.duration_since(&stamp.capture).unwrap_or_default()
}
