//! One layer of a Dream patch: its instrument, its own effects, and the
//! buffers it plays into.
//!
//! The patch ([`super::LayerSet`]) hands each layer its events and mixes
//! what it made. Here is what happens inside one: the instrument plays —
//! or rests, a second after it last held or sounded anything — and its
//! short insert chain runs over what it played, through the same slots a
//! track's inserts take, resting by the same rule.
//!
//! Real-time: every buffer and event list is sized before the patch
//! reaches the audio thread — the lists when it is made, the buffers and
//! the chain in `start`, which runs on the sending side — and a block only
//! fills them.

use phosphor_plugin::routed::MidiRoute;
use phosphor_plugin::{MidiEvent, Plugin};

use super::EVENT_ROOM;
use crate::fx::{Effect, FxChain, FxContext, FxScratch, MAX_RETURNS};

/// What one layer of a patch is made from, as the front end builds it.
#[derive(Default)]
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
    /// Its own insert effects, in order, not yet started, each with its
    /// bypass: put in the layer's chain when the patch is started.
    pub effects: Vec<(Box<dyn Effect>, bool)>,
}

pub(super) struct Layer {
    pub(super) plugin: Option<Box<dyn Plugin + Send>>,
    panel: Vec<f32>,
    pub(super) route: Option<MidiRoute>,
    pub(super) events: Vec<MidiEvent>,
    pub(super) left: Vec<f32>,
    pub(super) right: Vec<f32>,
    /// The effects waiting for the patch to start, and the chain they go
    /// into then.
    effects: Vec<(Box<dyn Effect>, bool)>,
    pub(super) chain: FxChain,
    /// The level and pan reached at the end of the last block, and where
    /// they are heading: a change glides across one block, never a step.
    pub(super) gain: (f32, f32),
    pub(super) target: (f32, f32),
    /// Its sends into the return slots, as linear gains: reached at the end
    /// of the last block, and heading for. Gliding like the gain.
    pub(super) send: [f32; MAX_RETURNS],
    pub(super) send_to: [f32; MAX_RETURNS],
    /// Whether its buffers hold what it played this block, at its gain:
    /// what its sends take.
    pub(super) sounded: bool,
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
pub(super) const RESTING_SECONDS: f64 = 1.0;

/// Below this a block counts as silent: −120 dB.
const SILENT: f32 = 1e-6;

impl Layer {
    pub(super) fn new(spec: LayerSpec) -> Self {
        Self {
            plugin: spec.plugin,
            panel: spec.panel,
            route: spec.route,
            events: Vec::with_capacity(EVENT_ROOM),
            left: Vec::new(),
            right: Vec::new(),
            effects: spec.effects,
            chain: FxChain::new(48_000),
            gain: (1.0, 1.0),
            target: (1.0, 1.0),
            send: [0.0; MAX_RETURNS],
            send_to: [0.0; MAX_RETURNS],
            sounded: false,
            held: 0,
            pedal: false,
            quiet: 0,
            resting: false,
        }
    }

    /// Whether it has effects of its own, started or waiting to be.
    pub(super) fn has_effects(&self) -> bool {
        !self.effects.is_empty() || !self.chain.is_empty()
    }

    /// Started at `sample_rate`, for blocks up to `max_buffer_size`: its
    /// buffers sized, its instrument started on its panel, its effects
    /// started into its chain. On the sending side.
    pub(super) fn start(&mut self, sample_rate: f64, max_buffer_size: usize) {
        self.left = vec![0.0; max_buffer_size];
        self.right = vec![0.0; max_buffer_size];
        if let Some(plugin) = self.plugin.as_mut() {
            plugin.init(sample_rate, max_buffer_size);
            for (index, &value) in self.panel.iter().enumerate() {
                plugin.set_parameter(index, value);
            }
            plugin.reset();
        }
        // The chain is made at the engine's rate, so a bypass fades for the
        // same time at any rate. A patch is started once; were it started
        // again, the effects would already be in their chain.
        if self.effects.is_empty() {
            return;
        }
        let mut chain = FxChain::new(sample_rate as u32);
        for (mut effect, bypass) in self.effects.drain(..) {
            effect.init(sample_rate, max_buffer_size);
            let at = chain.len();
            if chain.insert(at, effect).is_none() {
                chain.set_bypass(at, bypass);
            }
        }
        // A slot that starts bypassed starts dry, not fading there.
        chain.reset();
        self.chain = chain;
    }

    /// Run the instrument over this block's `frames` into the layer's own
    /// buffers, its events already listed, then its effects. Answers
    /// whether there is anything to mix: nothing while it rests with no
    /// effects to ring on.
    pub(super) fn play(&mut self, frames: usize, rest_after: usize, ctx: &FxContext<'_>, scratch: &mut FxScratch) -> bool {
        let played = self.play_instrument(frames, rest_after);
        self.sounded = if self.chain.is_empty() {
            played
        } else {
            // The effects run on whatever came, silence too: a delay's
            // echoes go on after the synth has rested, and an effect with
            // nothing left to do rests by its own word (`rest::run_effect`).
            if !played {
                self.left[..frames].fill(0.0);
                self.right[..frames].fill(0.0);
            }
            self.chain.process(&mut self.left[..frames], &mut self.right[..frames], ctx, scratch);
            true
        };
        self.sounded
    }

    /// The instrument's half of [`Self::play`].
    ///
    /// The layer rests at the frame it has been quiet for `rest_after`
    /// frames, holding nothing; a rest that begins inside a block stops the
    /// instrument there, and the frames after it are silence. An event
    /// wakes it at the event's own frame, the instrument started fresh, so
    /// neither moment depends on where the blocks fall.
    fn play_instrument(&mut self, frames: usize, rest_after: usize) -> bool {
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

    /// Back to silence: the instrument's voices and the effects' tails
    /// dropped, nothing held.
    pub(super) fn reset(&mut self) {
        if let Some(plugin) = self.plugin.as_mut() {
            plugin.reset();
        }
        self.chain.reset();
        self.quiet = 0;
        self.held = 0;
        self.pedal = false;
        self.resting = false;
        self.gain = self.target;
        self.send = self.send_to;
    }
}
