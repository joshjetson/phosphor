//! One voice: the pair of M-boards the assigner fires together, Channel I
//! and Channel II, and what belongs to the key rather than to a channel —
//! its velocity, its own pressure, the initial pitch bend, portamento or
//! glissando, and where the ribbon held it when the key came up.

use super::channel::ChannelPanel;
use super::curves;
use super::globals::Globals;
use super::layer::{Layer, LayerTick};

/// How quickly a key's pressure follows the keyboard: the control
/// voltage's own smoothing, about 10 ms (E), so the 128 steps of a MIDI
/// pressure never zipper.
pub(super) const PRESSURE_SECONDS: f64 = 0.010;

/// What the whole instrument says to every voice at a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tick {
    /// The sub oscillator, −1..1.
    pub(super) sub: f64,
    /// The ribbon's factor and a wheel's bend in semitones, now.
    pub(super) ribbon: f64,
    pub(super) wheel: f64,
    /// Seconds in a tick.
    pub(super) seconds: f64,
    /// The pressure smoothing's step at the tick rate.
    pub(super) pressure_step: f64,
    /// The initial bend's decay over one tick: it slides most of the way
    /// up in [`curves::INITIAL_BEND_SECONDS`], three time constants.
    pub(super) bend_decay: f64,
    /// The drift walk's step and coefficient at the tick rate.
    pub(super) slop: (f64, f64),
}

impl Tick {
    /// Nothing moving yet, for ticks `samples` apart at `sr`.
    pub(super) fn at_rest(sr: f64, samples: usize) -> Self {
        let seconds = samples as f64 / sr;
        Self {
            sub: 0.0,
            ribbon: 1.0,
            wheel: 0.0,
            seconds,
            pressure_step: crate::filter::OnePole::coefficient(1.0 / (std::f64::consts::TAU * PRESSURE_SECONDS), 1.0 / seconds),
            bend_decay: (-3.0 * seconds / curves::INITIAL_BEND_SECONDS).exp(),
            slop: super::layer::slop_rates(1.0 / seconds),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Voice {
    pub(super) layers: [Layer; 2],
    pub(super) note: u8,
    /// Whether the key is down (or held by the pedal).
    pub(super) gate: bool,
    velocity: f64,
    pressure: f64,
    pub(super) pressure_target: f64,
    /// Where portamento has the pitch, in semitones.
    glide: f64,
    /// The initial bend still to slide away, semitones (negative: flat).
    bend: f64,
    /// The ribbon's factor while the key is down, and where it was left
    /// when the key came up: a released voice keeps its pitch (E [GX
    /// p.47]).
    ribbon: f64,
    /// Which of the eight this is.
    index: usize,
}

impl Voice {
    pub(super) fn new(index: usize) -> Self {
        Self {
            layers: [Layer::new(2 * index), Layer::new(2 * index + 1)],
            note: 60,
            gate: false,
            velocity: 0.0,
            pressure: 0.0,
            pressure_target: 0.0,
            glide: 60.0,
            bend: 0.0,
            ribbon: 1.0,
            index,
        }
    }

    /// A key struck on this voice at `velocity` (0..1), gliding from
    /// `from` when portamento is on.
    pub(super) fn strike(&mut self, note: u8, velocity: f64, from: Option<u8>, globals: &Globals) {
        self.note = note;
        self.gate = true;
        self.velocity = velocity;
        self.pressure = 0.0;
        self.pressure_target = 0.0;
        self.glide = match from {
            Some(from) if globals.porta > 0.0 => f64::from(from),
            _ => f64::from(note),
        };
        self.bend = -globals.initial_bend * velocity;
        for layer in &mut self.layers {
            layer.gate_on();
        }
    }

    /// The key up: the release runs, the SUSTAIN lever's longer one when
    /// the lever is up.
    pub(super) fn release(&mut self) {
        self.gate = false;
        for layer in &mut self.layers {
            layer.gate_off();
        }
    }

    /// SUSTAIN mode II: the next strike cuts a sustained note back to its
    /// own release.
    pub(super) fn cut_sustain(&mut self) {
        for layer in &mut self.layers {
            layer.sustained = false;
        }
    }

    /// Back to exactly as built, layers and all: oscillators where they
    /// started and drift at the start of its walk, so a reset instrument
    /// renders as a new one does.
    pub(super) fn kill(&mut self) {
        *self = Self::new(self.index);
    }

    pub(super) fn is_idle(&self) -> bool {
        self.layers.iter().all(Layer::is_idle)
    }

    /// The key's pressure as the voice is playing it, 0..1.
    pub(super) fn pressure(&self) -> f64 {
        self.pressure
    }

    /// One control tick for both layers.
    pub(super) fn control(&mut self, panels: &[ChannelPanel; 2], globals: &Globals, at: &Tick, sr: f64, steps: f64) {
        self.pressure += at.pressure_step * (self.pressure_target - self.pressure);
        self.bend *= at.bend_decay;
        if self.gate {
            self.ribbon = at.ribbon;
        }
        let key = f64::from(self.note);
        if globals.porta > 0.0 {
            let most = at.seconds / globals.porta;
            self.glide += (key - self.glide).clamp(-most, most);
        } else {
            self.glide = key;
        }
        // Glissando walks the same glide in whole semitones, stepping as each
        // is crossed.
        let pitch = if globals.gliss && self.glide != key {
            if key > self.glide { self.glide.floor() } else { self.glide.ceil() }
        } else {
            self.glide
        };
        let vibrato = at.sub * (globals.sub_vco + globals.after_vco * self.pressure);
        let (scale_octaves, scale_gain) = globals.keyboard(key);
        let octaves = globals.brilliance + scale_octaves + at.sub * (globals.sub_vcf + globals.after_vcf * self.pressure);
        let tremolo = 1.0 - globals.sub_vca * 0.5 * (1.0 + at.sub);
        let note = pitch + globals.tune + at.wheel + self.bend + vibrato;
        for (channel, layer) in self.layers.iter_mut().enumerate() {
            let tick = LayerTick {
                note: note + if channel == 1 { globals.detune } else { 0.0 },
                ribbon: self.ribbon,
                octaves,
                velocity: self.velocity,
                pressure: self.pressure,
                gain: globals.mix[channel] * scale_gain * tremolo,
                drift: globals.drift,
            };
            layer.control(&panels[channel], &tick, sr, steps, at.slop);
        }
    }

    /// One sample of both layers, each given its channel's PWM oscillator
    /// and noise. A layer whose channel cannot be heard only runs its
    /// envelope, so the voice still comes free when its note has ended.
    #[inline]
    pub(super) fn tick(&mut self, panels: &[ChannelPanel; 2], sources: &[(f64, f64); 2], live: [bool; 2]) -> f64 {
        let mut out = 0.0;
        for channel in 0..2 {
            let layer = &mut self.layers[channel];
            if layer.is_idle() {
                continue;
            }
            if live[channel] {
                let (lfo, noise) = sources[channel];
                out += layer.tick(&panels[channel], lfo, noise);
            } else {
                layer.tick_silent(&panels[channel]);
            }
        }
        out
    }

    pub(super) fn settle(&mut self) {
        for layer in &mut self.layers {
            layer.settle();
        }
    }
}
