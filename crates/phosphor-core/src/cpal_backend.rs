//! Real audio output via cpal.
//!
//! Creates a high-priority audio thread that calls our callback
//! each buffer cycle. This is the production audio path.
//!
//! The device has the last word on sample rate and block size, and whatever
//! it grants is what the engine must be built from — an engine synthesising
//! at 44100 into a stream running at 48000 plays every note 1.47 semitones
//! sharp and runs the transport 8.8% fast. So the format is resolved here,
//! once, before anything downstream is constructed, and
//! [`CpalBackend::format`] reports it.
//!
//! Nothing is requested unless it was asked for. On CoreAudio, pinning a
//! sample rate changes the machine's nominal rate for every other
//! application as well, and launching a DAW is not consent to that.

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig, SupportedBufferSize};
use tracing;

use crate::cue::{route_block, CueOut};
// The fold lives with the cue's routing now; its tests stayed here.
#[cfg(test)]
use crate::cue::fold_stereo_into;
use crate::AudioRequest;

/// The largest block we will pre-allocate for, however large a device claims
/// its blocks may get. A device that then hands the callback more than this
/// gets its buffers grown once and never again; a device that reports a
/// preposterous maximum does not get to reserve a preposterous amount of
/// memory up front.
const MAX_PREALLOC_FRAMES: u32 = 8192;

/// What became of one of the two things the command line can ask for.
///
/// Three states rather than a bool, because "nothing was asked for" and "what
/// was asked for was granted" are both silent but are not the same event, and
/// only the third has anything to tell the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requested {
    /// Nothing was asked for, so the device's own setting stands. The default,
    /// and the only outcome that touches no shared state.
    Unasked,
    /// What was asked for is what the stream runs at.
    Granted,
    /// The device would not take it. Carries the value that was asked for, so
    /// the divergence can be reported without the caller having to hold on to
    /// the original request.
    Refused(u32),
}

/// The stream format the device agreed to, and what became of the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamFormat {
    /// The rate the stream actually runs at. Every oscillator increment,
    /// envelope time and transport advance must be derived from this number.
    pub sample_rate: u32,
    /// The block size pinned on the stream, or `None` when the device was
    /// left to choose. Nominal even when it is `Some`: what the callback is
    /// actually handed varies from block to block and is scaled by any rate
    /// conversion in between. Use it for reporting latency, never for sizing
    /// a buffer.
    pub buffer_size: Option<u32>,
    /// The largest block the callback can be handed. Audio-thread buffers are
    /// sized from this so `process()` never has to grow one.
    pub max_buffer_frames: u32,
    /// Output channel count.
    pub channels: u16,
    /// What became of the sample rate on the command line.
    pub sample_rate_request: Requested,
    /// What became of the block size on the command line.
    pub buffer_size_request: Requested,
}

impl StreamFormat {
    /// What the player needs to be told, or `None` when there is nothing to
    /// tell them.
    ///
    /// Following the device is the ordinary case and says nothing. Only a
    /// refusal is news: they asked for something and are not getting it, and
    /// a session that is silently a semitone and a half sharp is exactly the
    /// failure this whole path exists to prevent.
    #[must_use]
    pub fn divergence_notice(&self) -> Option<String> {
        let rate = match self.sample_rate_request {
            Requested::Refused(asked) => {
                Some(format!("{}Hz (asked for {asked}Hz)", self.sample_rate))
            }
            Requested::Unasked | Requested::Granted => None,
        };
        let block = match (self.buffer_size_request, self.buffer_size) {
            (Requested::Refused(asked), Some(got)) => {
                Some(format!("{got}-frame blocks (asked for {asked})"))
            }
            (Requested::Refused(asked), None) => {
                Some(format!("blocks of its own choosing (asked for {asked})"))
            }
            _ => None,
        };
        match (rate, block) {
            (None, None) => None,
            (Some(one), None) | (None, Some(one)) => Some(format!("audio device gave {one}")),
            (Some(rate), Some(block)) => Some(format!("audio device gave {rate} and {block}")),
        }
    }
}

/// What to ask the device for, given a requested block size and the range it
/// offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BufferChoice {
    /// Frames to pin the stream to, or `None` to leave the choice to the
    /// device — either because nothing was asked for, or because the device
    /// would not name a range to choose from.
    pub request: Option<u32>,
    /// The largest block to pre-allocate for.
    pub max_frames: u32,
    /// What became of the request.
    pub status: Requested,
}

/// Pick a sample rate: the device's own unless one was asked for, then the
/// one asked for if any offered range covers it.
///
/// `offered` is a list of inclusive `(min, max)` rate ranges, already filtered
/// to the channel count and sample format the stream will use — chasing a rate
/// into a different format would break the rest of the pipeline, which is
/// written for interleaved stereo f32.
pub(crate) fn resolve_sample_rate(
    requested: Option<u32>,
    device_default: u32,
    offered: &[(u32, u32)],
) -> (u32, Requested) {
    let Some(requested) = requested else {
        return (device_default, Requested::Unasked);
    };
    if offered.iter().any(|&(min, max)| (min..=max).contains(&requested)) {
        (requested, Requested::Granted)
    } else {
        (device_default, Requested::Refused(requested))
    }
}

/// Pick a block size from the range the device offers.
///
/// With nothing asked for, the device is left to choose and we only work out
/// how much room its choice could need. With something asked for,
/// `BufferSize::Default` is not a neutral answer — it means the requested size
/// is never asked for and the size we get is never known — so a concrete
/// number goes on the stream whenever the device names a range.
///
/// The number asked for is not the number that arrives. Two separate reasons,
/// both measured against CoreAudio rather than assumed:
///
/// * The count is only approximate. Asking a 48000 device for 44100 at 64
///   frames delivers blocks that alternate between 58 and 59.
/// * The device counts in its own frames. Asking that same device for 96000
///   at 64 frames delivers blocks of 128, because each device frame becomes
///   two after conversion. `rate_scale` — the rate we settled on over the
///   device's own — is what corrects for that.
///
/// Which is why `max_frames` is a headroom figure and not the requested size:
/// it is what buffers get allocated to so that no block, whatever its actual
/// length, makes the audio thread call the allocator.
pub(crate) fn resolve_buffer_size(
    requested: Option<u32>,
    offered: Option<(u32, u32)>,
    rate_scale: f64,
) -> BufferChoice {
    // NaN loses against 1.0 here, which is the fallback we want anyway.
    let scale = rate_scale.max(1.0);
    match offered {
        Some((min, max)) if min <= max => {
            let scaled = (f64::from(max) * scale).ceil();
            let scaled = if scaled >= f64::from(u32::MAX) { u32::MAX } else { scaled as u32 };
            let Some(requested) = requested else {
                return BufferChoice {
                    request: None,
                    max_frames: scaled.min(MAX_PREALLOC_FRAMES),
                    status: Requested::Unasked,
                };
            };
            let clamped = requested.clamp(min, max);
            BufferChoice {
                request: Some(clamped),
                max_frames: scaled.clamp(clamped, MAX_PREALLOC_FRAMES.max(clamped)),
                status: if clamped == requested {
                    Requested::Granted
                } else {
                    Requested::Refused(requested)
                },
            }
        }
        // Either the device would not name a range, or it named a nonsense
        // one. Nothing can be pinned to it, so pre-allocate for the worst
        // case we are prepared to absorb — and if a size was asked for, it
        // has been refused, whatever the device goes on to deliver.
        _ => BufferChoice {
            request: None,
            max_frames: MAX_PREALLOC_FRAMES.max(requested.unwrap_or(0)),
            status: requested.map_or(Requested::Unasked, Requested::Refused),
        },
    }
}

/// Real audio backend using cpal.
pub struct CpalBackend {
    stream: Option<Stream>,
    /// Kept so `start()` opens the stream on the same device the format was
    /// resolved against, rather than re-querying and possibly diverging.
    device: Device,
    config: StreamConfig,
    sample_format: SampleFormat,
    format: StreamFormat,
    /// The most outputs any of the device's formats offers — what says
    /// whether the cue can go to outputs 3/4 on it.
    most_outputs: u16,
}

impl CpalBackend {
    /// Resolve the output format against the default device. Does NOT start
    /// the stream yet.
    ///
    /// Every field of `request` is a request and none of them is required.
    /// Read [`CpalBackend::format`] afterwards to find out what the device
    /// settled on, and build the engine from that.
    pub fn new(request: AudioRequest) -> Result<Self> {
        Self::open(request, false, None)
    }

    /// [`CpalBackend::new`] on the output called `device` — the system's
    /// default for `None` — with `cue_outputs` asking for four outputs or
    /// more when the device has them and its default is fewer — the cue on
    /// outputs 3/4 (see [`crate::cue`]). Asked for only when the player
    /// chose that route: a device opened wider than its default is a change
    /// nobody else asked for.
    pub fn open(request: AudioRequest, cue_outputs: bool, device: Option<&str>) -> Result<Self> {
        let host = cpal::default_host();
        let device = match device {
            Some(name) => crate::devices::find(&host, name, false).with_context(|| format!("{name} is not plugged in"))?,
            None => host.default_output_device().context("no audio output device found")?,
        };

        let name = device.name().unwrap_or_else(|_| "unknown".into());
        tracing::info!("Audio device: {name}");

        let default = device.default_output_config()?;
        let sample_format = default.sample_format();
        let offered: Vec<_> = device.supported_output_configs().map(Iterator::collect).unwrap_or_default();
        // Only a width the hardware really has can carry the cue apart from
        // the main; see `widths_are_real`.
        let real = widths_are_real(cfg!(target_os = "linux"), &name);
        let widths = || {
            offered
                .iter()
                .filter(|c| real && c.sample_format() == sample_format)
                .map(cpal::SupportedStreamConfigRange::channels)
        };
        let most_outputs = widths().max().unwrap_or(0).max(default.channels());
        let channels = if cue_outputs { wide_enough(default.channels(), widths()) } else { default.channels() };

        // Only ranges matching the channel count and sample format are
        // candidates; see `resolve_sample_rate`.
        let candidates: Vec<_> =
            offered.into_iter().filter(|c| c.channels() == channels && c.sample_format() == sample_format).collect();

        let offered_rates: Vec<(u32, u32)> = candidates
            .iter()
            .map(|c| (c.min_sample_rate().0, c.max_sample_rate().0))
            .collect();

        let (sample_rate, sample_rate_request) =
            resolve_sample_rate(request.sample_rate, default.sample_rate().0, &offered_rates);

        // The block-size range that goes with the rate we settled on.
        let offered_buffer = candidates
            .iter()
            .find(|c| (c.min_sample_rate().0..=c.max_sample_rate().0).contains(&sample_rate))
            .map_or_else(|| *default.buffer_size(), |c| *c.buffer_size());
        let offered_buffer = match offered_buffer {
            SupportedBufferSize::Range { min, max } => Some((min, max)),
            SupportedBufferSize::Unknown => None,
        };

        let rate_scale = f64::from(sample_rate) / f64::from(default.sample_rate().0.max(1));
        let buffer = resolve_buffer_size(request.buffer_size, offered_buffer, rate_scale);

        let config = StreamConfig {
            channels,
            sample_rate: cpal::SampleRate(sample_rate),
            buffer_size: buffer
                .request
                .map_or(cpal::BufferSize::Default, cpal::BufferSize::Fixed),
        };

        let format = StreamFormat {
            sample_rate,
            buffer_size: buffer.request,
            max_buffer_frames: buffer.max_frames,
            channels,
            sample_rate_request,
            buffer_size_request: buffer.status,
        };

        if let Some(notice) = format.divergence_notice() {
            tracing::warn!("{notice}");
        }

        if channels != 2 {
            // Everything past this point — `Mixer::process`, `EngineAudio` —
            // is written for interleaved stereo and divides the block length
            // by two to get the frame count. On any other channel count the
            // stream callback bridges: the engine always renders stereo into
            // a scratch of its own, and the bridge folds or spreads it into
            // the device's frame. Before the bridge existed this was only a
            // warning, and the un-divided arithmetic did something far worse
            // than wrong channels: the transport advanced channels/2 times
            // too fast or too slow, so a mono Bluetooth route played every
            // song at half tempo while every number on the screen was right.
            tracing::info!(
                "Audio device reports {channels} channels; bridging the stereo \
                 engine to it"
            );
        }

        tracing::info!(
            "Audio config: {}Hz, {} channels, {:?}, buffer {:?} (max {} frames)",
            sample_rate,
            channels,
            sample_format,
            config.buffer_size,
            buffer.max_frames,
        );

        Ok(Self {
            stream: None,
            device,
            config,
            sample_format,
            format,
            most_outputs,
        })
    }

    /// Start the audio stream, calling `callback` for each buffer.
    /// The callback receives the main mix's interleaved f32 buffer:
    /// [L, R, L, R, ...], the cue's beside it in the same shape (see
    /// [`crate::cue`]), and how long until that buffer is heard, as the
    /// device predicts it — what an input's round trip is measured against.
    ///
    /// The engine's contract is stereo, whatever the device says: on a
    /// device with any other channel count, or with the cue routed, the
    /// callback renders into a stereo scratch and [`route_block`] carries
    /// it to the device's frame. The engine must never see the device's
    /// channel count — everything downstream divides by two to turn
    /// samples into frames, and a block that is not stereo-shaped bends
    /// *time*, not just the channel map. A stereo device with the cue off
    /// is rendered straight into, as it always was.
    pub fn start<F>(&mut self, cue: std::sync::Arc<CueOut>, mut callback: F) -> Result<()>
    where
        F: FnMut(&mut [f32], &mut [f32], std::time::Duration) + Send + 'static,
    {
        let config = self.config.clone();
        let channels = self.format.channels as usize;
        let max_frames = self.format.max_buffer_frames as usize;
        let scratch_len = max_frames * channels;
        // The bridge's scratch — the main and the cue as the engine makes
        // them — allocated here and never in the callback.
        let mut bridge = Bridge { main: vec![0.0f32; max_frames * 2], cue: vec![0.0f32; max_frames * 2], channels, cue_out: cue };

        let stream = match self.sample_format {
            SampleFormat::F32 => self.device.build_output_stream(
                &config,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    bridge.render(data, heard_in(info), &mut callback);
                },
                |err| tracing::error!("Audio stream error: {err}"),
                None,
            )?,
            SampleFormat::I16 => {
                // Allocated here, not per callback: the conversion buffer used
                // to be a `vec!` inside the closure, which is a heap
                // allocation on the audio thread every single block.
                let mut float_buf = vec![0.0f32; scratch_len];
                self.device.build_output_stream(
                    &config,
                    move |data: &mut [i16], info: &cpal::OutputCallbackInfo| {
                        let n = data.len();
                        if float_buf.len() < n {
                            float_buf.resize(n, 0.0);
                        }
                        let float_buf = &mut float_buf[..n];
                        float_buf.fill(0.0);
                        bridge.render(float_buf, heard_in(info), &mut callback);
                        for (out, &inp) in data.iter_mut().zip(float_buf.iter()) {
                            *out = (inp * f32::from(i16::MAX)) as i16;
                        }
                    },
                    |err| tracing::error!("Audio stream error: {err}"),
                    None,
                )?
            }
            format => anyhow::bail!("Unsupported sample format: {format:?}"),
        };

        stream.play()?;
        tracing::info!("Audio stream started");
        self.stream = Some(stream);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(stream) = self.stream.take() {
            drop(stream);
            tracing::info!("Audio stream stopped");
        }
    }
}

/// How long until the block this callback fills is heard: the device's own
/// prediction, or nothing when it makes none.
fn heard_in(info: &cpal::OutputCallbackInfo) -> std::time::Duration {
    let stamp = info.timestamp();
    stamp.playback.duration_since(&stamp.callback).unwrap_or_default()
}

/// Whether the channel counts a device offers are outputs it has. On
/// Linux the usual devices — `default`, `pipewire`, `pulse`, a `plug` —
/// offer anything from 1 to 32 and mix whatever they are given down to
/// the speakers, so a "4-channel" stream there plays outputs 3 and 4 out
/// of the speakers: the cue in the room. Only a `hw:` device is its
/// hardware; any other is trusted for its own default width alone.
fn widths_are_real(linux: bool, device_name: &str) -> bool {
    !linux || device_name.starts_with("hw:")
}

/// The channel count to open for the cue on outputs 3/4: the default when
/// it already has four, else the fewest of four or more the device offers
/// in its own sample format, else the default — the setup card then says
/// the device has too few.
fn wide_enough(default: u16, offered: impl Iterator<Item = u16>) -> u16 {
    if default >= 4 {
        return default;
    }
    offered.filter(|&c| c >= 4).min().unwrap_or(default)
}

/// `attempt` wide, for the cue on outputs 3/4, and — when that was asked
/// for and fails — once more as the device is, so a saved setting can
/// never leave the whole application silent. Answers the result and
/// whether it fell back.
pub fn wide_or_as_is<T, E: std::fmt::Display>(wide: bool, mut attempt: impl FnMut(bool) -> Result<T, E>) -> (Result<T, E>, bool) {
    match attempt(wide) {
        Err(e) if wide => {
            tracing::warn!("Failed to open the output wide for the cue: {e}");
            (attempt(false), true)
        }
        result => (result, false),
    }
}

/// What sits between the device's frame and the engine's stereo blocks.
struct Bridge {
    main: Vec<f32>,
    cue: Vec<f32>,
    channels: usize,
    cue_out: std::sync::Arc<CueOut>,
}

impl Bridge {
    /// One device block: the engine's main and cue, carried to `data`.
    fn render<F>(&mut self, data: &mut [f32], heard_in: std::time::Duration, callback: &mut F)
    where
        F: FnMut(&mut [f32], &mut [f32], std::time::Duration),
    {
        let channels = self.channels.max(1);
        let need = data.len() / channels * 2;
        // A driver past its own stated maximum: one allocation is a glitch,
        // the alternative is a panic on the audio thread.
        if self.cue.len() < need {
            self.cue.resize(need, 0.0);
            self.main.resize(need, 0.0);
        }
        let route = self.cue_out.route();
        if channels == 2 && route == crate::cue::CueRoute::Off {
            // No cue to hear: none is asked for, so none is copied.
            callback(data, &mut self.cue[..0], heard_in);
            return;
        }
        let cue = &mut self.cue[..need];
        let main = &mut self.main[..need];
        main.fill(0.0);
        callback(main, cue, heard_in);
        route_block(main, cue, data, channels, route, self.cue_out.mix());
    }
}

impl CpalBackend {
    /// The most outputs the device offers in any of its formats.
    pub fn most_outputs(&self) -> u16 {
        self.most_outputs
    }

    /// The format the device granted. Build the engine from this, not from
    /// what was requested.
    pub fn format(&self) -> StreamFormat {
        self.format
    }

    pub fn sample_rate(&self) -> u32 {
        self.format.sample_rate
    }

    /// The block size pinned on the stream, `None` when the device chose.
    pub fn buffer_size(&self) -> Option<u32> {
        self.format.buffer_size
    }

    /// The largest block the callback can be handed — the size audio-thread
    /// buffers must be pre-allocated to.
    pub fn max_buffer_frames(&self) -> u32 {
        self.format.max_buffer_frames
    }

    pub fn channels(&self) -> u16 {
        self.format.channels
    }

    /// The output device's name, as the system calls it.
    pub fn device_name(&self) -> String {
        self.device.name().unwrap_or_else(|_| "unknown".into())
    }
}

impl Drop for CpalBackend {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // These cover the decision, not the driver: no sound card is involved.

    /// The stereo bridge: a mono device folds the pair, a wide one gets
    /// fronts and silence, and the degenerate shapes are shrugs. The
    /// bridge is what keeps a non-stereo device from bending time — the
    /// engine always sees stereo-shaped blocks, so its samples-to-frames
    /// division stays true.
    #[test]
    fn the_bridge_folds_and_spreads_without_bending_anything() {
        // Mono: centred content keeps its level.
        let stereo = [0.5, 0.5, -0.25, 0.25, 1.0, 0.0];
        let mut mono = [9.0f32; 3];
        fold_stereo_into(&stereo, &mut mono, 1);
        assert_eq!(mono, [0.5, 0.0, 0.5]);

        // Four channels: fronts carry the pair, the rest is silence, and
        // whatever was in the buffer is overwritten, not summed.
        let mut quad = [9.0f32; 12];
        fold_stereo_into(&stereo, &mut quad, 4);
        assert_eq!(&quad[0..4], &[0.5, 0.5, 0.0, 0.0]);
        assert_eq!(&quad[4..8], &[-0.25, 0.25, 0.0, 0.0]);
        assert_eq!(&quad[8..12], &[1.0, 0.0, 0.0, 0.0]);

        // Zero channels cannot happen, and also cannot panic.
        fold_stereo_into(&stereo, &mut [], 0);

        // A ragged tail (device buffer not a whole number of frames) walks
        // the whole frames and leaves the tail alone.
        let mut ragged = [9.0f32; 5];
        fold_stereo_into(&stereo, &mut ragged, 4);
        assert_eq!(&ragged[0..4], &[0.5, 0.5, 0.0, 0.0]);
        assert_eq!(ragged[4], 9.0);
    }

    /// The cue on outputs 3/4 opens the fewest outputs that have them, and
    /// leaves a device that already has them, or cannot, as it is.
    #[test]
    fn the_cue_opens_four_outputs_only_where_there_are_four() {
        assert_eq!(wide_enough(2, [2, 4, 8, 1].into_iter()), 4);
        assert_eq!(wide_enough(6, [2, 4].into_iter()), 6);
        assert_eq!(wide_enough(2, [1, 2].into_iter()), 2);
        // On Linux a mixing device's long list of widths is not believed:
        // with none, a stereo default stays stereo.
        assert!(!widths_are_real(true, "default") && !widths_are_real(true, "pipewire"));
        assert!(widths_are_real(true, "hw:CARD=U192k,DEV=0") && widths_are_real(false, "default"));
        assert_eq!(wide_enough(2, std::iter::empty()), 2);
    }

    /// A wide open that fails is tried once more as the device is, and
    /// says so; a narrow one that fails is the failure it was.
    #[test]
    fn a_wide_open_that_fails_falls_back_to_the_device_as_it_is() {
        let mut asked = Vec::new();
        let (got, fell) = wide_or_as_is(true, |w| {
            asked.push(w);
            if w { Err("busy") } else { Ok(2) }
        });
        assert_eq!((got, fell, asked), (Ok(2), true, vec![true, false]));
        let (got, fell) = wide_or_as_is(false, |_| Err::<u16, _>("gone"));
        assert_eq!((got, fell), (Err("gone"), false));
        let (got, fell) = wide_or_as_is(true, |_| Ok::<_, &str>(4));
        assert_eq!((got, fell), (Ok(4), false));
    }

    /// The device this was developed against: MacBook Pro Speakers, sitting at
    /// 48000 Hz, offering four discrete rates and blocks of 15..=4096.
    const OFFERED: [(u32, u32); 4] =
        [(44100, 44100), (48000, 48000), (88200, 88200), (96000, 96000)];
    const CORE_AUDIO: Option<(u32, u32)> = Some((15, 4096));

    // ── Sample rate ──

    /// The default, and the reason it is the default: pinning a rate on
    /// CoreAudio changes it for every other application on the machine, and
    /// launching a DAW is not consent to that.
    #[test]
    fn asking_for_nothing_follows_the_device() {
        assert_eq!(
            resolve_sample_rate(None, 48000, &OFFERED),
            (48000, Requested::Unasked)
        );
    }

    #[test]
    fn a_rate_the_device_offers_is_the_rate_we_get() {
        assert_eq!(
            resolve_sample_rate(Some(44100), 48000, &OFFERED),
            (44100, Requested::Granted)
        );
        assert_eq!(
            resolve_sample_rate(Some(96000), 48000, &OFFERED),
            (96000, Requested::Granted)
        );
    }

    /// The defect this whole path exists for: an engine built at a rate the
    /// stream is not running at.
    #[test]
    fn a_rate_the_device_refuses_falls_back_to_the_devices_own() {
        assert_eq!(
            resolve_sample_rate(Some(22050), 48000, &OFFERED),
            (48000, Requested::Refused(22050))
        );
    }

    #[test]
    fn a_device_that_lists_nothing_falls_back_to_its_default() {
        assert_eq!(
            resolve_sample_rate(Some(44100), 48000, &[]),
            (48000, Requested::Refused(44100))
        );
        assert_eq!(resolve_sample_rate(None, 48000, &[]), (48000, Requested::Unasked));
    }

    #[test]
    fn a_continuous_range_covers_the_rates_inside_it() {
        let offered = [(8000, 192_000)];
        assert_eq!(
            resolve_sample_rate(Some(44100), 48000, &offered),
            (44100, Requested::Granted)
        );
        assert_eq!(
            resolve_sample_rate(Some(300_000), 48000, &offered),
            (48000, Requested::Refused(300_000))
        );
    }

    // ── Block size ──

    #[test]
    fn asking_for_no_block_size_leaves_the_choice_to_the_device() {
        let choice = resolve_buffer_size(None, CORE_AUDIO, 1.0);
        assert_eq!(choice.request, None);
        assert_eq!(choice.status, Requested::Unasked);
        // Still has to be able to absorb whatever the device picks.
        assert_eq!(choice.max_frames, 4096);
    }

    #[test]
    fn a_block_size_in_range_is_asked_for_by_name() {
        let choice = resolve_buffer_size(Some(64), CORE_AUDIO, 1.0);
        assert_eq!(choice.request, Some(64));
        assert_eq!(choice.status, Requested::Granted);
    }

    #[test]
    fn a_block_size_out_of_range_is_clamped_and_reported() {
        let low = resolve_buffer_size(Some(4), CORE_AUDIO, 1.0);
        assert_eq!(low.request, Some(15));
        assert_eq!(low.status, Requested::Refused(4));

        let high = resolve_buffer_size(Some(99_999), CORE_AUDIO, 1.0);
        assert_eq!(high.request, Some(4096));
        assert_eq!(high.status, Requested::Refused(99_999));
    }

    #[test]
    fn we_pre_allocate_for_the_largest_block_the_device_admits_to() {
        // Asking for 64 does not mean 64 is all that can arrive: the device
        // said it may deliver up to 4096, so that is what the audio thread
        // has to be able to take without touching the allocator.
        let choice = resolve_buffer_size(Some(64), CORE_AUDIO, 1.0);
        assert_eq!(choice.max_frames, 4096);
    }

    /// Measured: asking a 48000 device for 96000 at 64 frames delivers blocks
    /// of 128. The device counts its own frames; we are handed the converted
    /// ones, and have to have room for them.
    #[test]
    fn a_rate_above_the_devices_own_widens_the_pre_allocation() {
        let choice = resolve_buffer_size(Some(64), CORE_AUDIO, 96_000.0 / 48_000.0);
        assert_eq!(choice.request, Some(64));
        assert_eq!(choice.status, Requested::Granted);
        assert_eq!(choice.max_frames, 8192);
    }

    /// A rate below the device's own gives shorter blocks, not longer ones —
    /// no reason to reserve less than the device's stated maximum for it.
    #[test]
    fn a_rate_below_the_devices_own_does_not_shrink_the_pre_allocation() {
        let choice = resolve_buffer_size(Some(64), CORE_AUDIO, 44_100.0 / 48_000.0);
        assert_eq!(choice.max_frames, 4096);
    }

    #[test]
    fn a_device_that_names_no_range_still_gets_a_bounded_pre_allocation() {
        let unasked = resolve_buffer_size(None, None, 1.0);
        assert_eq!(unasked.request, None);
        assert_eq!(unasked.status, Requested::Unasked);
        assert_eq!(unasked.max_frames, MAX_PREALLOC_FRAMES);

        // Nothing can be pinned to a range that was never named, so a size
        // that was asked for has been refused.
        let asked = resolve_buffer_size(Some(64), None, 1.0);
        assert_eq!(asked.request, None);
        assert_eq!(asked.status, Requested::Refused(64));
    }

    #[test]
    fn a_preposterous_maximum_does_not_become_a_preposterous_allocation() {
        let choice = resolve_buffer_size(Some(64), Some((15, u32::MAX)), 4.0);
        assert_eq!(choice.request, Some(64));
        assert_eq!(choice.max_frames, MAX_PREALLOC_FRAMES);

        let unasked = resolve_buffer_size(None, Some((15, u32::MAX)), 4.0);
        assert_eq!(unasked.max_frames, MAX_PREALLOC_FRAMES);
    }

    #[test]
    fn a_nonsense_rate_scale_falls_back_to_no_scaling() {
        for scale in [f64::NAN, 0.0, -1.0, f64::NEG_INFINITY] {
            let choice = resolve_buffer_size(Some(64), CORE_AUDIO, scale);
            assert_eq!(choice.max_frames, 4096, "scale {scale}");
        }
    }

    #[test]
    fn the_pre_allocation_is_never_smaller_than_the_block_we_asked_for() {
        // A device demanding blocks larger than our own cap still gets buffers
        // big enough for them.
        let choice = resolve_buffer_size(Some(16384), Some((16384, 16384)), 1.0);
        assert_eq!(choice.request, Some(16384));
        assert!(choice.max_frames >= 16384);
    }

    #[test]
    fn a_nonsense_range_is_treated_as_no_range() {
        let choice = resolve_buffer_size(Some(64), Some((4096, 15)), 1.0);
        assert_eq!(choice.request, None);
        assert_eq!(choice.status, Requested::Refused(64));
    }

    // ── What the player is told ──

    fn format(rate: Requested, block: Requested, pinned: Option<u32>) -> StreamFormat {
        StreamFormat {
            sample_rate: 48000,
            buffer_size: pinned,
            max_buffer_frames: 4096,
            channels: 2,
            sample_rate_request: rate,
            buffer_size_request: block,
        }
    }

    /// Following the device is the ordinary case and is not news. The old
    /// wording would have printed "gave 48000Hz (asked for 48000Hz)" on every
    /// launch, which trains people to ignore the line that matters.
    #[test]
    fn following_the_device_says_nothing() {
        assert!(format(Requested::Unasked, Requested::Unasked, None)
            .divergence_notice()
            .is_none());
    }

    #[test]
    fn getting_what_was_asked_for_says_nothing() {
        assert!(format(Requested::Granted, Requested::Granted, Some(64))
            .divergence_notice()
            .is_none());
    }

    #[test]
    fn a_refused_rate_is_reported_with_both_numbers() {
        let notice = format(Requested::Refused(22050), Requested::Granted, Some(64))
            .divergence_notice()
            .expect("a silent divergence is the bug");
        assert!(notice.contains("48000"), "{notice}");
        assert!(notice.contains("22050"), "{notice}");
        assert!(!notice.contains("frame"), "no block size was refused: {notice}");
    }

    #[test]
    fn a_refused_block_size_is_reported_on_its_own() {
        let notice = format(Requested::Unasked, Requested::Refused(4), Some(15))
            .divergence_notice()
            .expect("a clamp the player did not ask for is news");
        assert!(notice.contains("15-frame"), "{notice}");
        assert!(notice.contains("asked for 4"), "{notice}");
        assert!(!notice.contains("Hz"), "the rate was never asked for: {notice}");
    }

    #[test]
    fn two_refusals_are_reported_together() {
        let notice = format(Requested::Refused(22050), Requested::Refused(4), Some(15))
            .divergence_notice()
            .unwrap();
        assert!(notice.contains("22050") && notice.contains("asked for 4"), "{notice}");
    }

    #[test]
    fn a_block_size_refused_outright_still_reads_sensibly() {
        let notice = format(Requested::Unasked, Requested::Refused(64), None)
            .divergence_notice()
            .unwrap();
        assert!(notice.contains("asked for 64"), "{notice}");
    }
}
