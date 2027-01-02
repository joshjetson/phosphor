//! The Dream Synth on a track: its zones, its patches, and the switch
//! between them.
//!
//! Every note is routed in constant time (see `routing`). What each layer
//! was sent for each key is written down (`held`), so the key's release
//! reaches exactly the layers and the transposed notes its press did, even
//! if the zone was moved meanwhile or the patch has been switched since.
//!
//! A switch keeps the patches before sounding — up to three, newest
//! first: keys held across a switch, and notes the pedal holds, end there,
//! and their tails ring out; new notes play the new patch. A patch ringing
//! out rests once it holds nothing and has been silent for half a second.
//! When all three are still sounding at a switch, the oldest fades out
//! over 50 ms, so stepping quickly through a set list never cuts a tail
//! with a click. A patch pushed out is handed back to be freed off the
//! audio thread: a resting one first, the oldest otherwise.

use phosphor_plugin::routed::RoutedEvent;
use phosphor_plugin::sends::SendFeeds;
use phosphor_plugin::{MidiEvent, ParameterInfo, PartTap, Plugin, PluginCategory, PluginInfo, TransportInfo};

use super::fields::{self, Extra, Field, BLOCK};
use super::routing::{Controls, Zone, NOW, SLOTS};
use super::{EVENT_ROOM, MAX_LAYERS};

/// How long a patch ringing out takes to fade when it must make room.
const FADE_SECONDS: f64 = 0.05;

/// How long a patch ringing out is silent, holding nothing, before it
/// rests.
const REST_SECONDS: f64 = 0.5;

/// The Dream Synth's instrument: see the module's notes.
pub struct DreamHost {
    pub(super) params: [f32; BLOCK],
    pub(super) zones: [Zone; MAX_LAYERS],
    /// Which layers each key reaches, as a bitmask.
    pub(super) keys: [u8; 128],
    /// The current patch, then those ringing out, newest first.
    patches: [Option<Box<dyn Plugin>>; SLOTS],
    /// What each patch's layers were sent for each key: the note plus one,
    /// or 0 for nothing held.
    pub(super) held: [[[u8; MAX_LAYERS]; 128]; SLOTS],
    /// How many entries of `held` are set, per patch: whether a patch
    /// ringing out still holds anything is asked every block, and answered
    /// here without a walk.
    pub(super) held_count: [u32; SLOTS],
    /// Per patch and layer, a bit a key: the keys whose notes sound there,
    /// and the keys among them that are down now. A note sounding whose
    /// key is up is one a hold has latched (see `hold`).
    pub(super) sounding: [[u128; MAX_LAYERS]; SLOTS],
    pub(super) down: [[u128; MAX_LAYERS]; SLOTS],
    /// Per patch, the layers whose latched notes are to be let go at the
    /// start of the next block, a bit a layer.
    pub(super) unlatch: [u8; SLOTS],
    /// What every patch sounding sent on to the returns this block (see
    /// `set`), for the mixer.
    feeds: SendFeeds,
    /// Each patch's events for this block.
    pub(super) events: [Vec<MidiEvent>; SLOTS],
    /// A patch ringing out plays into these, then is mixed in.
    left: Vec<f32>,
    right: Vec<f32>,
    /// Per patch ringing out: whether it is still run, for how many frames
    /// it has been silent holding nothing, and its fade (1 until it must
    /// make room).
    awake: [bool; SLOTS],
    quiet: [usize; SLOTS],
    fade: [f32; SLOTS],
    fading: [bool; SLOTS],
    sample_rate: f64,
    /// Whether the song was playing at the last block: its stop lets go of
    /// the holds.
    playing: bool,
    pub(super) controls: Controls,
    /// A patch arrived: tell it the controllers before the next block.
    tell_controls: bool,
    routed: Vec<RoutedEvent>,
    /// The engine's listener on a layer's effects, while its panel is
    /// open: lent to the current patch for its block, as that patch is
    /// replaced when the patch changes.
    tap: Option<(usize, PartTap)>,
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
        let mut patches: [Option<Box<dyn Plugin>>; SLOTS] = Default::default();
        patches[NOW] = patch;
        let mut host = Self {
            params: fields::defaults(),
            zones: [Zone::default(); MAX_LAYERS],
            keys: [0; 128],
            patches,
            held: [[[0; MAX_LAYERS]; 128]; SLOTS],
            held_count: [0; SLOTS],
            sounding: [[0; MAX_LAYERS]; SLOTS],
            down: [[0; MAX_LAYERS]; SLOTS],
            unlatch: [0; SLOTS],
            feeds: SendFeeds::default(),
            events: std::array::from_fn(|_| Vec::with_capacity(EVENT_ROOM * MAX_LAYERS)),
            left: Vec::new(),
            right: Vec::new(),
            awake: [false; SLOTS],
            quiet: [0; SLOTS],
            fade: [1.0; SLOTS],
            fading: [false; SLOTS],
            sample_rate: 48_000.0,
            playing: false,
            controls: Controls::default(),
            tell_controls: false,
            routed: Vec::with_capacity(EVENT_ROOM * MAX_LAYERS * SLOTS),
            tap: None,
        };
        for layer in 0..MAX_LAYERS {
            host.decode(layer);
        }
        host.rezone();
        host
    }

    /// The whole parameter block onto the current patch: its levels, pans
    /// and sends are the host's. [`BLOCK`] stores.
    fn push_params(&mut self) {
        if let Some(p) = self.patches[NOW].as_mut() {
            for (index, &value) in self.params.iter().enumerate() {
                p.set_parameter(index, value);
            }
        }
    }

    /// Swap everything slot `a` keeps with slot `b`'s: pointer moves and
    /// small copies, nothing allocated.
    fn swap_slots(&mut self, a: usize, b: usize) {
        self.patches.swap(a, b);
        self.held.swap(a, b);
        self.held_count.swap(a, b);
        self.sounding.swap(a, b);
        self.down.swap(a, b);
        self.unlatch.swap(a, b);
        self.events.swap(a, b);
        self.awake.swap(a, b);
        self.quiet.swap(a, b);
        self.fade.swap(a, b);
        self.fading.swap(a, b);
    }

    /// Patch `slot`, ringing out, mixed into `outputs` at its fade.
    fn ring_out(&mut self, slot: usize, outputs: &mut [&mut [f32]]) {
        let frames = outputs.first().map_or(0, |o| o.len()).min(self.left.len());
        if !self.events[slot].is_empty() {
            self.awake[slot] = true;
        }
        if !self.awake[slot] {
            return;
        }
        let Some(patch) = self.patches[slot].as_mut() else {
            self.awake[slot] = false;
            return;
        };
        let (left, right) = (&mut self.left[..frames], &mut self.right[..frames]);
        patch.process(&[], &mut [&mut *left, &mut *right], &self.events[slot]);
        let fall = if self.fading[slot] { (1.0 / (self.sample_rate * FADE_SECONDS)) as f32 } else { 0.0 };
        let start = self.fade[slot];
        let mut gain = start;
        let mut peak = 0.0f32;
        if let [out_l, out_r, ..] = outputs {
            for (i, (l, r)) in left.iter().zip(right.iter()).enumerate() {
                gain = (gain - fall).max(0.0);
                out_l[i] += l * gain;
                out_r[i] += r * gain;
                peak = peak.max(l.abs()).max(r.abs());
            }
        }
        // Its sends ring out with it, at its fade: a pad's reverb tail
        // fades with the pad.
        patch.mix_sends(&mut self.feeds, start, gain);
        self.fade[slot] = gain;
        let resting = gain == 0.0 || (self.held_count[slot] == 0 && self.controls.pedal < 64 && peak < 1e-6);
        self.quiet[slot] = if resting { self.quiet[slot] + frames } else { 0 };
        if gain == 0.0 || self.quiet[slot] as f64 >= self.sample_rate * REST_SECONDS {
            self.awake[slot] = false;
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
        self.feeds.size(max_buffer_size);
        for patch in self.patches.iter_mut().flatten() {
            patch.init(sample_rate, max_buffer_size);
        }
        self.push_params();
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        for list in &mut self.events {
            list.clear();
        }
        if std::mem::take(&mut self.tell_controls) {
            self.tell();
        }
        self.release_asked();
        for ev in midi_events {
            self.route(ev);
        }
        self.feeds.begin(outputs.first().map_or(0, |o| o.len()));
        match self.patches[NOW].as_mut() {
            Some(patch) => {
                // The listener is the current patch's for the block only.
                let mut lent = None;
                if let Some((part, tap)) = self.tap.take() {
                    match patch.swap_part_tap(part, Some(tap)) {
                        Some(refused) => self.tap = Some((part, refused)),
                        None => lent = Some(part),
                    }
                }
                patch.process(&[], outputs, &self.events[NOW]);
                if let Some(part) = lent {
                    self.tap = patch.swap_part_tap(part, None).map(|tap| (part, tap));
                }
                patch.mix_sends(&mut self.feeds, 1.0, 1.0);
            }
            None => outputs.iter_mut().for_each(|o| o.fill(0.0)),
        }
        for slot in 1..SLOTS {
            self.ring_out(slot, outputs);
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
        BLOCK
    }

    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        fields::info(index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        let Some(stored) = self.params.get_mut(index) else { return };
        *stored = phosphor_plugin::clamp_parameter(value);
        match (fields::of_index(index), fields::extra_of(index)) {
            (Some((layer, field)), _) => {
                self.decode(layer);
                if matches!(field, Field::Low | Field::High | Field::Mute) {
                    self.rezone();
                }
            }
            (_, Some(Extra::Hold(layer))) => {
                let held = self.holds(layer);
                self.decode(layer);
                // Hold let go: what it latched goes with it.
                if held && !self.holds(layer) {
                    self.unlatch[NOW] |= 1 << layer;
                }
            }
            _ => {}
        }
        if let Some(patch) = self.patches[NOW].as_mut() {
            patch.set_parameter(index, self.params[index]);
        }
    }

    fn reset(&mut self) {
        self.forget_held();
        self.awake = [false; SLOTS];
        self.controls = Controls::default();
        for patch in self.patches.iter_mut().flatten() {
            patch.reset();
        }
    }

    fn transport(&mut self, transport: &TransportInfo) {
        // The song stopping lets go of every hold, as all notes off does:
        // a held chord never outlives the take it was played in.
        if std::mem::replace(&mut self.playing, transport.playing) && !transport.playing {
            self.unlatch = [u8::MAX; SLOTS];
        }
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
    /// playing rings out, and a patch pushed out — a resting one first, the
    /// oldest otherwise — comes back to be freed by the caller off the
    /// audio thread. The name is the sampler's: one road for a child
    /// instrument, whoever holds it.
    fn set_sampler_child(&mut self, child: Option<Box<dyn Plugin>>) -> Option<Box<dyn Plugin>> {
        let out = (1..SLOTS)
            .find(|&s| self.patches[s].is_none())
            .or_else(|| (1..SLOTS).rev().find(|&s| !self.awake[s]))
            .unwrap_or(SLOTS - 1);
        let gone = self.patches[out].take();
        // The freed slot walks up to the front of those ringing out.
        for slot in (1..out).rev() {
            self.swap_slots(slot, slot + 1);
        }
        self.swap_slots(NOW, 1);
        self.held[NOW] = [[0; MAX_LAYERS]; 128];
        self.held_count[NOW] = 0;
        self.sounding[NOW] = [0; MAX_LAYERS];
        self.down[NOW] = [0; MAX_LAYERS];
        self.unlatch[NOW] = 0;
        // What the patch switched away from holds is let go: no key is up
        // to end it, and the patch ringing out never hears a hold again.
        self.unlatch[1] |= self.hold_mask();
        self.awake[1] = self.patches[1].is_some();
        self.quiet[1] = 0;
        self.fade[1] = 1.0;
        self.fading[1] = false;
        // Every place full and still sounding: the oldest fades to make
        // room, so the next switch has a quiet one to hand back.
        if (1..SLOTS).all(|s| self.patches[s].is_some() && self.awake[s]) {
            self.fading[SLOTS - 1] = true;
        }
        self.patches[NOW] = child;
        self.push_params();
        self.tell_controls = true;
        gone
    }

    fn routed_midi(&self) -> &[RoutedEvent] {
        &self.routed
    }

    /// What the patches sounding sent on to the returns: `None` in a block
    /// where no layer sent anything, so the mixer's look is one compare.
    fn send_feeds(&self) -> Option<&SendFeeds> {
        (self.feeds.fed() != 0).then_some(&self.feeds)
    }

    /// A layer's effect is the current patch's: the patches ringing out
    /// keep the settings they were switched away with.
    fn set_part_effect_param(&mut self, part: usize, slot: usize, param: usize, value: f32) {
        if let Some(patch) = self.patches[NOW].as_mut() {
            patch.set_part_effect_param(part, slot, param, value);
        }
    }

    fn set_part_effect_bypass(&mut self, part: usize, slot: usize, bypass: bool) {
        if let Some(patch) = self.patches[NOW].as_mut() {
            patch.set_part_effect_bypass(part, slot, bypass);
        }
    }

    /// Held here between blocks and lent to the current patch for each, so
    /// a patch change keeps listening at the same layer.
    fn swap_part_tap(&mut self, part: usize, tap: Option<PartTap>) -> Option<PartTap> {
        std::mem::replace(&mut self.tap, tap.map(|tap| (part, tap))).map(|(_, tap)| tap)
    }
}
