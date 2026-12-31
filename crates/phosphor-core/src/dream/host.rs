//! The Dream Synth on a track: zones, routing, and the switch between
//! patches.
//!
//! Every note is routed in constant time. Which layers a key reaches is
//! one table lookup — `keys[note]`, a bitmask of layers, worked out again
//! only when a zone or a mute changes — then at most [`MAX_LAYERS`]
//! velocity compares. What each layer was sent for each key is written
//! down (`held`), so the key's release reaches exactly the layers and the
//! transposed notes its press did, even if the zone was moved meanwhile or
//! the patch has been switched since.
//!
//! A switch keeps the patch before sounding: keys held across it, and
//! notes the pedal holds, end there, and its tails ring out; new notes
//! play the new patch. Once the old patch has nothing held and has been
//! silent for half a second it is no longer run. The patch before that is
//! handed back to be freed off the audio thread.

use phosphor_plugin::routed::RoutedEvent;
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo, TransportInfo};

use super::fields::{self, Field, PARAMS};
use super::{EVENT_ROOM, MAX_LAYERS};

/// The current patch and the one before it.
const NOW: usize = 0;
const OLD: usize = 1;

/// What a layer's zone decodes to, kept as whole numbers so a note never
/// pays for a decode.
#[derive(Debug, Clone, Copy)]
struct Zone {
    low: u8,
    high: u8,
    shift: i32,
    vel_low: u8,
    vel_high: u8,
    pedal: bool,
    muted: bool,
}

/// The controllers a new patch is told on arrival, so nothing jumps: the
/// wheel, expression, the pedal and the bend, as last played.
#[derive(Debug, Clone, Copy)]
struct Controls {
    modulation: u8,
    expression: u8,
    pedal: u8,
    bend: (u8, u8),
}

impl Default for Controls {
    fn default() -> Self {
        Self { modulation: 0, expression: 127, pedal: 0, bend: (0, 64) }
    }
}

/// The Dream Synth's instrument: see the module's notes.
pub struct DreamHost {
    params: [f32; PARAMS],
    zones: [Zone; MAX_LAYERS],
    /// Which layers each key reaches, as a bitmask.
    keys: [u8; 128],
    patches: [Option<Box<dyn Plugin>>; 2],
    /// What each patch's layers were sent for each key: the note plus one,
    /// or 0 for nothing held.
    held: [[[u8; MAX_LAYERS]; 128]; 2],
    /// How many entries of `held` are set, per patch: whether the old
    /// patch still holds anything is asked every block, and answered here
    /// without a walk.
    held_count: [u32; 2],
    /// Each patch's events for this block.
    events: [Vec<MidiEvent>; 2],
    /// The old patch's own buffers, mixed in after the current one plays.
    left: Vec<f32>,
    right: Vec<f32>,
    /// Whether the old patch is still run, and for how many frames it has
    /// been silent with nothing held.
    old_awake: bool,
    old_quiet: usize,
    sample_rate: f64,
    controls: Controls,
    /// A patch arrived: tell it the controllers before the next block.
    tell_controls: bool,
    routed: Vec<RoutedEvent>,
}

impl Default for DreamHost {
    fn default() -> Self {
        Self::new(None)
    }
}

impl DreamHost {
    /// A host playing `patch` — a [`super::LayerSet`], or nothing yet.
    /// Built off the audio thread, where its storage is sized.
    #[must_use]
    pub fn new(patch: Option<Box<dyn Plugin>>) -> Self {
        let mut host = Self {
            params: fields::defaults(),
            zones: [Zone { low: 0, high: 127, shift: 0, vel_low: 1, vel_high: 127, pedal: true, muted: false }; MAX_LAYERS],
            keys: [0; 128],
            patches: [patch, None],
            held: [[[0; MAX_LAYERS]; 128]; 2],
            held_count: [0; 2],
            events: [Vec::with_capacity(EVENT_ROOM * MAX_LAYERS), Vec::with_capacity(EVENT_ROOM * MAX_LAYERS)],
            left: Vec::new(),
            right: Vec::new(),
            old_awake: false,
            old_quiet: 0,
            sample_rate: 48_000.0,
            controls: Controls::default(),
            tell_controls: false,
            routed: Vec::with_capacity(EVENT_ROOM * MAX_LAYERS * 2),
        };
        for layer in 0..MAX_LAYERS {
            host.decode(layer);
        }
        host.rezone();
        host
    }

    fn decode(&mut self, layer: usize) {
        let v = |field: Field| field.decode(self.params[fields::index(layer, field)]);
        let byte = |field: Field| u8::try_from(v(field)).unwrap_or(0);
        self.zones[layer] = Zone {
            low: byte(Field::Low),
            high: byte(Field::High),
            shift: v(Field::Shift),
            vel_low: byte(Field::VelLow),
            vel_high: byte(Field::VelHigh),
            pedal: v(Field::Pedal) != 0,
            muted: v(Field::Mute) != 0,
        };
    }

    /// The key table, again. 128 × [`MAX_LAYERS`] steps, run when a zone's
    /// edge or a mute changes — a turn of a control, never a note.
    fn rezone(&mut self) {
        for (note, mask) in self.keys.iter_mut().enumerate() {
            *mask = 0;
            for (layer, zone) in self.zones.iter().enumerate() {
                let note = note as u8;
                if !zone.muted && zone.low <= note && note <= zone.high {
                    *mask |= 1 << layer;
                }
            }
        }
    }

    fn push(&mut self, patch: usize, layer: usize, ev: &MidiEvent, status: u8, data1: u8, data2: u8) {
        let list = &mut self.events[patch];
        if list.len() < list.capacity() {
            list.push(MidiEvent { sample_offset: ev.sample_offset, status: status | layer as u8, data1, data2 });
        }
    }

    /// End key `key` wherever it was sent, in both patches.
    fn let_go(&mut self, ev: &MidiEvent, key: usize, velocity: u8) {
        for patch in [NOW, OLD] {
            for layer in 0..MAX_LAYERS {
                let sent = std::mem::take(&mut self.held[patch][key][layer]);
                if sent != 0 {
                    self.held_count[patch] -= 1;
                    self.push(patch, layer, ev, 0x80, sent - 1, velocity);
                }
            }
        }
    }

    fn press(&mut self, ev: &MidiEvent, key: usize, velocity: u8) {
        let mask = self.keys[key];
        for layer in 0..MAX_LAYERS {
            let zone = self.zones[layer];
            if mask & (1 << layer) == 0 || velocity < zone.vel_low || velocity > zone.vel_high {
                continue;
            }
            let Ok(note) = u8::try_from(key as i32 + zone.shift) else { continue };
            if note > 127 {
                continue;
            }
            // A key pressed again before its release ends the first note,
            // so nothing is left hanging on the instrument.
            let before = std::mem::replace(&mut self.held[NOW][key][layer], note + 1);
            if before != 0 {
                self.push(NOW, layer, ev, 0x80, before - 1, 0);
            } else {
                self.held_count[NOW] += 1;
            }
            self.push(NOW, layer, ev, 0x90, note, velocity);
        }
    }

    /// Hand one played event to the layers it is for.
    fn route(&mut self, ev: &MidiEvent) {
        let (kind, d1, d2) = (ev.status & 0xF0, ev.data1 & 0x7F, ev.data2 & 0x7F);
        match kind {
            0x90 if d2 > 0 => self.press(ev, usize::from(d1), d2),
            0x80 | 0x90 => self.let_go(ev, usize::from(d1), d2),
            // Pressure on one key follows that key's own notes.
            0xA0 => {
                for layer in 0..MAX_LAYERS {
                    let sent = self.held[NOW][usize::from(d1)][layer];
                    if sent != 0 {
                        self.push(NOW, layer, ev, 0xA0, sent - 1, d2);
                    }
                }
            }
            0xB0 if d1 == 64 => {
                self.controls.pedal = d2;
                for layer in 0..MAX_LAYERS {
                    if self.zones[layer].pedal {
                        self.push(NOW, layer, ev, 0xB0, 64, d2);
                    }
                    // The old patch only ever hears the pedal let go, so
                    // the notes it holds end when the player lifts it.
                    if d2 < 64 {
                        self.push(OLD, layer, ev, 0xB0, 64, d2);
                    }
                }
            }
            // All sound off and all notes off reach everything held.
            0xB0 if d1 == 120 || d1 == 123 => {
                self.forget_held();
                for patch in [NOW, OLD] {
                    for layer in 0..MAX_LAYERS {
                        self.push(patch, layer, ev, 0xB0, d1, d2);
                    }
                }
            }
            0xB0 | 0xD0 | 0xE0 => {
                match (kind, d1) {
                    (0xB0, 1) => self.controls.modulation = d2,
                    (0xB0, 11) => self.controls.expression = d2,
                    (0xE0, _) => self.controls.bend = (d1, d2),
                    _ => {}
                }
                for layer in 0..MAX_LAYERS {
                    self.push(NOW, layer, ev, kind, d1, d2);
                }
            }
            // A program change picks a patch, which is the front end's to
            // do; anything else is not a layer's.
            _ => {}
        }
    }

    /// The controllers as last played, to a patch that has just arrived.
    fn tell(&mut self) {
        let at = MidiEvent { sample_offset: 0, status: 0, data1: 0, data2: 0 };
        let c = self.controls;
        for layer in 0..MAX_LAYERS {
            self.push(NOW, layer, &at, 0xB0, 1, c.modulation);
            self.push(NOW, layer, &at, 0xB0, 11, c.expression);
            self.push(NOW, layer, &at, 0xE0, c.bend.0, c.bend.1);
            if self.zones[layer].pedal && c.pedal >= 64 {
                self.push(NOW, layer, &at, 0xB0, 64, c.pedal);
            }
        }
    }

    fn forget_held(&mut self) {
        self.held = [[[0; MAX_LAYERS]; 128]; 2];
        self.held_count = [0; 2];
    }
}

impl Plugin for DreamHost {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "Dream Synth".into(), version: String::new(), author: String::new(), category: PluginCategory::Instrument }
    }

    fn init(&mut self, sample_rate: f64, max_buffer_size: usize) {
        self.sample_rate = sample_rate;
        self.left = vec![0.0; max_buffer_size];
        self.right = vec![0.0; max_buffer_size];
        for patch in self.patches.iter_mut().flatten() {
            patch.init(sample_rate, max_buffer_size);
        }
        self.push_params(NOW);
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        self.events[NOW].clear();
        self.events[OLD].clear();
        if std::mem::take(&mut self.tell_controls) {
            self.tell();
        }
        for ev in midi_events {
            self.route(ev);
        }
        match self.patches[NOW].as_mut() {
            Some(patch) => patch.process(&[], outputs, &self.events[NOW]),
            None => outputs.iter_mut().for_each(|o| o.fill(0.0)),
        }
        let frames = outputs.first().map_or(0, |o| o.len()).min(self.left.len());
        if !self.events[OLD].is_empty() {
            self.old_awake = true;
        }
        if self.old_awake {
            if let Some(old) = self.patches[OLD].as_mut() {
                let (left, right) = (&mut self.left[..frames], &mut self.right[..frames]);
                old.process(&[], &mut [&mut *left, &mut *right], &self.events[OLD]);
                let mut peak = 0.0f32;
                if let [out_l, out_r, ..] = outputs {
                    for i in 0..frames {
                        out_l[i] += left[i];
                        out_r[i] += right[i];
                        peak = peak.max(left[i].abs()).max(right[i].abs());
                    }
                }
                // Half a second of silence with nothing held, and the
                // pedal up, and the old patch has finished.
                let resting = self.held_count[OLD] == 0 &&self.controls.pedal < 64 && peak < 1e-6;
                self.old_quiet = if resting { self.old_quiet + frames } else { 0 };
                if self.old_quiet as f64 >= self.sample_rate * 0.5 {
                    self.old_awake = false;
                }
            } else {
                self.old_awake = false;
            }
        }
        self.routed.clear();
        for patch in self.patches.iter().flatten() {
            for ev in patch.routed_midi() {
                if self.routed.len() < self.routed.capacity() {
                    self.routed.push(*ev);
                }
            }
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

    fn set_parameter(&mut self, index: usize, value: f32) {
        let Some((layer, field)) = fields::of_index(index) else { return };
        self.params[index] = phosphor_plugin::clamp_parameter(value);
        self.decode(layer);
        if matches!(field, Field::Low | Field::High | Field::Mute) {
            self.rezone();
        }
        if let Some(patch) = self.patches[NOW].as_mut() {
            patch.set_parameter(index, self.params[index]);
        }
    }

    fn reset(&mut self) {
        self.forget_held();
        self.old_awake = false;
        self.controls = Controls::default();
        for patch in self.patches.iter_mut().flatten() {
            patch.reset();
        }
    }

    fn transport(&mut self, transport: &TransportInfo) {
        for patch in self.patches.iter_mut().flatten() {
            patch.transport(transport);
        }
    }

    fn release(&mut self) {
        for patch in self.patches.iter_mut().flatten() {
            patch.release();
        }
    }

    /// A new patch, arrived started: it becomes the current one, the one
    /// playing becomes the old one, and the old one comes back to be freed
    /// by the caller off the audio thread. The name is the sampler's — one
    /// road for a child instrument, whoever holds it.
    fn set_sampler_child(&mut self, child: Option<Box<dyn Plugin>>) -> Option<Box<dyn Plugin>> {
        let gone = self.patches[OLD].take();
        self.patches[OLD] = self.patches[NOW].take();
        self.held[OLD] = std::mem::replace(&mut self.held[NOW], [[0; MAX_LAYERS]; 128]);
        self.held_count[OLD] = std::mem::take(&mut self.held_count[NOW]);
        self.old_awake = self.patches[OLD].is_some();
        self.old_quiet = 0;
        self.patches[NOW] = child;
        self.push_params(NOW);
        self.tell_controls = true;
        gone
    }

    fn routed_midi(&self) -> &[RoutedEvent] {
        &self.routed
    }
}

impl DreamHost {
    /// The whole parameter block onto patch `patch`: its levels and pans
    /// are the host's. [`PARAMS`] stores.
    fn push_params(&mut self, patch: usize) {
        if let Some(p) = self.patches[patch].as_mut() {
            for (index, &value) in self.params.iter().enumerate() {
                p.set_parameter(index, value);
            }
        }
    }
}
