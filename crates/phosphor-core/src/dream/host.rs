//! The Dream Synth on a track: its zones, its two patches, and the switch
//! between them.
//!
//! Every note is routed in constant time (see `routing`). What each layer
//! was sent for each key is written down (`held`), so the key's release
//! reaches exactly the layers and the transposed notes its press did, even
//! if the zone was moved meanwhile or the patch has been switched since.
//!
//! A switch keeps the patch before sounding: keys held across it, and
//! notes the pedal holds, end there, and its tails ring out; new notes
//! play the new patch. Once the old patch has nothing held and has been
//! silent for half a second it is no longer run. The patch before that is
//! handed back to be freed off the audio thread.

use phosphor_plugin::routed::RoutedEvent;
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo, TransportInfo};

use super::fields::{self, Field, PARAMS};
use super::routing::{Controls, Zone, NOW, OLD};
use super::{EVENT_ROOM, MAX_LAYERS};

/// The Dream Synth's instrument: see the module's notes.
pub struct DreamHost {
    pub(super) params: [f32; PARAMS],
    pub(super) zones: [Zone; MAX_LAYERS],
    /// Which layers each key reaches, as a bitmask.
    pub(super) keys: [u8; 128],
    patches: [Option<Box<dyn Plugin>>; 2],
    /// What each patch's layers were sent for each key: the note plus one,
    /// or 0 for nothing held.
    pub(super) held: [[[u8; MAX_LAYERS]; 128]; 2],
    /// How many entries of `held` are set, per patch: whether the old
    /// patch still holds anything is asked every block, and answered here
    /// without a walk.
    pub(super) held_count: [u32; 2],
    /// Each patch's events for this block.
    pub(super) events: [Vec<MidiEvent>; 2],
    /// The old patch's own buffers, mixed in after the current one plays.
    left: Vec<f32>,
    right: Vec<f32>,
    /// Whether the old patch is still run, and for how many frames it has
    /// been silent with nothing held.
    old_awake: bool,
    old_quiet: usize,
    sample_rate: f64,
    pub(super) controls: Controls,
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
            zones: [Zone::default(); MAX_LAYERS],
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

    /// The whole parameter block onto patch `patch`: its levels and pans
    /// are the host's. [`PARAMS`] stores.
    fn push_params(&mut self, patch: usize) {
        if let Some(p) = self.patches[patch].as_mut() {
            for (index, &value) in self.params.iter().enumerate() {
                p.set_parameter(index, value);
            }
        }
    }

    /// The old patch's block, mixed in: run while it still holds notes or
    /// rings, and put to rest after half a second of silence with nothing
    /// held and the pedal up.
    fn ring_out(&mut self, outputs: &mut [&mut [f32]]) {
        let frames = outputs.first().map_or(0, |o| o.len()).min(self.left.len());
        if !self.events[OLD].is_empty() {
            self.old_awake = true;
        }
        if !self.old_awake {
            return;
        }
        let Some(old) = self.patches[OLD].as_mut() else {
            self.old_awake = false;
            return;
        };
        let (left, right) = (&mut self.left[..frames], &mut self.right[..frames]);
        old.process(&[], &mut [&mut *left, &mut *right], &self.events[OLD]);
        let mut peak = 0.0f32;
        if let [out_l, out_r, ..] = outputs {
            for (i, (l, r)) in left.iter().zip(right.iter()).enumerate() {
                out_l[i] += l;
                out_r[i] += r;
                peak = peak.max(l.abs()).max(r.abs());
            }
        }
        let resting = self.held_count[OLD] == 0 && self.controls.pedal < 64 && peak < 1e-6;
        self.old_quiet = if resting { self.old_quiet + frames } else { 0 };
        if self.old_quiet as f64 >= self.sample_rate * 0.5 {
            self.old_awake = false;
        }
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
        self.ring_out(outputs);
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
