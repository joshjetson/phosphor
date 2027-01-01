//! Phosphor's wavetable synth.
//!
//! An instrument of our own in the class of the modern wavetable synths:
//! two oscillators sweeping through tables of single-cycle frames, kept
//! free of aliasing across the keyboard by a band-limited pyramid of every
//! frame ([`table`]), each stacked up to sixteen voices deep ([`unison`])
//! and bent by a warp ([`warp`]), at twice the rate where the warp needs it;
//! a sub and a noise ([`sub_noise`]); every source sent to either of two
//! filters, joined in series or side by side ([`route`], [`filter`], with
//! [`comb`] and [`formant`] types of their own); envelopes and LFOs that
//! run per note ([`env`], [`lfo`]) and a matrix that lets any of them move
//! any knob ([`matrix`]).
//!
//! Modulation runs on a control tick of sixteen samples ([`tick`]): each
//! voice's sources step, the matrix moves its knobs, and every value its
//! sound plays from slides to the new one across the tick ([`control`],
//! into [`sound`]); a switch thrown under a note fades across eight. The
//! audio loop per sample is the oscillators' reads, the roads and the
//! filters ([`osc`], [`voice`]).
//!
//! Tables arrive built, from the interface thread, through
//! [`Plugin::set_wavetable`]: nothing here builds one. The table selector on
//! the panel says which factory table the app is to send; the sound is
//! whatever table was sent.

mod alloc;
pub mod bank;
mod comb;
mod context;
mod control;
pub mod curves;
mod env;
pub mod filter;
pub mod formant;
pub mod labels;
pub mod lfo;
pub mod matrix;
mod osc;
pub mod panel;
pub mod pictures;
mod play;
pub mod route;
mod sound;
mod sub_noise;
mod swap;
pub mod table;
mod tick;
pub mod unison;
mod voice;
pub mod warp;

#[cfg(test)]
mod tests;

pub(crate) use context::Context;
pub use labels::{discrete_label, frame_number, reading, PARAM_NAMES};
pub use swap::{factory_table, factory_tables};

use std::sync::Arc;

use phosphor_plugin::curve::Curve;
use phosphor_plugin::modtap::ModTap;
use phosphor_plugin::wavetable::Wavetable;
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo, TransportInfo};

use crate::dc_block::{Coupling, DcBlock};
use crate::level::soft_saturate;
use crate::midi::{in_order, MAX_EVENTS};
use crate::switch::selector;

use alloc::{Assigner, MAX_VOICES};
use lfo::Song;
use matrix::Plan;
use panel::{slot_of, BEND_MAX, LFOS, OSCS, PARAM_COUNT, P_BEND, P_PATCH};
use swap::Tables;
use table::factory;
use table::read::partial_limit;
use tick::TICK;
use voice::Voice;

/// Fixed headroom trim on the output, after the volume: lands the bank's
/// median patch at the loudness of the other instruments (see
/// `OUTPUT_TRIM` in dx7.rs for the reasoning and
/// `instruments_are_level_matched` for the check).
///
/// Measured (`examples/levels.rs -- median`) on the whole bank of a
/// hundred: the median by triad RMS is Table Steps, at −33.6 dBFS with this
/// trim, among the other banks' medians (−38.7 to −30.4) — and every patch
/// stands within 3 dB of Init's loudest moment, the bank's own level match.
const OUTPUT_TRIM: f32 = 0.1;

/// The rate an instrument is made at, until it is started at the session's.
const DEFAULT_RATE: f64 = 44_100.0;

pub struct WavetableSynth {
    pub params: [f32; PARAM_COUNT],
    plan: Plan,
    voices: [Voice; MAX_VOICES],
    assigner: Assigner,
    tables: Tables,
    shapes: Arc<Wavetable>,
    sample_rate: f64,
    /// The warped oscillators' DC blocker's pole, worked from the rate.
    dc_pole: f64,
    /// The output's own coupling, after the filters and the drive: the
    /// oscillators' blocker above cannot see what those add.
    coupling: Coupling,
    /// Samples left in the current control tick.
    until_tick: usize,
    /// Samples since the instrument started: its own time, which a free LFO
    /// reads with the song stopped.
    clock: u64,
    transport: TransportInfo,
    lever: f32,
    wheel: f32,
    pressure: f32,
    /// How many notes have been struck: what each note's random levels are
    /// drawn under.
    serial: u64,
    /// Where the newest note's modulation is published for the screen, once
    /// the front end has handed one over.
    tap: Option<Arc<ModTap>>,
    /// Each LFO's drawn curve, one an LFO: what its custom shape plays.
    curves: Arc<[Curve]>,
    last_patch_index: usize,
}

impl WavetableSynth {
    /// A new instrument at the Init patch, with the factory tables Init
    /// plays. Builds those tables the first time any instrument asks — on
    /// the interface thread, where instruments are made.
    #[must_use]
    pub fn new() -> Self {
        let params = bank::patch(0);
        Self {
            plan: Plan::read(&params),
            params,
            voices: std::array::from_fn(Voice::new),
            assigner: Assigner::new(),
            tables: Tables::new(factory_tables(&params)),
            shapes: factory::table(0),
            sample_rate: DEFAULT_RATE,
            dc_pole: DcBlock::coefficient(osc::DC_CORNER_HZ, DEFAULT_RATE),
            coupling: Coupling::new(DEFAULT_RATE),
            until_tick: 0,
            clock: 0,
            transport: TransportInfo::default(),
            lever: 0.0,
            wheel: 0.0,
            pressure: 0.0,
            serial: 0,
            tap: None,
            curves: default_curves(),
            last_patch_index: 0,
        }
    }

    /// The newest sounding note's push on every knob the matrix moves, and
    /// where each of its LFOs is in its cycle, into the tap: a store a
    /// routed knob and an LFO, once a block.
    fn publish_modulation(&self) {
        let Some(tap) = &self.tap else { return };
        let newest = self.voices.iter().filter(|v| !v.is_idle()).max_by_key(|v| v.serial);
        tap.set_sounding(newest.is_some());
        if let Some(voice) = newest {
            for &dest in self.plan.dests() {
                tap.publish(dest, voice.offsets[dest]);
            }
            for (l, running) in voice.lfos.iter().enumerate() {
                tap.publish(lfo_phase_slot(l), running.phase() as f32);
            }
        }
    }

    /// Give every oscillator the factory table its selector names, built
    /// here if it has not been. For whoever drives the instrument without
    /// the app — the tests, the tools — on their own thread, never the
    /// audio one.
    pub fn deliver_factory_tables(&mut self) {
        for (o, table) in factory_tables(&self.params).into_iter().enumerate() {
            let _ = self.set_wavetable(o, table);
        }
    }

    /// The song at `offset` samples into this block.
    fn song(&self, offset: usize) -> Song {
        let t = &self.transport;
        let ahead = offset as f64 / self.sample_rate;
        let own = (self.clock + offset as u64) as f64 / self.sample_rate;
        Song {
            playing: t.playing,
            bpm: t.tempo_bpm,
            beats: t.beats + ahead * t.tempo_bpm / 60.0,
            seconds: if t.playing { t.seconds + ahead } else { own },
        }
    }

    /// Everything a voice reads at `offset` into the block, and the voices.
    fn split(&mut self, offset: usize) -> (Context<'_>, &mut [Voice; MAX_VOICES], &mut Assigner) {
        let bend = f64::from(self.lever) * selector(self.params[P_BEND], BEND_MAX + 1) as f64;
        let ctx = Context {
            panel: &self.params,
            plan: &self.plan,
            tables: std::array::from_fn(|o| self.tables.current(o)),
            shapes: &self.shapes,
            sample_rate: self.sample_rate,
            limit: partial_limit(self.sample_rate),
            dc_pole: self.dc_pole,
            song: self.song(offset),
            lever: self.lever,
            bend,
            wheel: self.wheel,
            pressure: self.pressure,
            before: std::array::from_fn(|o| self.tables.before(o)),
            curves: &self.curves,
        };
        (ctx, &mut self.voices, &mut self.assigner)
    }

    /// One control tick for every voice that sounds.
    fn control_tick(&mut self, offset: usize) {
        self.tables.step();
        let (ctx, voices, assigner) = self.split(offset);
        for (index, voice) in voices.iter_mut().enumerate() {
            if voice.is_idle() {
                assigner.free(index);
            } else {
                voice.control(&ctx, TICK, false);
            }
        }
    }

    /// A patch knob that has moved to a new patch loads it.
    fn follow_patch(&mut self) {
        let index = bank::patch_index(self.params[P_PATCH]);
        if index != self.last_patch_index {
            self.last_patch_index = index;
            self.params = bank::params_for_patch(self.params[P_PATCH]);
            self.replan();
        }
    }

    /// Read the matrix again, and clear what the old plan left on each
    /// voice's knobs: a routing taken away must not leave its last push.
    fn replan(&mut self) {
        self.plan = Plan::read(&self.params);
        for voice in &mut self.voices {
            voice.offsets = [0.0; PARAM_COUNT];
        }
    }
}

impl Default for WavetableSynth {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for WavetableSynth {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "Wavetable".into(), version: "0.1.0".into(), author: "Phosphor".into(), category: PluginCategory::Instrument }
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.sample_rate = sample_rate;
        self.dc_pole = DcBlock::coefficient(osc::DC_CORNER_HZ, sample_rate);
        self.coupling = Coupling::new(sample_rate);
        // The combs' lines are sized here, where an instrument is started —
        // off the audio thread (see `phosphor_core::mixer::shape`).
        self.voices.iter_mut().for_each(|v| v.prepare(sample_rate));
        self.reset();
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        let Some((left, rest)) = outputs.split_first_mut() else { return };
        let frames = left.len();
        left.fill(0.0);
        // The voices add into both sides, so both start from silence: an
        // instrument writes its outputs whatever was left in them.
        let mut right = rest.first_mut();
        if let Some(r) = right.as_deref_mut() {
            r.fill(0.0);
        }
        let mut mono = [0.0f32; TICK];
        let mut scratch = [0; MAX_EVENTS];
        let order = in_order(midi_events, &mut scratch);
        let (mut i, mut next) = (0, 0);
        while i < frames {
            if self.until_tick == 0 {
                self.control_tick(i);
                self.until_tick = TICK;
            }
            while next < order.len() && midi_events[order[next]].sample_offset as usize <= i {
                self.handle(&midi_events[order[next]], i);
                next += 1;
            }
            let upcoming = order.get(next).map_or(frames, |&e| (midi_events[e].sample_offset as usize).clamp(i + 1, frames));
            let end = (i + self.until_tick).min(upcoming).min(frames);
            let r = match right.as_deref_mut() {
                Some(r) => &mut r[i..end],
                None => &mut mono[..end - i],
            };
            let (ctx, voices, _) = self.split(i);
            for voice in voices.iter_mut().filter(|v| !v.is_idle()) {
                voice.render(&ctx, &mut left[i..end], r);
            }
            self.until_tick -= end - i;
            i = end;
        }
        self.clock += frames as u64;
        for sample in left.iter_mut() {
            *sample = soft_saturate(self.coupling.tick(0, *sample * OUTPUT_TRIM));
        }
        if let Some(r) = right {
            for sample in r.iter_mut() {
                *sample = soft_saturate(self.coupling.tick(1, *sample * OUTPUT_TRIM));
            }
        }
        self.publish_modulation();
    }

    /// Every voice's amplifier envelope finished and the coupling settled.
    /// What still moves with no note — the control ticks, a table's fade,
    /// the instrument's own clock — [`Plugin::rest`] moves.
    fn at_rest(&self) -> bool {
        self.voices.iter().all(Voice::is_idle) && self.coupling.is_silent()
    }

    /// The block as `process` walks it with no note in it: a control tick
    /// wherever one falls due, the clock on, and the screen told that
    /// nothing sounds.
    fn rest(&mut self, frames: usize) {
        let mut i = 0;
        while i < frames {
            if self.until_tick == 0 {
                self.control_tick(i);
                self.until_tick = TICK;
            }
            let step = self.until_tick.min(frames - i);
            self.until_tick -= step;
            i += step;
        }
        self.clock += frames as u64;
        self.publish_modulation();
    }

    fn transport(&mut self, transport: &TransportInfo) {
        self.transport = *transport;
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        (index < PARAM_COUNT).then(|| ParameterInfo {
            name: PARAM_NAMES[index].into(),
            min: 0.0,
            max: 1.0,
            default: bank::patch(0)[index],
            unit: String::new(),
        })
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        let Some(slot) = self.params.get_mut(index) else { return };
        *slot = phosphor_plugin::clamp_parameter(value);
        if index == P_PATCH {
            self.follow_patch();
        } else if slot_of(index).is_some() {
            self.replan();
        }
    }

    fn reset(&mut self) {
        self.kill_all();
        self.until_tick = 0;
        self.clock = 0;
        self.serial = 0;
        self.lever = 0.0;
        self.wheel = 0.0;
        self.pressure = 0.0;
        self.tables.settle();
    }

    fn set_wavetable(&mut self, osc: usize, table: Arc<Wavetable>) -> Option<Arc<Wavetable>> {
        if osc < OSCS {
            // Every sounding voice is wholly on the old table until the
            // fade begins at the next tick.
            for sound in self.voices.iter_mut().filter_map(|v| v.sound.as_mut()) {
                sound.oscs[osc].old_share = tick::Ramp::at(1.0);
            }
        }
        self.tables.swap(osc, table)
    }

    fn set_mod_tap(&mut self, tap: Arc<ModTap>) -> Option<Arc<ModTap>> {
        self.tap.replace(tap)
    }

    fn set_lfo_curves(&mut self, curves: Arc<[Curve]>) -> Option<Arc<[Curve]>> {
        if curves.len() != LFOS {
            return Some(curves);
        }
        Some(std::mem::replace(&mut self.curves, curves))
    }
}

/// How many slots a tap for this synth holds: one a control, for its
/// modulation, then one an LFO, for where it is in its cycle.
pub const TAP_SLOTS: usize = PARAM_COUNT + LFOS;

/// The tap slot LFO `l`'s place in its cycle is published in.
#[must_use]
pub const fn lfo_phase_slot(l: usize) -> usize {
    PARAM_COUNT + l
}

/// Every LFO's curve before the front end has drawn any: the default each
/// LFO's editor would open on.
#[must_use]
pub fn default_curves() -> Arc<[Curve]> {
    Arc::from([Curve::default(); LFOS])
}
