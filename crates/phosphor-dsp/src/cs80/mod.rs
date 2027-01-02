//! Yamaha CS-80: eight voices, each a pair of complete synthesizers —
//! Channel I and Channel II, the sixteen M-boards fired in pairs by the key
//! assigner — with per-voice polyphonic aftertouch, the ribbon, the global
//! sub oscillator, the ring modulator and the chorus/tremolo.
//!
//! Sources, tagged at every number in [`curves`]: the owner's manual [OM]
//! and its preset chart, Yamaha's adjustment procedure and Service Bulletin
//! E-46 [ADJ], the service manual's M-board IC sheets [SM], and Haible's
//! SPICE analysis of the filter [JH]. Nothing is taken from any emulation's
//! code.
//!
//! Each file holds one part, following the hardware's boards:
//!
//! - [`panel`]: the levers, their names and switches, the readouts.
//! - [`curves`]: every law a lever turns into.
//! - [`bank`]: the factory chart's eleven rows, the house bank and the
//!   library banks.
//! - The M-board, one per channel voice: [`vco`], [`filters`], [`env`],
//!   brought together in [`layer`].
//! - [`channel`]: what a channel's voices share (its levers, the PWM
//!   oscillator and the noise); [`globals`]: the global levers.
//! - [`voice`]: a key's two layers, its touch, portamento and bends;
//!   [`assign`]: which voice a key plays, the pedal, key pressure.
//! - [`sub_osc`], [`ring`], [`chorus`]: the SUB, PRA and OE2 boards.
//! - [`pictures`]: the panel's pictures, per channel, read through the
//!   same laws.
//!
//! The pitch, the corners and the gains are worked out every
//! [`TICK`] samples and slid between; the oscillators, the filters and the
//! VCA envelopes run every sample.

mod assign;
mod bank;
mod channel;
mod chorus;
mod curves;
mod env;
mod filters;
mod globals;
mod layer;
mod panel;
mod pictures;
mod ring;
mod sub_osc;
mod vco;
mod voice;

#[cfg(test)]
mod tests;

pub use bank::{
    BANK_COUNT, BANK_NAMES, BANK_SIZES, FACTORY_COUNT, HOUSE_COUNT, PATCH_COUNT, PATCH_LABELS, PATCH_NAMES, YAMAHA_COUNT,
};
pub use panel::*;
pub use pictures::{amp_env, filter_corner_hz, filter_db, filter_env, lfo_picture, picture_controls};

use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use crate::dc_block::Coupling;
use crate::level::soft_saturate;
use crate::midi::{in_order, pitch_bend, MAX_EVENTS};
use crate::switch::selector;

use assign::{Assigner, VOICES};
use channel::{ChannelPanel, ChannelSources};
use chorus::{Chorus, ChorusPanel};
use globals::Globals;
use ring::{Ring, RingPanel};
use sub_osc::SubOsc;
use voice::{Tick, Voice};

/// Samples between control ticks: 3 kHz at 48 kHz. The quickest envelope
/// the filters follow is a millisecond, three ticks; between ticks the
/// corners and the gains slide, so nothing steps. A test renders the same
/// notes at one sample a tick and holds this to it.
///
/// The sub oscillator's NOISE function draws a new level every tick, so its
/// bandwidth is the tick rate's: a different tick would be a different
/// noise, the one thing here that is not a finer drawing of the same sound.
pub(crate) const TICK: usize = 16;

/// Fixed headroom trim on the output, after VOLUME: lands the bank's median
/// patch (B03 RAIN STRINGS) at about −35 dBFS on a triad, the house level
/// (see `OUTPUT_TRIM` in dx7.rs and `instruments_are_level_matched`), with
/// the loudest, A11 FUNKY 3 / 4 on an eight-note chord at velocity 127,
/// still under the master limiter's ceiling. The resonance's share-out
/// (`filters::resonance_gain`) is what lets one trim serve both ends.
const OUTPUT_TRIM: f64 = 0.14;

pub struct Cs80 {
    pub params: [f32; PARAM_COUNT],
    voices: [Voice; VOICES],
    assigner: Assigner,
    sources: [ChannelSources; 2],
    sub: SubOsc,
    ring: Ring,
    chorus: Chorus,
    /// The output capacitor: what a narrowed pulse or the ring modulator
    /// leaves as offset stops here, as it did at the back panel.
    coupling: Coupling,
    /// The pitch-bend lever (or ribbon), −1..1.
    bend: f64,
    sample_rate: f64,
    /// Samples a control tick, [`TICK`] but in the test that holds it to a
    /// finer one.
    tick_samples: usize,
    /// Samples left before the next control tick.
    until_tick: usize,
    /// The last tick's word to the voices, for a voice struck between ticks
    /// to start from at once.
    tick: Tick,
    last_patch_index: usize,
}

/// Every lever a block reads, worked into what the parts play.
struct Levers {
    panels: [ChannelPanel; 2],
    globals: Globals,
    ring: RingPanel,
    chorus: ChorusPanel,
    /// Whether each channel can be heard at all.
    live: [bool; 2],
}

impl Cs80 {
    #[must_use]
    pub fn new() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: PARAM_DEFAULTS,
            voices: std::array::from_fn(Voice::new),
            assigner: Assigner::new(),
            sources: [ChannelSources::new(0), ChannelSources::new(1)],
            sub: SubOsc::new(),
            ring: Ring::new(),
            chorus: Chorus::default(),
            coupling: Coupling::new(sample_rate),
            bend: 0.0,
            sample_rate,
            tick_samples: TICK,
            until_tick: 0,
            tick: Tick::at_rest(sample_rate, TICK),
            last_patch_index: patch_index(PARAM_DEFAULTS[P_PATCH]),
        }
    }

    /// Control ticks `samples` apart, for the test that holds [`TICK`] to a
    /// tick every sample.
    #[cfg(test)]
    pub(super) fn set_tick_samples(&mut self, samples: usize) {
        self.tick_samples = samples;
        self.tick = Tick::at_rest(self.sample_rate, samples);
    }

    /// A patch knob that has moved to a new patch loads it, keeping the
    /// player's own levers ([`PERFORM`]).
    fn follow_patch(&mut self) {
        let index = patch_index(self.params[P_PATCH]);
        if index != self.last_patch_index {
            self.last_patch_index = index;
            self.params = params_for_patch_keeping(self.params[P_PATCH], &self.params);
        }
    }

    /// The levers as this block plays them, read once: played or resting,
    /// a block reads them the same way.
    fn levers(&self) -> Levers {
        let sr = self.sample_rate;
        let tick_rate = sr / self.tick_samples as f64;
        let panels = [ChannelPanel::read(&self.params, 0, sr, tick_rate), ChannelPanel::read(&self.params, 1, sr, tick_rate)];
        let globals = Globals::read(&self.params);
        // A channel that cannot be heard runs only its envelopes.
        let live = [0, 1].map(|c| !panels[c].is_silent() && globals.mix[c] > 0.0);
        Levers { panels, globals, ring: RingPanel::read(&self.params, sr), chorus: ChorusPanel::read(&self.params), live }
    }

    /// The end of a block: the voices that have finished let the last
    /// traces in their filters go.
    fn settle_idle(&mut self) {
        for voice in self.voices.iter_mut().filter(|v| v.is_idle()) {
            voice.settle();
        }
    }

    fn kill_all(&mut self) {
        self.assigner.reset();
        self.voices.iter_mut().for_each(Voice::kill);
        self.sources.iter_mut().for_each(ChannelSources::reset);
        self.sub.reset();
        self.ring.reset();
        self.chorus.clear();
        self.coupling.reset();
    }

    fn handle(&mut self, event: &MidiEvent, panels: &[ChannelPanel; 2], globals: &Globals) {
        let pressure = |value: u8| f64::from(value) / 127.0;
        match (event.status & 0xF0, event.data1, event.data2) {
            (0x90, note, velocity) if velocity > 0 => {
                // The ring's envelope starts again only from every key up:
                // a look over the eight voices, bounded.
                if !self.voices.iter().any(|v| v.gate) {
                    self.ring.trigger();
                }
                let voice = self.assigner.note_on(&mut self.voices, note, f64::from(velocity) / 127.0, globals);
                // Struck between ticks: its pitch and corners now rather
                // than up to a tick late. Its glide and filter envelope take
                // that tick's step early, a third of a millisecond at most.
                self.voices[voice].control(panels, globals, &self.tick, self.sample_rate, self.until_tick.max(1) as f64);
            }
            (0x80 | 0x90, note, _) => self.assigner.note_off(&mut self.voices, note),
            (0xA0, note, value) => self.assigner.key_pressure(&mut self.voices, note, pressure(value)),
            // Channel pressure presses every sounding key: eight voices, bounded.
            (0xD0, value, _) => self.voices.iter_mut().filter(|v| v.gate).for_each(|v| v.pressure_target = pressure(value)),
            (0xE0, _, _) => self.bend = pitch_bend(event),
            (0xB0, 64, value) => self.assigner.pedal(&mut self.voices, value >= 64),
            (0xB0, 120, _) => self.kill_all(),
            (0xB0, 123, _) => self.assigner.release_all(&mut self.voices),
            _ => {}
        }
    }

    /// One control tick: the sub oscillator, then every sounding voice.
    fn control(&mut self, panels: &[ChannelPanel; 2], globals: &Globals) {
        let k = |index: usize| f64::from(self.params[index]);
        // The highest pressure among the keys down speeds the sub
        // oscillator: eight voices, bounded.
        let pressed = self.voices.iter().filter(|v| v.gate).map(Voice::pressure).fold(0.0, f64::max);
        let after = curves::AFTER_SPEED_OCTAVES * k(P_AFTER_SPEED) * pressed;
        let hz = curves::speed_hz(k(P_SUB_SPEED), curves::SUB_TOP_HZ) * after.exp2();
        self.tick.sub = self.sub.tick(selector(self.params[P_SUB_FUNCTION], SUB_FUNCTIONS.len()), hz, self.tick.seconds);
        let mode = globals.bend_mode;
        self.tick.ribbon = if mode == 0 { curves::ribbon_factor(self.bend) } else { 1.0 };
        self.tick.wheel = self.bend * curves::BEND_SEMITONES[mode];
        for (index, voice) in self.voices.iter_mut().enumerate() {
            if voice.is_idle() {
                self.assigner.free(index);
                continue;
            }
            voice.control(panels, globals, &self.tick, self.sample_rate, self.tick_samples as f64);
        }
    }
}

impl Default for Cs80 {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for Cs80 {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "CS-80".into(), version: "0.1.0".into(), author: "Phosphor".into(), category: PluginCategory::Instrument }
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.sample_rate = sample_rate;
        self.tick = Tick::at_rest(sample_rate, self.tick_samples);
        self.chorus.init(sample_rate);
        self.coupling = Coupling::new(sample_rate);
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        if outputs.is_empty() {
            return;
        }
        let sr = self.sample_rate;
        let Levers { panels, globals, ring, chorus, live } = self.levers();
        let gain = f64::from(self.params[P_VOLUME]) * OUTPUT_TRIM;

        let mut scratch = [0; MAX_EVENTS];
        let order = in_order(midi_events, &mut scratch);
        let mut next = 0;
        let stereo = outputs.len() >= 2;

        for i in 0..outputs[0].len() {
            while next < order.len() && midi_events[order[next]].sample_offset as usize <= i {
                self.handle(&midi_events[order[next]], &panels, &globals);
                next += 1;
            }
            if self.until_tick == 0 {
                self.control(&panels, &globals);
                self.until_tick = self.tick_samples;
            }
            self.until_tick -= 1;

            let sources = [0, 1].map(|c| if live[c] { self.sources[c].tick(&panels[c], sr) } else { (0.0, 0.0) });
            let mut mono = 0.0;
            for voice in &mut self.voices {
                mono += voice.tick(&panels, &sources, live);
            }
            let mono = self.ring.process(mono, &ring, sr);
            let (left, right) = self.chorus.process(mono as f32, &chorus, sr);
            let (left, right) = (left * gain as f32, right * gain as f32);
            let (left, right) = (soft_saturate(self.coupling.tick(0, left)), soft_saturate(self.coupling.tick(1, right)));
            if stereo {
                outputs[0][i] = left;
                outputs[1][i] = right;
            } else {
                outputs[0][i] = 0.5 * (left + right);
            }
        }
        self.settle_idle();
    }

    /// Every voice finished, the chorus line empty and the output capacitor
    /// settled. The ring modulator is silent with nothing to modulate, so
    /// only its oscillator, the sub oscillator, the PWM oscillators and
    /// noise, the chorus sweep and the control ticks still move, and
    /// [`Plugin::rest`] moves them.
    fn at_rest(&self) -> bool {
        self.voices.iter().all(Voice::is_idle)
            && self.coupling.is_silent()
            && self.chorus.is_silent(&ChorusPanel::read(&self.params))
    }

    fn rest(&mut self, frames: usize) {
        let sr = self.sample_rate;
        let Levers { panels, globals, ring, chorus, live } = self.levers();
        for _ in 0..frames {
            if self.until_tick == 0 {
                self.control(&panels, &globals);
                self.until_tick = self.tick_samples;
            }
            self.until_tick -= 1;
            // The sources are drawn whether or not a voice takes them, as
            // `process` draws them: the noise's stream moves on.
            for c in 0..2 {
                if live[c] {
                    self.sources[c].tick(&panels[c], sr);
                }
            }
        }
        self.ring.idle(frames, &ring, sr);
        self.chorus.idle(frames, &chorus, sr);
        self.settle_idle();
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        (index < PARAM_COUNT).then(|| ParameterInfo {
            name: PARAM_NAMES[index].into(),
            min: 0.0,
            max: 1.0,
            default: PARAM_DEFAULTS[index],
            unit: if param_seconds(index, 0.5).is_some() {
                "s".into()
            } else if param_hz(index, 0.5).is_some() {
                "Hz".into()
            } else {
                "".into()
            },
        })
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        if let Some(p) = self.params.get_mut(index) {
            *p = phosphor_plugin::clamp_parameter(value);
        }
        if index == P_PATCH {
            self.follow_patch();
        }
    }

    fn reset(&mut self) {
        self.kill_all();
        self.bend = 0.0;
        self.until_tick = 0;
    }
}
