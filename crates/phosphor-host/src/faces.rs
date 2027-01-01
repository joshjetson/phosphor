//! A loaded plugin, wearing the shape the engine already knows: an
//! instrument ([`PluginInstrument`], a [`phosphor_plugin::Plugin`]) or an
//! insert effect ([`PluginEffect`], a [`phosphor_core::fx::Effect`]).
//!
//! One core behind both. The engine needs no idea that either is anything
//! but one of its own: it calls `process` on the audio thread, `set_parameter`
//! between blocks, and drops the box when the slot is emptied — and that
//! drop sends the plugin home to be put away (see [`crate::live`]).
//!
//! Neither face activates or initialises anything: the plugin was activated
//! at home, at the rate and block size the engine runs at, before the box
//! was sent. `init` only checks that the engine is still running at that
//! rate, and if it is not, stays silent rather than playing out of tune; a
//! longer block than it was activated for is played in pieces.

use phosphor_core::fx::{Effect, FxContext, FxParamInfo};
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo, TransportInfo};

use crate::core::Core;
use crate::live::{AudioConfig, ParamDesc};

/// The last plugin found made for another rate than the engine runs at: its
/// rate and the engine's, packed in one word so the audio thread can note
/// it without a lock. Zero when there is nothing to say.
static MISMATCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A plugin that stays silent because it was made for another rate: its
/// rate and the engine's, once, for the screen to say.
#[must_use]
pub fn rate_mismatch() -> Option<(u32, u32)> {
    let packed = MISMATCH.swap(0, std::sync::atomic::Ordering::Relaxed);
    (packed != 0).then_some(((packed >> 32) as u32, packed as u32))
}

/// What both faces share: the core, the controls' ranges, and whether the
/// engine is running at the rate the plugin was activated for.
struct Hosted {
    core: Core,
    params: Vec<ParamDesc>,
    rate: f64,
    max_block: usize,
    latency: usize,
    /// The engine's rate does not match the plugin's: silent.
    wrong_rate: bool,
    /// One piece's notes, when a block longer than the plugin was activated
    /// for is played in pieces. Sized at load, never grown.
    piece_midi: Vec<MidiEvent>,
}

impl Hosted {
    fn new(core: Core, params: Vec<ParamDesc>, latency: u32, config: AudioConfig) -> Self {
        Self {
            core,
            params,
            rate: config.sample_rate,
            max_block: config.max_block.max(1),
            latency: latency as usize,
            wrong_rate: false,
            piece_midi: Vec::with_capacity(crate::core::EVENTS),
        }
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.wrong_rate = (sample_rate - self.rate).abs() > 0.5;
        if self.wrong_rate {
            // Said on the screen as well as in the log: noted here, where
            // nothing may be allocated, and read by `rate_mismatch`.
            MISMATCH.store(
                (self.rate as u64) << 32 | sample_rate as u64,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }

    /// Whether the plugin may rest this block: at its own word (see
    /// `Core::asleep`), or while it plays nothing at all, at the wrong rate.
    fn at_rest(&self) -> bool {
        self.wrong_rate || self.core.asleep()
    }

    /// `frames` frames rested through, for a plugin that is running.
    fn rest(&mut self, frames: usize) {
        if !self.wrong_rate {
            self.core.sleep(frames);
        }
    }

    /// One block through the plugin. A block longer than the plugin was
    /// activated for — a device that hands over more than it promised, or a
    /// render's larger blocks through a plugin built for playback — is
    /// played in pieces of what it was activated for, each with its own
    /// notes and the transport moved on to where the piece starts.
    fn run(&mut self, effect: bool, (left, right): (&mut [f32], &mut [f32]), midi: &[MidiEvent], transport: &TransportInfo) {
        let frames = left.len().min(right.len());
        if frames <= self.max_block {
            self.core.run(effect, (left, right), midi, transport);
            return;
        }
        let mut start = 0;
        while start < frames {
            let end = (start + self.max_block).min(frames);
            self.piece_midi.clear();
            let room = self.piece_midi.capacity();
            for event in midi.iter().filter(|e| (start..end).contains(&(e.sample_offset as usize))).take(room) {
                self.piece_midi.push(MidiEvent { sample_offset: event.sample_offset - start as u32, ..*event });
            }
            let piece = transport.ahead(start as f64 / self.rate);
            self.core.run(effect, (&mut left[start..end], &mut right[start..end]), &self.piece_midi, &piece);
            start = end;
        }
    }
}

/// A hosted instrument.
pub struct PluginInstrument {
    hosted: Hosted,
    /// The panel's 0–1 values, mirrored so `get_parameter` can answer.
    values: Vec<f32>,
    transport: TransportInfo,
}

impl PluginInstrument {
    pub(crate) fn new(core: Core, params: Vec<ParamDesc>, latency: u32, config: AudioConfig) -> Self {
        let values = params.iter().map(|p| p.normalise(p.default)).collect();
        Self { hosted: Hosted::new(core, params, latency, config), values, transport: TransportInfo::default() }
    }
}

impl Plugin for PluginInstrument {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "plugin".to_string(),
            version: String::new(),
            author: String::new(),
            category: PluginCategory::Instrument,
        }
    }

    fn init(&mut self, sample_rate: f64, max_buffer_size: usize) {
        self.hosted.init(sample_rate, max_buffer_size);
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        let [left, right, ..] = outputs else {
            return;
        };
        if self.hosted.wrong_rate {
            left.fill(0.0);
            right.fill(0.0);
            return;
        }
        self.hosted.run(false, (left, right), midi_events, &self.transport);
    }

    fn at_rest(&self) -> bool {
        self.hosted.at_rest()
    }

    fn rest(&mut self, frames: usize) {
        self.hosted.rest(frames);
    }

    fn parameter_count(&self) -> usize {
        self.hosted.params.len()
    }

    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        let p = self.hosted.params.get(index)?;
        Some(ParameterInfo { name: p.name.clone(), min: 0.0, max: 1.0, default: p.normalise(p.default), unit: String::new() })
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        let (Some(slot), Some(param)) = (self.values.get_mut(index), self.hosted.params.get(index)) else { return };
        *slot = value.clamp(0.0, 1.0);
        self.hosted.core.queue(index, param.plain(*slot));
    }

    /// Heard at `value`, the panel's own setting kept: the knob the player
    /// set is what `get_parameter` answers and what the swing is around.
    fn modulate_parameter(&mut self, index: usize, value: f32) {
        let (Some(&set), Some(param)) = (self.values.get(index), self.hosted.params.get(index)) else { return };
        self.hosted.core.modulate(index, param.plain(value), param.plain(set));
    }

    fn reset(&mut self) {
        self.hosted.core.reset();
    }

    fn release(&mut self) {
        self.hosted.core.release();
    }

    fn transport(&mut self, transport: &TransportInfo) {
        self.transport = *transport;
    }

    fn latency(&self) -> usize {
        self.hosted.latency
    }
}

/// A hosted insert effect. Its controls are in the plugin's own units, as
/// every effect's are.
pub struct PluginEffect {
    hosted: Hosted,
    values: Vec<f32>,
}

impl PluginEffect {
    pub(crate) fn new(core: Core, params: Vec<ParamDesc>, latency: u32, config: AudioConfig) -> Self {
        let values = params.iter().map(|p| p.default as f32).collect();
        Self { hosted: Hosted::new(core, params, latency, config), values }
    }
}

impl Effect for PluginEffect {
    fn name(&self) -> &'static str {
        "plugin"
    }

    fn init(&mut self, sample_rate: f64, max_buffer_size: usize) {
        self.hosted.init(sample_rate, max_buffer_size);
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        if self.hosted.wrong_rate {
            return;
        }
        // In place: the core copies the block into its own input port before
        // it writes the plugin's output back over it.
        self.hosted.run(true, (left, right), &[], &ctx.transport);
    }

    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.hosted.at_rest()
    }

    fn rest(&mut self, frames: usize, _ctx: &FxContext<'_>) {
        self.hosted.rest(frames);
    }

    fn reset(&mut self) {
        self.hosted.core.reset();
    }

    fn release(&mut self) {
        self.hosted.core.release();
    }

    fn parameter_count(&self) -> usize {
        self.hosted.params.len()
    }

    /// `None`: a plugin's control names are not `'static`, so the panel
    /// reads them from the registry instead.
    fn parameter_info(&self, _index: usize) -> Option<FxParamInfo> {
        None
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        let (Some(slot), Some(param)) = (self.values.get_mut(index), self.hosted.params.get(index)) else { return };
        let plain = f64::from(value).clamp(param.min.min(param.max), param.max.max(param.min));
        *slot = plain as f32;
        self.hosted.core.queue(index, plain);
    }

    /// Heard at `value`, in its own units, the setting kept — as the
    /// instrument's face does.
    fn modulate_parameter(&mut self, index: usize, value: f32) {
        let (Some(&set), Some(param)) = (self.values.get(index), self.hosted.params.get(index)) else { return };
        let plain = f64::from(value).clamp(param.min.min(param.max), param.max.max(param.min));
        self.hosted.core.modulate(index, plain, f64::from(set));
    }

    fn latency(&self) -> usize {
        self.hosted.latency
    }
}
