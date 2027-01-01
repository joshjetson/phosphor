//! One Dream Synth patch: its layers' instruments, mixed.
//!
//! The host hands it each layer's events on that layer's MIDI channel —
//! channel 0 for the first layer, 1 for the second — already zoned and
//! transposed. Each instrument plays into buffers of its own, and the
//! patch sums them at the layer's level and pan. A hardware layer has no
//! instrument: its events are listed, with its route, for the mixer's MIDI
//! out.
//!
//! Real-time: every buffer and event list is sized before the patch
//! reaches the audio thread — the lists when it is made, the buffers in
//! `init`, which runs on the sending side — and `process` only fills them.

use phosphor_plugin::routed::{MidiRoute, RoutedEvent};
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo, TransportInfo};

use super::fields::{self, Field, PARAMS};
use super::{EVENT_ROOM, MAX_LAYERS};

/// What one layer of a patch is made from, as the front end builds it.
pub struct LayerSpec {
    /// The instrument, not yet started; `None` for a hardware layer, or a
    /// sound this build cannot make (kept silent so the layers keep their
    /// numbers).
    pub plugin: Option<Box<dyn Plugin + Send>>,
    /// Its whole panel, put on it once it is started.
    pub panel: Vec<f32>,
    /// Where a hardware layer's notes go; `None` while its port is not
    /// open, and for every built-in layer.
    pub route: Option<MidiRoute>,
}

struct Layer {
    plugin: Option<Box<dyn Plugin + Send>>,
    panel: Vec<f32>,
    route: Option<MidiRoute>,
    events: Vec<MidiEvent>,
    left: Vec<f32>,
    right: Vec<f32>,
    /// The level and pan reached at the end of the last block, and where
    /// they are heading: a change glides across one block, never a step.
    gain: (f32, f32),
    target: (f32, f32),
    /// The notes it holds down now, a bit a key, and whether its pedal is
    /// down: while either is so, the layer is playing whatever it sounds
    /// like — a sound that starts late, a step list, a tremolo's trough.
    held: u128,
    pedal: bool,
    /// Frames since it last held a note, had the pedal down or made a
    /// sound, to the frame (see `RESTING`).
    quiet: usize,
    /// Whether its instrument is at rest: not run until it is next handed
    /// an event, and started fresh then.
    resting: bool,
}

/// How long a layer is silent, holding nothing, before its instrument is
/// put to rest: a second, counted in frames, so the moment is the same
/// whatever the block size. A layer wakes on its next event started fresh
/// (`reset`) at that event's own frame, so what it plays after a rest is
/// the same in a render and live, at any block size. Four synths waiting
/// on a key cost nothing, which is what lets a Raspberry Pi carry a split.
const RESTING_SECONDS: f64 = 1.0;

/// Below this a block counts as silent: −120 dB.
const SILENT: f32 = 1e-6;

impl Layer {
    /// Run the instrument over this block's `frames` into the layer's own
    /// buffers, its events already listed. Answers whether there is
    /// anything to mix: nothing while it rests.
    ///
    /// The layer rests at the frame it has been quiet for `rest_after`
    /// frames, holding nothing; a rest that begins inside a block stops the
    /// instrument there, and the frames after it are silence. An event
    /// wakes it at the event's own frame, the instrument started fresh, so
    /// neither moment depends on where the blocks fall.
    fn play(&mut self, frames: usize, rest_after: usize) -> bool {
        let Some(plugin) = self.plugin.as_mut() else { return false };
        // Silence first, every block: an instrument may add into what it is
        // handed rather than write over it, and the layer's buffers still
        // hold the last block — a track's arrive cleared, and a layer plays
        // what the same instrument would play on a track.
        self.left[..frames].fill(0.0);
        self.right[..frames].fill(0.0);
        let first = self.events.first().map(|e| (e.sample_offset as usize).min(frames));
        let mut played = false;
        if !self.resting && self.held == 0 && !self.pedal {
            let rest_in = rest_after.saturating_sub(self.quiet);
            if rest_in < first.unwrap_or(frames) {
                if rest_in > 0 {
                    let outs = &mut [&mut self.left[..rest_in], &mut self.right[..rest_in]];
                    crate::rest::play_instrument(plugin.as_mut(), outs, &[], None);
                    played = true;
                }
                self.resting = true;
            }
        }
        let from = if self.resting {
            let Some(at) = first else { return played };
            plugin.reset();
            self.resting = false;
            self.quiet = 0;
            at
        } else {
            0
        };
        for ev in &mut self.events {
            ev.sample_offset -= from as u32;
        }
        let outs = &mut [&mut self.left[from..frames], &mut self.right[from..frames]];
        crate::rest::play_instrument(plugin.as_mut(), outs, &self.events, None);
        self.count_quiet(from, frames);
        true
    }

    /// Follow what the block's events held and let go, and count the
    /// frames since the layer was last busy, to the frame.
    fn count_quiet(&mut self, from: usize, frames: usize) {
        let mut eased = None;
        for ev in &self.events {
            let key = 1u128 << (ev.data1 & 0x7F);
            match ev.status & 0xF0 {
                0x90 if ev.data2 > 0 => self.held |= key,
                0x80 | 0x90 => self.held &= !key,
                0xB0 if ev.data1 == 64 => self.pedal = ev.data2 >= 64,
                0xB0 if ev.data1 == 120 || ev.data1 == 123 => self.held = 0,
                _ => {}
            }
            if self.held == 0 && !self.pedal {
                eased = Some(from + ev.sample_offset as usize);
            }
        }
        if self.held != 0 || self.pedal {
            self.quiet = 0;
            return;
        }
        let loud = |s: &f32| s.abs() > SILENT;
        let last_sound = (from..frames).rev().find(|&i| loud(&self.left[i]) || loud(&self.right[i])).map(|i| i + 1);
        self.quiet = match eased.max(last_sound) {
            Some(mark) => frames - mark,
            None => self.quiet + frames,
        };
    }
}

/// One patch's instruments, mixed.
pub struct LayerSet {
    layers: Vec<Layer>,
    params: [f32; PARAMS],
    routed: Vec<RoutedEvent>,
    /// [`RESTING_SECONDS`] in frames at the engine's rate.
    rest_after: usize,
}

impl LayerSet {
    /// A patch of `specs`, at most [`MAX_LAYERS`] of them — any more are
    /// ignored. Built off the audio thread: this is where its event lists
    /// are sized.
    #[must_use]
    pub fn new(specs: Vec<LayerSpec>) -> Self {
        let layers = specs
            .into_iter()
            .take(MAX_LAYERS)
            .map(|spec| Layer {
                plugin: spec.plugin,
                panel: spec.panel,
                route: spec.route,
                events: Vec::with_capacity(EVENT_ROOM),
                left: Vec::new(),
                right: Vec::new(),
                gain: (1.0, 1.0),
                target: (1.0, 1.0),
                held: 0,
                pedal: false,
                quiet: 0,
                resting: false,
            })
            .collect();
        let mut set =
            Self { layers, params: fields::defaults(), routed: Vec::with_capacity(EVENT_ROOM * MAX_LAYERS), rest_after: 48_000 };
        for layer in 0..set.layers.len() {
            set.retarget(layer);
            set.layers[layer].gain = set.layers[layer].target;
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

    /// Work out layer `layer`'s gains from its level, pan and mute.
    fn retarget(&mut self, layer: usize) {
        let value = |field: Field| field.decode(self.params[fields::index(layer, field)]);
        let target = if value(Field::Mute) != 0 {
            (0.0, 0.0)
        } else {
            let level = 10f32.powf(value(Field::Db) as f32 / 20.0);
            let (l, r) = crate::fx::pan_gains(value(Field::Pan) as f32 / 50.0);
            (level * l, level * r)
        };
        if let Some(l) = self.layers.get_mut(layer) {
            l.target = target;
        }
    }
}

impl Plugin for LayerSet {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "Dream patch".into(), version: String::new(), author: String::new(), category: PluginCategory::Instrument }
    }

    fn init(&mut self, sample_rate: f64, max_buffer_size: usize) {
        self.rest_after = (sample_rate * RESTING_SECONDS) as usize;
        for layer in &mut self.layers {
            layer.left = vec![0.0; max_buffer_size];
            layer.right = vec![0.0; max_buffer_size];
            if let Some(plugin) = layer.plugin.as_mut() {
                plugin.init(sample_rate, max_buffer_size);
                for (index, &value) in layer.panel.iter().enumerate() {
                    plugin.set_parameter(index, value);
                }
                plugin.reset();
            }
        }
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        let frames = outputs.first().map_or(0, |o| o.len());
        for out in outputs.iter_mut() {
            out.fill(0.0);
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
        for layer in &mut self.layers {
            let frames = frames.min(layer.left.len());
            if !layer.play(frames, rest_after) {
                continue;
            }
            let (left, right) = (&layer.left[..frames], &layer.right[..frames]);
            // The gain glides from where it was to where it is going
            // across the block, so a level or pan turned while a chord
            // rings never clicks.
            let step = 1.0 / frames.max(1) as f32;
            let (from, to) = (layer.gain, layer.target);
            if let [out_l, out_r, ..] = outputs {
                for i in 0..frames {
                    let t = (i + 1) as f32 * step;
                    out_l[i] += left[i] * (from.0 + (to.0 - from.0) * t);
                    out_r[i] += right[i] * (from.1 + (to.1 - from.1) * t);
                }
            }
            layer.gain = to;
        }
    }

    fn parameter_count(&self) -> usize {
        PARAMS
    }

    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        fields::info(index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// Only level, pan and mute mean anything here; the zones are the
    /// host's. The whole block is kept so the two always agree.
    fn set_parameter(&mut self, index: usize, value: f32) {
        let Some((layer, field)) = fields::of_index(index) else { return };
        self.params[index] = phosphor_plugin::clamp_parameter(value);
        if matches!(field, Field::Db | Field::Pan | Field::Mute) {
            self.retarget(layer);
        }
    }

    fn reset(&mut self) {
        for layer in &mut self.layers {
            if let Some(plugin) = layer.plugin.as_mut() {
                plugin.reset();
            }
            layer.quiet = 0;
            layer.held = 0;
            layer.pedal = false;
            layer.resting = false;
            layer.gain = layer.target;
        }
        self.routed.clear();
    }

    fn transport(&mut self, transport: &TransportInfo) {
        for plugin in self.layers.iter_mut().filter_map(|l| l.plugin.as_mut()) {
            plugin.transport(transport);
        }
    }

    fn release(&mut self) {
        for plugin in self.layers.iter_mut().filter_map(|l| l.plugin.as_mut()) {
            plugin.release();
        }
    }

    fn routed_midi(&self) -> &[RoutedEvent] {
        &self.routed
    }
}
