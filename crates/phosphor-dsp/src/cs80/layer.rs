//! One channel of one voice — one M-board: the VCO, the two filters, the
//! VCF envelope steering them, the sine that bypasses them, and the VCA
//! with its envelope and touch.
//!
//! The pitch, the corners and the gain are worked out at the control rate
//! from what the voice and the channel say ([`LayerTick`]); between ticks
//! the corners and the gain slide a sample at a time, and the oscillator
//! and the VCA envelope run every sample.

use crate::filter::OnePole;
use crate::noise::mix32;
use crate::slop::{Slop, SLOP_HZ, SLOP_UPDATE_HZ};

use super::channel::ChannelPanel;
use super::curves;
use super::env::{Env, Rates};
use super::filters::{Corners, Filters};
use super::vco::Vco;

/// The drift each channel voice carries at the DRIFT lever's middle, the
/// modelled amount (E: the chips were binned for about 5 cents of shift
/// over temperature, V [ADJ, SB E-46]; the split below is E):
/// a fixed tuning offset up to this many cents either way,
const DRIFT_STATIC_CENTS: f64 = 3.0;
/// a slow wander up to this many more,
const DRIFT_WANDER_CENTS: f64 = 2.0;
/// and the filters' corners offset up to this many octaves.
const DRIFT_CUTOFF_OCTAVES: f64 = 0.1;

/// A fixed number in −1..1 for channel voice `seat` and purpose `salt`:
/// the same every time the instrument is built, so a render always drifts
/// the same way.
fn spread(seat: u32, salt: u32) -> f64 {
    f64::from(mix32(seat.wrapping_mul(0x9E37_79B9) ^ salt) >> 8) / f64::from(1u32 << 23) - 1.0
}

/// The drift walk's step and one-pole coefficient for a walk ticked
/// `tick_rate` times a second — worked once, not per layer per tick.
pub(super) fn slop_rates(tick_rate: f64) -> (f64, f64) {
    (SLOP_UPDATE_HZ / tick_rate, OnePole::coefficient(SLOP_HZ, tick_rate))
}

/// Where the two filters' corners are for a layer at `note` (the pitch
/// before footage), `drift` octaves off, with the VCF envelope at `env`
/// octaves. Both filters follow the key and the footage one to one from
/// the reference note at 8'; the envelope moves the high-pass half as far
/// as the low-pass.
pub(super) fn corners(panel: &ChannelPanel, note: f64, at: &LayerTick, drift: f64, env: f64) -> Corners {
    let tracking = (note - curves::CUTOFF_REFERENCE_NOTE) / 12.0 + panel.feet_octaves;
    let touch = curves::TOUCH_OCTAVES * (panel.initial_br * at.velocity + panel.after_br * at.pressure);
    let shared = tracking + at.octaves + touch + drift;
    Corners {
        high_hz: curves::cutoff_hz(panel.hpf) * (shared + curves::HPF_ENV_SHARE * env).exp2(),
        high_q: panel.high_q,
        low_hz: curves::cutoff_hz(panel.lpf) * (shared + env).exp2(),
        low_q: panel.low_q,
    }
}

/// What the voice and the panel's globals say to one layer at a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LayerTick {
    /// The pitch, in semitones as a MIDI note: key, glide, bends, tune,
    /// detune and vibrato, before footage.
    pub(super) note: f64,
    /// The ribbon's frequency factor.
    pub(super) ribbon: f64,
    /// Octaves on both corners from the panel's globals: master
    /// brilliance, keyboard brilliance, the sub oscillator.
    pub(super) octaves: f64,
    /// The strike's velocity and the key's pressure now, 0..1.
    pub(super) velocity: f64,
    pub(super) pressure: f64,
    /// Gain from the globals: the MIX lever, keyboard level, tremolo.
    pub(super) gain: f64,
    /// The DRIFT lever as a multiple of the modelled drift, 0..2.
    pub(super) drift: f64,
}

#[derive(Debug, Clone)]
pub(super) struct Layer {
    vco: Vco,
    filters: Filters,
    filter_env: Env,
    pub(super) amp_env: Env,
    /// Whether the key is up and the SUSTAIN lever's longer release (when
    /// the lever is up at all) is the one to run; SUSTAIN mode II's next
    /// strike clears it.
    pub(super) sustained: bool,
    /// The VCO's cycles a sample.
    dt: f64,
    gain: f64,
    gain_step: f64,
    /// A note struck on a silent layer starts its corners and gain where
    /// they belong, rather than sliding in from the last note's.
    fresh: bool,
    slop: Slop,
    drift_cents: f64,
    drift_octaves: f64,
}

impl Layer {
    /// Channel voice `seat` (voice × 2 + channel).
    pub(super) fn new(seat: usize) -> Self {
        let seat = seat as u32;
        Self {
            vco: Vco::new(0.5 + 0.5 * spread(seat, 1)),
            filters: Filters::default(),
            filter_env: Env::new(),
            amp_env: Env::new(),
            sustained: false,
            dt: 0.0,
            gain: 0.0,
            gain_step: 0.0,
            fresh: true,
            slop: Slop::new(mix32(seat ^ 0x51_0F)),
            drift_cents: DRIFT_STATIC_CENTS * spread(seat, 2),
            drift_octaves: DRIFT_CUTOFF_OCTAVES * spread(seat, 3),
        }
    }

    pub(super) fn gate_on(&mut self) {
        self.fresh = self.amp_env.is_idle();
        self.sustained = false;
        self.filter_env.gate_on();
        self.amp_env.gate_on();
    }

    pub(super) fn gate_off(&mut self) {
        self.sustained = true;
        self.filter_env.gate_off();
        self.amp_env.gate_off();
    }

    /// Whether the layer has fallen silent.
    pub(super) fn is_idle(&self) -> bool {
        self.amp_env.is_idle()
    }

    /// One control tick: the pitch, the corners and the gain for the next
    /// `steps` samples. `slop` is the drift walk's step and coefficient at
    /// the tick rate ([`slop_rates`]).
    pub(super) fn control(&mut self, panel: &ChannelPanel, at: &LayerTick, sr: f64, steps: f64, slop: (f64, f64)) {
        let wander = self.slop.tick(slop.0, slop.1);
        let cents = at.drift * (self.drift_cents + DRIFT_WANDER_CENTS * wander);
        let note = at.note + cents / 100.0;
        let hz = 440.0 * ((note - 69.0) / 12.0).exp2() * panel.feet * at.ribbon;
        self.dt = (hz / sr).clamp(0.0, 0.5);

        let env = self.filter_env.tick(&panel.filter_levels, &panel.filter_rates, self.sustained_rates(panel.sustained_filter.as_ref()));
        let corners = corners(panel, note, at, at.drift * self.drift_octaves, env);

        let gain = panel.level
            * curves::initial_level(panel.initial_lv, at.velocity)
            * (1.0 + curves::AFTER_LEVEL_GAIN * panel.after_lv * at.pressure)
            * at.gain;
        if self.fresh {
            self.fresh = false;
            self.filters.set(&corners, sr);
            self.gain = gain;
            self.gain_step = 0.0;
        } else {
            self.filters.aim(&corners, sr, steps);
            self.gain_step = (gain - self.gain) / steps;
        }
    }

    /// The release to use: the SUSTAIN lever's longer one while it is
    /// running for this key, else the channel's own.
    fn sustained_rates<'a>(&self, sustained: Option<&'a Rates>) -> Option<&'a Rates> {
        sustained.filter(|_| self.sustained)
    }

    /// One sample, given the channel's PWM oscillator and noise.
    #[inline]
    pub(super) fn tick(&mut self, panel: &ChannelPanel, lfo: f64, noise: f64) -> f64 {
        let duty = curves::duty(panel.pw, panel.pwm, lfo);
        let (shaped, sine) = self.vco.tick(self.dt, duty, panel.shapes);
        let filtered = self.filters.tick(shaped + noise);
        let amp = self.amp_env.tick(&panel.amp_levels(), &panel.amp_rates, self.sustained_rates(panel.sustained_amp.as_ref()));
        self.gain += self.gain_step;
        (filtered * panel.vcf_level + sine * panel.sine_level) * amp * self.gain
    }

    /// One sample of a layer whose channel cannot be heard: only its
    /// envelope runs, so its note still ends on time.
    #[inline]
    pub(super) fn tick_silent(&mut self, panel: &ChannelPanel) {
        self.amp_env.tick(&panel.amp_levels(), &panel.amp_rates, self.sustained_rates(panel.sustained_amp.as_ref()));
    }

    /// Called now and then on an idle layer: flush the filters' last
    /// traces to zero.
    pub(super) fn settle(&mut self) {
        self.filters.settle();
    }
}
