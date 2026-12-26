//! The Hammond B-3 organ and its Leslie speaker.
//!
//! Built the way the instrument is: a generator of 91 wheels turning all
//! the time, phase-locked through their gears ([`tonewheel`]); keys that
//! close nine contacts each onto nine busbars, and drawbars that tap those
//! busbars on a transformer ([`keys`]); then the percussion, the scanner
//! vibrato, the preamp and the rotating speaker.
//!
//! The cost of a sample does not depend on how many keys are down. The
//! generator turns all 91 wheels every sample, as the real one does, and
//! each manual's signal is one sum over the wheels — each wheel weighted by
//! the drawbars of every busbar a held key connects it to — so a key is
//! nine counts changing, and a full chord costs what one note does.
//!
//! # Sources
//!
//! - Hammond Organ Service Manual, models A to B-3, C-3, RT-3, A-100 (the
//!   generator, the contacts, the drawbar taps, the percussion and vibrato
//!   circuits).
//! - The tonewheel gear table, goodeveca.net/RotorOrgan/ToneWheelSpec.html,
//!   and HammondWiki's pages on the generator, drawbars, key click,
//!   percussion and the scanner.
//! - Leslie 122 user and service manuals (crossover, rotors, motors).
//! - Smith, Serafin, Abel and Berners, "Doppler Simulation and the
//!   Leslie", DAFx-02 (the rotating horn as a moving read point).
//! - setBfree's published defaults where no measurement was found; every
//!   such number says so where it is used. Facts only: no code or table of
//!   setBfree's is in this one.

mod bank;
mod curves;
mod keys;
mod panel;
mod tonewheel;

#[cfg(test)]
mod tests;

pub use bank::{PATCH_COUNT, PATCH_NAMES};
pub use panel::*;

use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use crate::level::soft_saturate;
use crate::midi::{in_order, MAX_EVENTS};

use curves::{drawbar_gain, pedal_gains, PEDAL_CONTACTS};
use keys::busses::Busses;
use keys::click::Click;
use keys::contacts::{BUSSES, MANUAL, PEDAL};
use keys::{Key, Keyboard, Manual, Routing};
use tonewheel::ToneGenerator;

/// Fixed headroom trim on the output, after the level knob: lands the bank's
/// median program at the loudness of the other instruments (see
/// `OUTPUT_TRIM` in dx7.rs for the reasoning and
/// `instruments_are_level_matched` for the check).
const OUTPUT_TRIM: f32 = 0.04;

/// One manual's drawbar gains, from the set its adjust key has chosen.
fn manual_gains(params: &[f32; PARAM_COUNT], set_switch: usize, b_set: usize, a_set: usize) -> [f32; BUSSES] {
    let first = if is_on(params[set_switch]) { b_set } else { a_set };
    std::array::from_fn(|bar| drawbar_gain(drawbar_position(params[first + bar])) as f32)
}

pub struct B3Organ {
    pub params: [f32; PARAM_COUNT],
    generator: ToneGenerator,
    keyboard: Keyboard,
    upper: Busses<BUSSES>,
    lower: Busses<BUSSES>,
    pedal: Busses<PEDAL_CONTACTS>,
    click: Click,
    sample_rate: f64,
    /// The tuning and leakage knobs the generator was last set from, as
    /// bits; `None` until it has been.
    tuned_at: Option<u32>,
    leaked_at: Option<u32>,
    last_patch_index: usize,
}

impl B3Organ {
    #[must_use]
    pub fn new() -> Self {
        Self {
            params: PARAM_DEFAULTS,
            generator: ToneGenerator::new(),
            keyboard: Keyboard::new(),
            upper: Busses::new(curves::wheel_level),
            lower: Busses::new(curves::wheel_level),
            pedal: Busses::new(curves::wheel_level),
            click: Click::new(),
            sample_rate: 44_100.0,
            tuned_at: None,
            leaked_at: None,
            last_patch_index: patch_index(PARAM_DEFAULTS[P_PATCH]),
        }
    }

    /// A patch knob that has moved to a new program loads it, keeping the
    /// performance controls.
    fn follow_patch(&mut self) {
        let index = patch_index(self.params[P_PATCH]);
        if index != self.last_patch_index {
            self.last_patch_index = index;
            self.params = params_for_patch_keeping(self.params[P_PATCH], &self.params);
        }
    }

    /// Every key up, at once.
    fn release_all(&mut self) {
        self.keyboard.clear();
        self.upper.clear();
        self.lower.clear();
        self.pedal.clear();
        self.click.clear();
    }

    /// `key` goes down or comes up, at `velocity`.
    fn move_key(&mut self, key: Key, down: bool, velocity: u8) {
        let number = usize::from(key.number);
        let click = &mut self.click;
        match key.manual {
            Manual::Upper => keys::move_key(&mut self.upper, click, key, &MANUAL[number], down, velocity),
            Manual::Lower => keys::move_key(&mut self.lower, click, key, &MANUAL[number], down, velocity),
            Manual::Pedal => keys::move_key(&mut self.pedal, click, key, &PEDAL[number], down, velocity),
        }
    }

    fn handle(&mut self, event: &MidiEvent, routing: Routing) {
        let channel = event.status & 0x0F;
        match (event.status & 0xF0, event.data1, event.data2) {
            (0x90, note, velocity) if velocity > 0 => {
                if let Some(key) = self.keyboard.note_on(routing, channel, note) {
                    self.move_key(key, true, velocity);
                }
            }
            (0x80 | 0x90, note, velocity) => {
                if let Some(key) = self.keyboard.note_off(channel, note) {
                    // A note-off without a release velocity is let go at
                    // the middle speed.
                    self.move_key(key, false, if velocity == 0 { 64 } else { velocity });
                }
            }
            (0xB0, 120 | 123, _) => self.release_all(),
            _ => {}
        }
    }

    /// Read the panel for a block of `frames`: the drawbars, and the
    /// generator's tuning and leakage when they moved.
    fn follow_panel(&mut self, frames: usize) -> Routing {
        let p = &self.params;
        self.upper.set_gains(manual_gains(p, P_UPPER_SET, P_UPPER_B, P_UPPER_A), frames);
        self.lower.set_gains(manual_gains(p, P_LOWER_SET, P_LOWER_B, P_LOWER_A), frames);
        self.pedal.set_gains(pedal_gains(drawbar_position(p[P_PEDAL_16]), drawbar_position(p[P_PEDAL_8])), frames);
        self.click.set_depth(p[P_CLICK]);
        let routing =
            Routing { mode: keys_mode(p[P_KEYS]), split: split_note(p[P_SPLIT]), pedal_split: split_note(p[P_PEDAL_SPLIT]) };
        let (tune, leakage) = (p[P_TUNE], p[P_LEAKAGE]);
        if self.tuned_at != Some(tune.to_bits()) {
            self.tuned_at = Some(tune.to_bits());
            self.generator.set_speed(self.sample_rate, curves::tune_ratio(tune));
        }
        if self.leaked_at != Some(leakage.to_bits()) {
            self.leaked_at = Some(leakage.to_bits());
            self.generator.set_leakage(curves::leakage_db(leakage).map_or(0.0, curves::db_to_gain) as f32);
        }
        routing
    }
}

impl Default for B3Organ {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for B3Organ {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "B3 Organ".into(),
            version: "0.1.0".into(),
            author: "Phosphor".into(),
            category: PluginCategory::Instrument,
        }
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.sample_rate = sample_rate;
        self.tuned_at = None;
        self.click.set_rate(sample_rate);
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        if outputs.is_empty() {
            return;
        }
        let frames = outputs[0].len();
        let routing = self.follow_panel(frames);
        let gain = (curves::db_to_gain(curves::level_db(self.params[P_LEVEL])) as f32) * OUTPUT_TRIM;

        let mut scratch = [0; MAX_EVENTS];
        let order = in_order(midi_events, &mut scratch);
        let mut next_event = 0;
        let (left, right) = outputs.split_at_mut(1);
        let mut right = right.first_mut();

        for (i, left) in left[0].iter_mut().enumerate() {
            while next_event < order.len() && midi_events[order[next_event]].sample_offset as usize <= i {
                self.handle(&midi_events[order[next_event]], routing);
                next_event += 1;
            }
            let wheels = self.generator.tick();
            self.upper.glide();
            self.lower.glide();
            self.pedal.glide();
            let [upper, lower, pedal] = self.click.play(wheels);
            let manuals = (self.upper.play(wheels) + upper) + (self.lower.play(wheels) + lower) + (self.pedal.play(wheels) + pedal);
            let out = soft_saturate(manuals * gain);
            *left = out;
            if let Some(right) = right.as_deref_mut() {
                right[i] = out;
            }
        }
        self.upper.end_block();
        self.lower.end_block();
        self.pedal.end_block();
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
            unit: "".into(),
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
        self.release_all();
        self.click.reset();
        self.generator.reset();
    }
}
