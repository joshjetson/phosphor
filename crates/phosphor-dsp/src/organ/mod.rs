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
mod console;
mod curves;
mod keys;
mod leslie;
mod panel;
mod percussion;
mod perform;
mod pictures;
mod preamp;
pub mod registration;
mod scanner;
mod tonewheel;

#[cfg(test)]
mod tests;

pub use bank::{PATCH_COUNT, PATCH_NAMES};
pub use panel::*;
pub use pictures::{Set, FOOTAGES};

use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use crate::level::{db_to_gain, soft_saturate};
use crate::midi::{in_order, MAX_EVENTS};

use console::Console;
use curves::PEDAL_CONTACTS;
use keys::busses::Busses;
use keys::click::Click;
use keys::contacts::{BUSSES, MANUAL, PEDAL};
use keys::{Key, Keyboard, Manual};
use leslie::Leslie;
use percussion::Percussion;
use perform::Performance;
use preamp::Preamp;
use scanner::Scanner;
use tonewheel::ToneGenerator;

/// The level the console's stages work at, from the manuals' own units
/// (one wheel at a drawbar fully out is 1): a full registration's
/// two-handed chord peaks near 1, where the drive's and the Leslie
/// amplifier's curves are set. Fixed, and apart from the output trim, so
/// matching the organ's loudness to the other instruments cannot change
/// how hard its tubes are pushed.
const CONSOLE_SCALE: f64 = 0.1;

/// Fixed headroom trim on the output, after the level knob: lands the bank's
/// median program at the loudness of the other instruments (see
/// `OUTPUT_TRIM` in dx7.rs for the reasoning and
/// `instruments_are_level_matched` for the check).
///
/// Measured (`examples/levels.rs`): the bank's median by triad RMS is 12
/// Theatre Tibia, at −32.3 dBFS with this trim, among the other banks'
/// medians (−38.7 to −30.4); the default program's triad peaks at −18 dBFS.
/// An organ sustains, so its RMS stands nearer its peak than a plucked
/// patch's does, and it is matched on RMS as the keyboards are. The loudest
/// program, Big Chords, peaks at 0.40 on an eight-note chord at velocity
/// 127, well under the saturator's knee.
const OUTPUT_TRIM: f32 = 0.2;

pub struct B3Organ {
    pub params: [f32; PARAM_COUNT],
    generator: ToneGenerator,
    keyboard: Keyboard,
    upper: Busses<BUSSES>,
    lower: Busses<BUSSES>,
    pedal: Busses<PEDAL_CONTACTS>,
    click: Click,
    /// The upper manual's percussion source busbar — every held key on it,
    /// at a fixed tap — and the circuit that strikes it.
    percussion_source: Busses<BUSSES>,
    percussion: Percussion,
    scanner: Scanner,
    preamp: Preamp,
    leslie: Leslie,
    performance: Performance,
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
            percussion_source: Busses::new(curves::wheel_level),
            percussion: Percussion::new(),
            scanner: Scanner::new(44_100.0),
            preamp: Preamp::new(44_100.0),
            leslie: Leslie::new(44_100.0),
            performance: Performance::default(),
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
        self.percussion_source.clear();
        self.percussion.all_up();
    }

    /// `key` goes down or comes up, at `velocity`. An upper key also moves
    /// the percussion: its source busbar, and its trigger.
    fn move_key(&mut self, console: &Console, key: Key, down: bool, velocity: u8) {
        let row = &MANUAL[usize::from(key.number)];
        let click = &mut self.click;
        match key.manual {
            Manual::Upper => {
                if down {
                    self.percussion_source.press(row);
                    self.percussion.key_down(console.percussion.is_some());
                } else {
                    self.percussion_source.release(row);
                    if self.keyboard.held(Manual::Upper) == 0 {
                        self.percussion.all_up();
                    }
                }
                keys::move_key(&mut self.upper, Some(&self.percussion_source), click, key, row, down, velocity);
            }
            Manual::Lower => keys::move_key(&mut self.lower, None, click, key, row, down, velocity),
            Manual::Pedal => keys::move_key(&mut self.pedal, None, click, key, &PEDAL[usize::from(key.number)], down, velocity),
        }
    }

    fn handle(&mut self, event: &MidiEvent, console: &Console) {
        let channel = event.status & 0x0F;
        match (event.status & 0xF0, event.data1, event.data2) {
            (0x90, note, velocity) if velocity > 0 => {
                if let Some(key) = self.keyboard.note_on(console.routing, channel, note) {
                    self.move_key(console, key, true, velocity);
                }
            }
            (0x80 | 0x90, note, velocity) => {
                if let Some(key) = self.keyboard.note_off(channel, note) {
                    // A note-off without a release velocity is let go at
                    // the middle speed.
                    self.move_key(console, key, false, if velocity == 0 { 64 } else { velocity });
                }
            }
            (0xB0, 120 | 123, _) => self.release_all(),
            (0xB0, number, value) => self.performance.controller(number, value, console.sustain_leslie),
            _ => {}
        }
    }

    /// Read the panel for a block of `frames` and set every part by it: the
    /// drawbars glide, and the generator is retuned only when its knobs
    /// moved.
    fn follow_panel(&mut self, frames: usize) -> Console {
        let console = Console::read(&self.params);
        self.upper.set_gains(console.upper, frames);
        self.lower.set_gains(console.lower, frames);
        self.pedal.set_gains(console.pedal, frames);
        self.percussion_source.set_gains(console.percussion_source, frames);
        if let Some(tablets) = console.percussion {
            self.percussion.set_tablets(tablets);
        }
        self.click.set_depth(console.click);
        let pedal = self.performance.expression(console.expression);
        self.preamp.set_expression(curves::expression_gains(f64::from(pedal), console.soft));
        let speed = self.performance.speed(console.leslie.speed);
        self.leslie.begin_block(leslie::Settings { speed, ..console.leslie }, frames);
        if self.tuned_at != Some(console.tune.to_bits()) {
            self.tuned_at = Some(console.tune.to_bits());
            self.generator.set_speed(self.sample_rate, curves::tune_ratio(console.tune));
        }
        if self.leaked_at != Some(console.leakage.to_bits()) {
            self.leaked_at = Some(console.leakage.to_bits());
            self.generator.set_leakage(curves::leakage_db(console.leakage).map_or(0.0, db_to_gain) as f32);
        }
        console
    }

    /// The end of a block: every drawbar glide lands.
    fn end_block(&mut self) {
        self.upper.end_block();
        self.lower.end_block();
        self.pedal.end_block();
        self.percussion_source.end_block();
    }

    /// The console's moving parts where the panel has them, at once: a
    /// render from the top begins neither with a swell nor with the rotors
    /// spinning up.
    fn settle(&mut self) {
        let console = Console::read(&self.params);
        self.preamp.snap(curves::expression_gains(f64::from(console.expression), console.soft));
        self.leslie.reset(console.leslie);
    }

    /// One sample of the whole organ: the wheels turn, each manual sums
    /// them through its busbars and its moving contacts, the percussion
    /// strikes its own busbar, and the console's output stages follow.
    #[inline]
    fn next_sample(&mut self, console: &Console) -> (f32, f32) {
        let wheels = self.generator.tick();
        self.upper.glide();
        self.lower.glide();
        self.pedal.glide();
        self.percussion_source.glide();
        let moving = self.click.play(wheels);
        let [upper, lower, pedal] = moving.manuals;
        let upper = self.upper.play(wheels) + upper;
        let lower = (self.lower.play(wheels) + lower) + (self.pedal.play(wheels) + pedal);
        let percussion = self.percussion.play(self.percussion_source.play(wheels) + moving.percussion);
        // Each manual through the scanner or round it, by its tablet; the
        // percussion joins after, so it never wobbles.
        let (wet, dry) = match (console.vibrato_upper, console.vibrato_lower) {
            (true, true) => (upper + lower, 0.0),
            (true, false) => (upper, lower),
            (false, true) => (lower, upper),
            (false, false) => (0.0, upper + lower),
        };
        let vibrato = if console.vibrato_upper || console.vibrato_lower { self.scanner.play(wet, console.vibrato) } else { 0.0 };
        let organ = f64::from(dry + vibrato + percussion) * CONSOLE_SCALE;
        let (left, right) = self.leslie.play(self.preamp.play(organ, console.drive) as f32);
        let gain = console.level * OUTPUT_TRIM;
        (soft_saturate(left * gain), soft_saturate(right * gain))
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
        self.percussion.set_rate(sample_rate);
        self.scanner = Scanner::new(sample_rate);
        self.preamp = Preamp::new(sample_rate);
        self.leslie = Leslie::new(sample_rate);
        self.settle();
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        if outputs.is_empty() {
            return;
        }
        let frames = outputs[0].len();
        let console = self.follow_panel(frames);

        let mut scratch = [0; MAX_EVENTS];
        let order = in_order(midi_events, &mut scratch);
        let mut next_event = 0;
        let (left, right) = outputs.split_at_mut(1);
        let mut right = right.first_mut();

        for (i, left) in left[0].iter_mut().enumerate() {
            while next_event < order.len() && midi_events[order[next_event]].sample_offset as usize <= i {
                self.handle(&midi_events[order[next_event]], &console);
                next_event += 1;
            }
            let (l, r) = self.next_sample(&console);
            *left = l;
            if let Some(right) = right.as_deref_mut() {
                right[i] = r;
            }
        }
        self.end_block();
    }

    /// Every key up, and nothing left sounding anywhere in the console: the
    /// busbars carry nothing, no contact is moving, and every filter and
    /// line from the percussion to the Leslie's air is empty. What still
    /// moves — the wheels, the scanner, the rotors, the percussion's
    /// recharge, the pedal's glide — [`Plugin::rest`] moves.
    fn at_rest(&self) -> bool {
        self.keyboard.is_empty()
            && [&self.upper, &self.lower, &self.percussion_source].iter().all(|b| b.is_silent())
            && self.pedal.is_silent()
            && self.click.is_silent()
            && self.percussion.is_silent()
            && self.scanner.is_silent()
            && self.preamp.is_silent()
            && self.leslie.is_silent()
    }

    /// The block's panel read as `process` reads it, then everything that
    /// turns on with no key down turned as far as `frames` samples of
    /// `process` would have turned it. The scanner turns only while a
    /// manual plays through it, as it does in `next_sample`.
    fn rest(&mut self, frames: usize) {
        let console = self.follow_panel(frames);
        self.generator.idle(frames);
        self.percussion.idle(frames);
        if console.vibrato_upper || console.vibrato_lower {
            self.scanner.idle(frames);
        }
        self.preamp.idle(frames);
        self.leslie.idle(frames);
        self.end_block();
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
        self.percussion.reset();
        self.scanner.reset();
        self.performance.reset();
        self.settle();
        self.generator.reset();
    }
}
