//! One Dream Synth patch: its layers, mixed.
//!
//! The host hands it each layer's events on that layer's MIDI channel —
//! channel 0 for the first layer, 1 for the second — already zoned and
//! transposed. Each layer plays into buffers of its own (see `layers`),
//! and the patch sums them at the layer's level and pan, and sends each on
//! to the song's returns at the layer's own send levels: after its
//! effects, its level and its pan, as a console's post-fader send. A
//! hardware layer has no instrument: its events are listed, with its
//! route, for the mixer's MIDI out.

use phosphor_plugin::routed::RoutedEvent;
use phosphor_plugin::sends::SendFeeds;
use phosphor_plugin::{MidiEvent, ParameterInfo, PartTap, Plugin, PluginCategory, PluginInfo, TransportInfo};

use super::fields::{self, Extra, Field, BLOCK};
use super::layers::{Layer, LayerSpec, RESTING_SECONDS};
use super::{EVENT_ROOM, MAX_LAYERS};
use crate::fx::tap::FxTap;
use crate::fx::{FxContext, FxScratch, MAX_RETURNS};

/// One patch's layers, mixed.
pub struct LayerSet {
    layers: Vec<Layer>,
    params: [f32; BLOCK],
    routed: Vec<RoutedEvent>,
    /// [`RESTING_SECONDS`] in frames at the engine's rate.
    rest_after: usize,
    /// What the layers' effects are told of the song, as the host was told
    /// it before the block.
    sample_rate: f32,
    transport: TransportInfo,
    /// The dry copy a bypass crossfade in a layer's chain borrows: one for
    /// every layer, as they run one after another.
    scratch: FxScratch,
    /// Whether a block has been played. The host tells a patch its levels
    /// and sends as it arrives; its first block starts on them rather than
    /// gliding there from where a patch is made.
    started: bool,
    /// The engine's listener on one layer's effects, lent by the host for
    /// the block (see `DreamHost`).
    tap: Option<(usize, PartTap)>,
}

impl LayerSet {
    /// A patch of `specs`, at most [`MAX_LAYERS`] of them — any more are
    /// ignored. Built off the audio thread: this is where its event lists
    /// are sized.
    #[must_use]
    pub fn new(specs: Vec<LayerSpec>) -> Self {
        let layers = specs.into_iter().take(MAX_LAYERS).map(Layer::new).collect();
        let mut set = Self {
            layers,
            params: fields::defaults(),
            routed: Vec::with_capacity(EVENT_ROOM * MAX_LAYERS),
            rest_after: 48_000,
            sample_rate: 48_000.0,
            transport: TransportInfo::default(),
            scratch: FxScratch::new(0),
            started: false,
            tap: None,
        };
        for layer in 0..set.layers.len() {
            set.retarget(layer);
            let l = &mut set.layers[layer];
            l.gain = l.target;
            l.send = l.send_to;
        }
        set
    }

    /// How many layers the patch has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Work out layer `layer`'s gains from its level, pan and mute, and its
    /// sends.
    fn retarget(&mut self, layer: usize) {
        let value = |field: Field| field.decode(self.params[fields::index(layer, field)]);
        let target = if value(Field::Mute) != 0 {
            (0.0, 0.0)
        } else {
            let level = 10f32.powf(value(Field::Db) as f32 / 20.0);
            let (l, r) = crate::fx::pan_gains(value(Field::Pan) as f32 / 50.0);
            (level * l, level * r)
        };
        let sends: [f32; MAX_RETURNS] = std::array::from_fn(|slot| {
            let gain = self.params[fields::send(layer, slot)];
            if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0) }
        });
        if let Some(l) = self.layers.get_mut(layer) {
            l.target = target;
            l.send_to = sends;
        }
    }
}

impl Plugin for LayerSet {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "Dream patch".into(), version: String::new(), author: String::new(), category: PluginCategory::Instrument }
    }

    fn init(&mut self, sample_rate: f64, max_buffer_size: usize) {
        self.rest_after = (sample_rate * RESTING_SECONDS) as usize;
        self.sample_rate = sample_rate as f32;
        if self.layers.iter().any(Layer::has_effects) {
            self.scratch = FxScratch::new(max_buffer_size);
        }
        for layer in &mut self.layers {
            layer.start(sample_rate, max_buffer_size);
        }
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        let frames = outputs.first().map_or(0, |o| o.len());
        for out in outputs.iter_mut() {
            out.fill(0.0);
        }
        if !std::mem::replace(&mut self.started, true) {
            for layer in &mut self.layers {
                layer.gain = layer.target;
                layer.send = layer.send_to;
            }
        }
        self.routed.clear();
        for layer in &mut self.layers {
            layer.events.clear();
        }
        for ev in midi_events {
            let Some(layer) = self.layers.get_mut(usize::from(ev.status & 0x0F)) else { continue };
            let event = MidiEvent { status: ev.status & 0xF0, ..*ev };
            match layer.route {
                Some(route) if self.routed.len() < self.routed.capacity() => {
                    self.routed.push(RoutedEvent { route, event });
                }
                _ if layer.events.len() < layer.events.capacity() => layer.events.push(event),
                _ => {}
            }
        }
        let rest_after = self.rest_after;
        let ctx = FxContext {
            sample_rate: self.sample_rate,
            tempo_bpm: self.transport.tempo_bpm as f32,
            playing: self.transport.playing,
            transport: self.transport,
            key: None,
            // A layer's effects hear no chord track: the instrument is
            // handed none.
            ..FxContext::bare(self.sample_rate)
        };
        for (at, layer) in self.layers.iter_mut().enumerate() {
            let frames = frames.min(layer.left.len());
            // The listener in this layer's chain while it plays, if it is
            // this layer's: a box's pointer moved in and out, nothing freed.
            let lent = match self.tap.take() {
                Some((part, tap)) if part == at => match tap.downcast::<FxTap>() {
                    Ok(tap) => {
                        // A layer's chain holds no tap of its own, so
                        // nothing comes back to drop.
                        let _none = layer.chain.set_tap(Some(tap));
                        Some(part)
                    }
                    Err(tap) => {
                        self.tap = Some((part, tap));
                        None
                    }
                },
                other => {
                    self.tap = other;
                    None
                }
            };
            let played = layer.play(frames, rest_after, &ctx, &mut self.scratch);
            if let Some(part) = lent {
                self.tap = layer.chain.set_tap(None).map(|tap| (part, tap as PartTap));
            }
            if !played {
                continue;
            }
            // The gain glides from where it was to where it is going
            // across the block, so a level or pan turned while a chord
            // rings never clicks. It is put on the layer's own buffers as
            // they are summed, so its sends take it after its level and
            // pan.
            let step = 1.0 / frames.max(1) as f32;
            let (from, to) = (layer.gain, layer.target);
            let (left, right) = (&mut layer.left[..frames], &mut layer.right[..frames]);
            if let [out_l, out_r, ..] = outputs {
                for i in 0..frames {
                    let t = (i + 1) as f32 * step;
                    left[i] *= from.0 + (to.0 - from.0) * t;
                    right[i] *= from.1 + (to.1 - from.1) * t;
                    out_l[i] += left[i];
                    out_r[i] += right[i];
                }
            }
            layer.gain = to;
        }
    }

    fn parameter_count(&self) -> usize {
        BLOCK
    }

    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        fields::info(index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// Only level, pan, mute and the sends mean anything here; the zones
    /// and the holds are the host's. The whole block is kept so the two
    /// always agree.
    fn set_parameter(&mut self, index: usize, value: f32) {
        let Some(stored) = self.params.get_mut(index) else { return };
        *stored = phosphor_plugin::clamp_parameter(value);
        match (fields::of_index(index), fields::extra_of(index)) {
            (Some((layer, Field::Db | Field::Pan | Field::Mute)), _) | (_, Some(Extra::Send(layer, _))) => self.retarget(layer),
            _ => {}
        }
    }

    fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.reset();
        }
        self.routed.clear();
    }

    fn transport(&mut self, transport: &TransportInfo) {
        self.transport = *transport;
        for plugin in self.layers.iter_mut().filter_map(|l| l.plugin.as_mut()) {
            plugin.transport(transport);
        }
    }

    fn release(&mut self) {
        for layer in &mut self.layers {
            if let Some(plugin) = layer.plugin.as_mut() {
                plugin.release();
            }
            layer.chain.release();
        }
    }

    fn routed_midi(&self) -> &[RoutedEvent] {
        &self.routed
    }

    /// Each layer that played this block, into the returns it sends to:
    /// its sound after its effects, level and pan, at its send levels, the
    /// whole at `from`..`to` — the host's fade for a patch ringing out.
    /// Eight comparisons a layer for a layer that sends nowhere.
    fn mix_sends(&mut self, feeds: &mut SendFeeds, from: f32, to: f32) {
        for layer in self.layers.iter_mut().filter(|l| l.sounded) {
            let frames = layer.left.len().min(layer.right.len());
            for slot in 0..MAX_RETURNS {
                let (a, b) = (layer.send[slot], layer.send_to[slot]);
                if a > 0.0 || b > 0.0 {
                    feeds.add(slot, &layer.left[..frames], &layer.right[..frames], a * from, b * to);
                }
            }
            layer.send = layer.send_to;
        }
    }

    fn set_part_effect_param(&mut self, part: usize, slot: usize, param: usize, value: f32) {
        if let Some(layer) = self.layers.get_mut(part) {
            layer.chain.set_parameter(slot, param, value);
        }
    }

    fn set_part_effect_bypass(&mut self, part: usize, slot: usize, bypass: bool) {
        if let Some(layer) = self.layers.get_mut(part) {
            layer.chain.set_bypass(slot, bypass);
        }
    }

    /// A layer this patch has takes the listener; one it lacks hands it
    /// back.
    fn swap_part_tap(&mut self, part: usize, tap: Option<PartTap>) -> Option<PartTap> {
        if tap.is_some() && part >= self.layers.len() {
            return tap;
        }
        std::mem::replace(&mut self.tap, tap.map(|tap| (part, tap))).map(|(_, tap)| tap)
    }
}
