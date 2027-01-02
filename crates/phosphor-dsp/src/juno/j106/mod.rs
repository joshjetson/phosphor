//! Roland Juno-106: six voices on the Juno's DCO, IR3109 ladder and BBD
//! chorus, every control voltage computed by one CPU on a 4.23 ms tick, 236
//! times a second.
//!
//! What makes it a 106 and not a 60, each in its own file:
//!
//! - [`firmware`]: the voice CPU's main loop. Envelopes, the LFO and its
//!   delay, pitch and portamento, and the VCF's CV sum are worked once a
//!   tick in the CPU's own integers ([`curves`] has every law, written as
//!   the formulas behind the ROM's tables). So the attack is a straight line
//!   and the quickest one a 4.2 ms step, and every sweep moves in steps.
//! - [`voice`]: the analog voltages ramp from tick to tick; the DCO's ramp
//!   rises (the 60's falls) and takes a new pitch only at its reset.
//! - [`circuits`]: one high-pass after the six voices are summed, its first
//!   position a ten-decibel bass boost, and the 106's chorus.
//! - [`assign`]: POLY 1, POLY 2 and the hidden unison, as a visible switch.
//! - the bender: pitch, filter and the lever's vibrato, from a keyboard's
//!   pitch and mod wheels.
//!
//! The factory bank is the instrument's own 128 patches in their own bytes
//! ([`patch`]), the panel is laid out as the hardware's ([`panel`]), and its
//! pictures are drawn through the same laws ([`pictures`]).

mod assign;
mod circuits;
mod curves;
mod env_digital;
mod firmware;
mod library;
mod panel;
mod patch;
mod pictures;
mod voice;

#[cfg(test)]
mod tests;

pub use panel::*;
pub use pictures::{amp_env, filter_corner_hz, filter_db, filter_env, lfo_picture, osc_picture, picture_controls};
pub use patch::{
    bank_name, patch_hint, Hint, BANK_COUNT, BANK_NAMES, BANK_SIZES, FACTORY_BANKS, FACTORY_COUNT,
    PATCHES_PER_BANK, PATCH_COUNT, PATCH_LABELS, PATCH_NAMES, PATCH_NUMBERS,
};

use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use crate::bbd_chorus::BbdChorus;
use crate::dc_block::{Coupling, DcBlock};
use crate::level::soft_saturate;
use crate::midi::{in_order, MAX_EVENTS};
use crate::switch::selector;

use super::bender::Bender;
use super::dco::MixLevels;
use super::noise::NoiseGen;
use super::switches;
use super::COUPLING_HZ;
use assign::Assigner;
use circuits::{OutputHpf, CHORUS};
use curves::TICK_SECONDS;
use firmware::{Cv, Firmware, Settings, VOICES};
use voice::Voice;

/// Fixed headroom trim on the output, after the level slider: lands the
/// bank's median patch at the loudness of the other instruments (see
/// `OUTPUT_TRIM` in dx7.rs for the reasoning and
/// `instruments_are_level_matched` for the check).
///
/// Raised from 0.021 when the pulse was coupled into the filter. The DC
/// level a narrowed pulse used to leave on 72 of the patches had been
/// counted as loudness, the median's included; with it gone the median, now
/// A81 GONG, measured 4 dB down (`examples/levels.rs -- median`), and this
/// puts it back where the bank's median stood, at a triad RMS of 0.020.
const OUTPUT_TRIM: f32 = 0.0335;

/// The audio side of the panel: the mixer, the resonance, the two output
/// switches and the level. Read once a block, like the firmware's settings.
#[derive(Debug, Clone, Copy)]
struct Tone {
    levels: MixLevels,
    resonance: f64,
    hpf: usize,
    chorus: usize,
    gain: f32,
}

impl Tone {
    fn from_panel(p: &[f32; PARAM_COUNT]) -> Self {
        let on = |index: usize| selector(p[index], 2) == 1;
        Self {
            levels: MixLevels {
                saw: on(P_SAW),
                pulse: on(P_PULSE),
                sub: curves::sub_gain(byte(p[P_SUB])),
                noise: curves::noise_gain(byte(p[P_NOISE])),
            },
            resonance: f64::from(byte(p[P_RESO])) / 127.0,
            hpf: selector(p[P_HPF], 4),
            chorus: switches::chorus(p[P_CHORUS]),
            gain: curves::level_gain(byte(p[P_LEVEL])) as f32 * OUTPUT_TRIM,
        }
    }
}

pub struct Juno106Synth {
    pub params: [f32; PARAM_COUNT],
    cpu: Firmware,
    assigner: Assigner,
    voices: [Voice; VOICES],
    /// The voice sum's coupling capacitor, and its pole at the rate.
    coupling: DcBlock,
    coupling_pole: f64,
    hpf: OutputHpf,
    chorus: Option<BbdChorus>,
    /// The output jack's own coupling, after the chorus. The lines bend
    /// what they carry, and a bend on a lopsided wave — an organ's narrow
    /// pulse — leaves an offset the voice sum's coupling cannot see: nearly
    /// 3% of B25 ORG BELL's level before this was here.
    output: Coupling,
    noise: NoiseGen,
    bender: Bender,
    sample_rate: f64,
    /// How far through the current tick, in ticks.
    tick_phase: f64,
    /// One sample, in ticks.
    tick_step: f64,
    last_patch_index: usize,
}

impl Juno106Synth {
    #[must_use]
    pub fn new() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: PARAM_DEFAULTS,
            cpu: Firmware::new(),
            assigner: Assigner::new(),
            voices: std::array::from_fn(Voice::new),
            coupling: DcBlock::new(),
            coupling_pole: DcBlock::coefficient(COUPLING_HZ, sample_rate),
            hpf: OutputHpf::new(sample_rate),
            chorus: None,
            output: Coupling::new(sample_rate),
            noise: NoiseGen::new(sample_rate),
            bender: Bender::default(),
            sample_rate,
            tick_phase: 0.0,
            tick_step: 1.0 / (TICK_SECONDS * sample_rate),
            last_patch_index: patch_index(PARAM_DEFAULTS[P_PATCH]),
        }
    }

    /// A patch knob that has moved to a new patch loads it, keeping the
    /// performance controls, as the instrument does.
    fn follow_patch(&mut self) {
        let index = patch_index(self.params[P_PATCH]);
        if index != self.last_patch_index {
            self.last_patch_index = index;
            self.params = params_for_patch_keeping(self.params[P_PATCH], &self.params);
        }
    }

    fn kill_all(&mut self) {
        self.cpu.kill();
        self.assigner.reset();
        for voice in &mut self.voices {
            voice.kill();
        }
        self.coupling.reset();
        self.output.reset();
        self.hpf.reset();
        if let Some(chorus) = &mut self.chorus {
            chorus.clear();
        }
    }

    /// One sample of everything that runs whether a voice sounds or not:
    /// the CPU's loop, once a tick, setting every voltage for every voice,
    /// and the noise source, whose sample it answers.
    #[inline]
    fn control(&mut self, settings: &Settings, resonance: f64) -> f64 {
        self.tick_phase += self.tick_step;
        if self.tick_phase >= 1.0 {
            self.tick_phase -= 1.0;
            let mut cvs = [Cv::SILENT; VOICES];
            self.cpu.tick(settings, self.bender, &mut cvs);
            for (voice, cv) in self.voices.iter_mut().zip(&cvs) {
                voice.follow(cv, resonance, self.sample_rate, self.tick_step);
            }
        }
        self.noise.tick()
    }

    fn handle(&mut self, event: &MidiEvent, mode: Assign) {
        if self.bender.follow(event) {
            return;
        }
        match (event.status & 0xF0, event.data1, event.data2) {
            (0x90, note, velocity) if velocity > 0 => {
                // The first key after every key was up starts the LFO's
                // delay; a key added to a chord does not.
                if !self.assigner.any_held() {
                    self.cpu.rearm_delay();
                }
                self.assigner.note_on(mode, &mut self.cpu, note);
            }
            (0x80 | 0x90, note, _) => self.assigner.note_off(mode, &mut self.cpu, note),
            (0xB0, 120, _) => self.kill_all(),
            (0xB0, 123, _) => self.assigner.release_all(&mut self.cpu),
            _ => {}
        }
    }
}

impl Default for Juno106Synth {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for Juno106Synth {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Juno-106".into(),
            version: "0.1.0".into(),
            author: "Phosphor".into(),
            category: PluginCategory::Instrument,
        }
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.sample_rate = sample_rate;
        self.tick_step = 1.0 / (TICK_SECONDS * sample_rate);
        self.coupling_pole = DcBlock::coefficient(COUPLING_HZ, sample_rate);
        self.hpf = OutputHpf::new(sample_rate);
        self.chorus = Some(BbdChorus::new(sample_rate));
        self.output = Coupling::new(sample_rate);
        self.noise = NoiseGen::new(sample_rate);
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        if outputs.is_empty() {
            return;
        }
        let settings = Settings::from_panel(&self.params);
        let tone = Tone::from_panel(&self.params);
        let mode = Assign::from_knob(self.params[P_ASSIGN]);
        let sr = self.sample_rate;

        let mut scratch = [0; MAX_EVENTS];
        let order = in_order(midi_events, &mut scratch);
        let mut next_event = 0;
        let stereo = outputs.len() >= 2;

        for i in 0..outputs[0].len() {
            while next_event < order.len() && midi_events[order[next_event]].sample_offset as usize <= i {
                self.handle(&midi_events[order[next_event]], mode);
                next_event += 1;
            }

            let noise = self.control(&settings, tone.resonance);
            let mut mono = 0.0;
            for voice in &mut self.voices {
                if !voice.is_quiet() {
                    mono += voice.process(&tone.levels, noise, tone.resonance);
                }
            }
            // No letting go here, however small the coupling's tail: the
            // chorus hisses for as long as anything but exact zero reaches
            // it, so emptying the tail early would end the hiss early and
            // change every song that has one.
            let mono = self.hpf.process(self.coupling.tick(mono, self.coupling_pole), tone.hpf) as f32;

            let (left, right) = match &mut self.chorus {
                Some(chorus) => chorus.play(mono, tone.chorus, &CHORUS, sr),
                None => (mono, mono),
            };
            let left = soft_saturate(self.output.tick(0, left * tone.gain));
            let right = soft_saturate(self.output.tick(1, right * tone.gain));
            if stereo {
                outputs[0][i] = left;
                outputs[1][i] = right;
            } else {
                outputs[0][i] = (left + right) * 0.5;
            }
        }
    }

    /// Every key up, every envelope at nothing and every voice quiet, and
    /// nothing left in the couplings, the high-pass or the chorus lines,
    /// their hiss stopped: a quiet voice is not run, so silence in is
    /// silence out. An envelope still falling is not rest even with its
    /// voice quiet on the GATE switch, for turning the switch to ENV would
    /// open the VCA on it. The CPU's loop still turns — its LFO
    /// and delay, the envelopes and glides, the voltages it hands each
    /// voice — and so does the noise source; [`Plugin::rest`] turns them.
    fn at_rest(&self) -> bool {
        self.voices.iter().all(Voice::is_quiet)
            && self.cpu.is_silent()
            && self.coupling.is_silent()
            && self.hpf.is_silent()
            && self.output.is_silent()
            && self.chorus.as_ref().is_none_or(|c| c.is_silent_at(switches::chorus(self.params[P_CHORUS]), &CHORUS))
    }

    /// The block's panel read as `process` reads it, then the CPU's ticks
    /// and the noise run for `frames` samples exactly as `process` runs
    /// them, and the chorus sweep turned as far.
    fn rest(&mut self, frames: usize) {
        let settings = Settings::from_panel(&self.params);
        let tone = Tone::from_panel(&self.params);
        for _ in 0..frames {
            self.control(&settings, tone.resonance);
        }
        if let Some(chorus) = &mut self.chorus {
            chorus.idle_at(frames, tone.chorus, &CHORUS, self.sample_rate);
        }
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
            unit: match index {
                P_ATTACK | P_DECAY | P_RELEASE => "s".into(),
                P_LFO_RATE | P_CUTOFF => "Hz".into(),
                _ => "".into(),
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
        self.bender.centre();
        self.tick_phase = 0.0;
    }
}
