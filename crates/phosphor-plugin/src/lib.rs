//! Plugin API definitions for Phosphor.
//!
//! This crate defines the trait that all plugins (instruments, effects,
//! analyzers) must implement. Built-in DSP and third-party plugins
//! use the same interface — no special casing.

use std::fmt;

pub mod curve;
pub mod fnv;
pub mod modtap;
pub mod pad_tap;
pub mod routed;
pub mod sample;
pub mod sends;
pub mod wavetable;

/// Plugin category — determines where it appears in the UI and how it's routed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub enum PluginCategory {
    /// Generates audio from MIDI input (synths, samplers).
    Instrument,
    /// Processes audio (filters, delays, reverbs, compressors).
    Effect,
    /// Reads audio for display (spectrum analyzer, oscilloscope).
    Analyzer,
    /// Utility (gain, panner, test tone generator).
    Utility,
}

impl fmt::Display for PluginCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Instrument => write!(f, "Instrument"),
            Self::Effect => write!(f, "Effect"),
            Self::Analyzer => write!(f, "Analyzer"),
            Self::Utility => write!(f, "Utility"),
        }
    }
}

/// Metadata about a plugin.
#[derive(Debug, Clone)]
pub struct PluginInfo {
    pub name: String,
    pub version: String,
    pub author: String,
    pub category: PluginCategory,
}

/// A MIDI event with a sample-accurate offset within the current buffer.
#[derive(Debug, Clone, Copy)]
pub struct MidiEvent {
    /// Sample offset within the buffer (0 = start of buffer).
    pub sample_offset: u32,
    /// MIDI status byte.
    pub status: u8,
    /// First data byte.
    pub data1: u8,
    /// Second data byte.
    pub data2: u8,
}

/// Where the song is, for the block about to be rendered: what a plugin
/// that syncs to the host — an arpeggiator, a tempo-locked LFO, a delay set
/// in note values — needs to know.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransportInfo {
    /// The tempo at the start of the block, through any changes the song has.
    pub tempo_bpm: f64,
    pub playing: bool,
    /// The song position at the start of the block, in quarter notes.
    pub beats: f64,
    /// The same position in seconds.
    pub seconds: f64,
    /// The bar the block starts in, from zero, and where it began, in
    /// quarter notes.
    pub bar: i64,
    pub bar_beats: f64,
    /// The time signature in force at the start of the block: `beats_per_bar`
    /// notes of value `1 / beat_unit` to the bar.
    pub beats_per_bar: u8,
    pub beat_unit: u8,
}

impl TransportInfo {
    /// The same song, `seconds` further on: where a piece of a block that
    /// starts that far in begins.
    #[must_use]
    pub fn ahead(&self, seconds: f64) -> Self {
        Self { seconds: self.seconds + seconds, beats: self.beats + seconds * self.tempo_bpm / 60.0, ..*self }
    }
}

impl Default for TransportInfo {
    /// Stopped at the top of a 4/4 song at 120.
    fn default() -> Self {
        Self { tempo_bpm: 120.0, playing: false, beats: 0.0, seconds: 0.0, bar: 0, bar_beats: 0.0, beats_per_bar: 4, beat_unit: 4 }
    }
}

/// Parameter descriptor for plugin parameters.
#[derive(Debug, Clone)]
pub struct ParameterInfo {
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: String,
}

/// The core plugin trait. Every synth, effect, and utility implements this.
pub trait Plugin: Send {
    /// Plugin metadata.
    fn info(&self) -> PluginInfo;

    /// Called once when the plugin is loaded. Preallocate everything here.
    fn init(&mut self, sample_rate: f64, max_buffer_size: usize);

    /// Process audio. Called from the audio thread — must be real-time safe.
    ///
    /// - `inputs`: input audio buffers (one slice per channel). Empty for instruments.
    /// - `outputs`: output audio buffers to write into (one slice per channel).
    /// - `midi_events`: MIDI events for this buffer, sorted by `sample_offset`.
    fn process(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        midi_events: &[MidiEvent],
    );

    /// [`Plugin::process`], and beside the mix each pad `taps` asks for on
    /// its own — what a compressor keyed off one pad of this instrument
    /// hears (see [`pad_tap`]). Called only while some pad is asked for;
    /// every other block is a plain `process`.
    ///
    /// The default renders the mix and leaves the taps silent: an
    /// instrument with no pads has none to give. Real-time contract is
    /// `process`'s — the taps arrive cleared and sized, and only `add`
    /// and `scale` are called on them.
    fn process_with_taps(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        midi_events: &[MidiEvent],
        _taps: &mut pad_tap::PadTaps,
    ) {
        self.process(inputs, outputs, midi_events);
    }

    /// Number of parameters this plugin exposes.
    fn parameter_count(&self) -> usize;

    /// Get info about a parameter.
    fn parameter_info(&self, index: usize) -> Option<ParameterInfo>;

    /// Get current parameter value (0.0..1.0 normalized).
    fn get_parameter(&self, index: usize) -> f32;

    /// Set parameter value. Clamped to 0.0..1.0.
    fn set_parameter(&mut self, index: usize, value: f32);

    /// Move control `index` to `value` for now, on behalf of an LFO: the
    /// setting the player chose stays theirs, and the LFO moves the sound
    /// around it. The same as [`Plugin::set_parameter`] for an instrument
    /// whose own copy of its controls nothing reads back — every built-in.
    /// A hosted plugin keeps its setting and sends a modulation where its
    /// standard has one.
    fn modulate_parameter(&mut self, index: usize, value: f32) {
        self.set_parameter(index, value);
    }

    /// Reset internal state (clear delay lines, reset envelopes, etc).
    fn reset(&mut self);

    /// Whether the instrument is at rest: a block with no events would put
    /// out nothing but zeros and leave every part of it as it was, but for
    /// what [`Plugin::rest`] moves on in just the same way. The mix then
    /// calls `rest` in place of `process`, so an instrument waiting for its
    /// next note costs next to nothing and plays that note to the sample as
    /// if it had run all along.
    ///
    /// Asked before every block without events, so it must be cheap. The
    /// default, `false`, is always right: the instrument simply runs.
    fn at_rest(&self) -> bool {
        false
    }

    /// Stand in for `process` over `frames` frames of silence while
    /// [`Plugin::at_rest`] says so: whatever keeps turning with nothing
    /// sounding — an organ's tonewheels — moves on exactly as `process`
    /// would have moved it. Real-time, like `process`.
    fn rest(&mut self, _frames: usize) {}

    /// Where the song is, told just before each [`Plugin::process`]. A
    /// default no-op: the built-in instruments are told the tempo another
    /// way, and only a hosted plugin passes this on.
    fn transport(&mut self, _transport: &TransportInfo) {}

    /// Samples of delay this instrument adds between a note and its sound.
    /// Zero for everything built in.
    fn latency(&self) -> usize {
        0
    }

    /// The mix is done with this instrument: called on the audio thread
    /// before it is sent away to be dropped, for whatever must stop there —
    /// a hosted plugin's processing. A no-op for every instrument built in.
    fn release(&mut self) {}

    /// Hand a sampler one pad's configuration and layers. A default no-op,
    /// because most instruments have no notion of a pad.
    ///
    /// Real-time contract: the implementation copies into storage it
    /// already owns — the `Arc` clones inside the layers are refcount
    /// increments, and the `Arc`s it replaces drop as refcount decrements,
    /// because the caller's side retains a reference to every buffer it
    /// has ever sent (see the ownership contract in [`sample`]).
    fn set_sampler_pad(
        &mut self,
        _pad: u8,
        _config: &sample::PadConfig,
        _layers: &[sample::PadLayer],
    ) {
    }

    /// Audition exactly one layer, or `None` to stop auditioning.
    ///
    /// The UI's way of making a sound without playing a note: the trim
    /// strip's nudges, the layer list's cursor. Whatever answers this plays
    /// outside the pad map's voice accounting — it must not steal a voice
    /// from the kit, be stolen from by one, or count toward poly or a choke
    /// group, because it is the player listening rather than playing.
    ///
    /// Real-time contract is [`Plugin::set_sampler_pad`]'s: the `Arc` inside
    /// the layer is cloned into storage the implementation already owns, and
    /// the one it replaces drops as a refcount decrement.
    fn set_sampler_preview(&mut self, _preview: Option<&sample::PreviewLayer>) {}

    /// Give a sampler the one child instrument its phrase layers play
    /// through, or `None` to take it away.
    ///
    /// One child per sampler, not one per pad: every phrase on every pad
    /// sounds through this instrument, so it is rendered once per block
    /// however many phrases are running.
    ///
    /// Real-time contract: the child arrives started — built and `init`ed
    /// on the sending side at the engine's rate and largest block, as an
    /// instrument is — so taking it is a pointer move. The child it
    /// replaces is handed back rather than dropped, so the caller can send
    /// it home to be freed off the audio thread. An instrument with no
    /// notion of a child hands back the one it was given.
    fn set_sampler_child(&mut self, child: Option<Box<dyn Plugin>>) -> Option<Box<dyn Plugin>> {
        child
    }

    /// Turn one control on a sampler's child instrument.
    ///
    /// The child arrives from [`Plugin::set_sampler_child`] at its own
    /// defaults, and a phrase has to sound like the thing it was played on,
    /// so the panel follows it across one control at a time — the same
    /// recipe `SetInstrument` and its parameter block already use for a
    /// track. Real-time contract: a clamp and a store inside an instrument
    /// that already exists, which is why nothing here is charged the
    /// allocator's rate.
    fn set_sampler_child_param(&mut self, _index: usize, _value: f32) {}

    /// Give oscillator `osc` of a wavetable instrument the table it plays.
    ///
    /// Real-time contract: the table arrives built — every level of every
    /// frame worked out on the sending side — so taking it is a pointer
    /// move. The table it replaces is handed back rather than dropped (the
    /// instrument may keep the one it is fading out until the next swap),
    /// so the caller can send it home to be freed off the audio thread. An
    /// instrument with no oscillator `osc` hands back the one it was given.
    fn set_wavetable(
        &mut self,
        _osc: usize,
        table: std::sync::Arc<wavetable::Wavetable>,
    ) -> Option<std::sync::Arc<wavetable::Wavetable>> {
        Some(table)
    }

    /// Give an instrument with a modulation matrix the tap it publishes its
    /// live modulation into (see [`modtap`]).
    ///
    /// Real-time contract is [`Plugin::set_wavetable`]'s: a pointer moved
    /// in, and the tap it replaces handed back to be freed by the caller,
    /// off the audio thread. An instrument with no matrix hands back the
    /// one it was given.
    fn set_mod_tap(&mut self, tap: std::sync::Arc<modtap::ModTap>) -> Option<std::sync::Arc<modtap::ModTap>> {
        Some(tap)
    }

    /// Give an instrument with drawable LFOs their curves, one an LFO.
    ///
    /// Real-time contract is [`Plugin::set_wavetable`]'s: a pointer moved
    /// in, the curves it replaces handed back to be freed by the caller.
    /// An instrument with no such LFOs, or a different number of them,
    /// hands back the ones it was given.
    fn set_lfo_curves(&mut self, curves: std::sync::Arc<[curve::Curve]>) -> Option<std::sync::Arc<[curve::Curve]>> {
        Some(curves)
    }

    /// Hand a sampler one pad's phrase layers, whole.
    ///
    /// Real-time contract is [`Plugin::set_sampler_pad`]'s: the `Arc` inside
    /// each phrase is cloned into fixed storage the implementation already
    /// owns, and the ones it replaces drop as refcount decrements, because
    /// the caller retains a reference to every event list it has sent (see
    /// the ownership contract in [`sample`]).
    fn set_sampler_phrases(&mut self, _pad: u8, _phrases: &[sample::PadPhrase]) {}

    /// What the last [`Plugin::process`] sent on to hardware synths, with
    /// where each event goes (see [`routed`]). Empty for every instrument
    /// that makes all its sound itself, which is all but a Dream Synth with
    /// a hardware layer. Read by the mixer right after the block, never
    /// kept.
    fn routed_midi(&self) -> &[routed::RoutedEvent] {
        &[]
    }

    /// What the last [`Plugin::process`] sent on to the song's returns
    /// itself (see [`sends`]): a Dream patch whose layers have sends of
    /// their own. `None` for every other instrument. Read by the mixer
    /// right after the block, never kept.
    fn send_feeds(&self) -> Option<&sends::SendFeeds> {
        None
    }

    /// Add what this instrument's parts sent on this block into `feeds`,
    /// at a gain gliding from `from` to `to`: how a Dream patch's layers
    /// reach the host that holds it, a patch ringing out at its fade.
    fn mix_sends(&mut self, _feeds: &mut sends::SendFeeds, _from: f32, _to: f32) {}

    /// One control of an effect inside the instrument — effect `slot` of
    /// part `part`, in the effect's own unit: a Dream layer's own insert.
    /// Real-time: a store into an effect that already exists.
    fn set_part_effect_param(&mut self, _part: usize, _slot: usize, _param: usize, _value: f32) {}

    /// Throw the bypass of effect `slot` of part `part`.
    fn set_part_effect_bypass(&mut self, _part: usize, _slot: usize, _bypass: bool) {}

    /// Hold `tap` — the engine's listener on part `part`'s effects, while
    /// its panel is open — or none, handing back the one held before. An
    /// instrument with no parts holds nothing and hands `tap` back.
    /// Real-time: a box moves, none is made or freed.
    fn swap_part_tap(&mut self, _part: usize, tap: Option<PartTap>) -> Option<PartTap> {
        tap
    }
}

/// The engine's listener on a part's effects, as an instrument holds it:
/// a type this crate does not name, which the part's own chain knows.
pub type PartTap = Box<dyn std::any::Any + Send>;

/// Clamp a parameter value to the valid range.
#[inline]
pub fn clamp_parameter(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_parameter_bounds() {
        assert_eq!(clamp_parameter(0.5), 0.5);
        assert_eq!(clamp_parameter(-1.0), 0.0);
        assert_eq!(clamp_parameter(2.0), 1.0);
        assert_eq!(clamp_parameter(0.0), 0.0);
        assert_eq!(clamp_parameter(1.0), 1.0);
    }

    #[test]
    fn clamp_parameter_nan_handling() {
        // NaN.clamp returns NaN in Rust — we should be aware of this
        let result = clamp_parameter(f32::NAN);
        assert!(result.is_nan(), "NaN input produces NaN — callers must validate");
    }

    #[test]
    fn plugin_category_display() {
        assert_eq!(format!("{}", PluginCategory::Instrument), "Instrument");
        assert_eq!(format!("{}", PluginCategory::Effect), "Effect");
    }

    #[test]
    fn midi_event_is_copy() {
        let event = MidiEvent {
            sample_offset: 0,
            status: 0x90,
            data1: 60,
            data2: 100,
        };
        let copy = event;
        assert_eq!(copy.status, event.status);
    }
}
