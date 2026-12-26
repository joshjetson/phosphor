//! What one channel's eight voices share: its levers, read once a block,
//! and the two sources the SUB board gives each channel once rather than
//! per voice — the PWM oscillator and the noise generator (V [ADJ p.17]).

use crate::knob::bipolar;
use crate::noise::Noise;
use crate::switch::selector;

use super::curves;
use super::env::{Levels, Rates};
use super::panel::*;
use super::vco::Shapes;

/// One channel's levers, as the voices play them.
#[derive(Debug, Clone)]
pub(super) struct ChannelPanel {
    /// The footage as a frequency ratio to 8', and as octaves.
    pub(super) feet: f64,
    pub(super) feet_octaves: f64,
    pub(super) shapes: Shapes,
    pub(super) pw: f64,
    pub(super) pwm: f64,
    pwm_hz: f64,
    pub(super) noise: f64,
    /// The two filter levers, 0..1, before keyboard and envelope.
    pub(super) hpf: f64,
    pub(super) lpf: f64,
    pub(super) high_q: f64,
    pub(super) low_q: f64,
    /// The VCF envelope's targets, in octaves on the low-pass.
    pub(super) filter_levels: Levels,
    pub(super) filter_rates: Rates,
    pub(super) amp_rates: Rates,
    /// The longer releases the SUSTAIN lever gives a released key, when it
    /// is up.
    pub(super) sustained_filter: Option<Rates>,
    pub(super) sustained_amp: Option<Rates>,
    pub(super) amp_sustain: f64,
    pub(super) vcf_level: f64,
    pub(super) sine_level: f64,
    pub(super) level: f64,
    pub(super) initial_br: f64,
    pub(super) initial_lv: f64,
    pub(super) after_br: f64,
    pub(super) after_lv: f64,
}

impl ChannelPanel {
    /// Channel `channel`'s levers from the panel, for envelopes stepped at
    /// `amp_rate` (every sample) and `filter_rate` (every control tick).
    pub(super) fn read(p: &[f32; PARAM_COUNT], channel: usize, amp_rate: f64, filter_rate: f64) -> Self {
        let k = |offset: usize| f64::from(p[ch(channel, offset)]);
        let on = |offset: usize| selector(p[ch(channel, offset)], 2) == 1;
        let master_reso = bipolar(f64::from(p[P_RESONANCE])) * curves::MASTER_RESONANCE_REACH;
        let q = |offset: usize| curves::resonance_q((k(offset) + master_reso).clamp(0.0, 1.0));
        let filter_times = [k(C_F_ATTACK), k(C_F_DECAY), k(C_F_RELEASE)];
        let amp_times = [k(C_ATTACK), k(C_DECAY), k(C_RELEASE)];
        let filter = |release: f64| {
            Rates::new(curves::filter_attack_seconds(filter_times[0]), curves::fall_seconds(filter_times[1]), release, filter_rate)
        };
        let amp = |release: f64| Rates::new(curves::attack_seconds(amp_times[0]), curves::fall_seconds(amp_times[1]), release, amp_rate);
        let filter_release = curves::fall_seconds(filter_times[2]);
        let amp_release = curves::fall_seconds(amp_times[2]);
        let sustain = curves::sustain_seconds(f64::from(p[P_SUSTAIN]));
        let feet = curves::FEET_RATIOS[selector(p[ch(channel, C_FEET)], curves::FEET_RATIOS.len())];
        Self {
            feet,
            feet_octaves: feet.log2(),
            shapes: Shapes { saw: on(C_SAW), square: on(C_SQUARE) },
            pw: k(C_PW),
            pwm: k(C_PWM),
            pwm_hz: curves::speed_hz(k(C_PWM_SPEED), curves::FAST_TOP_HZ),
            noise: k(C_NOISE),
            hpf: k(C_HPF),
            lpf: k(C_LPF),
            high_q: q(C_RES_H),
            low_q: q(C_RES_L),
            filter_levels: Levels {
                start: -curves::ENV_OCTAVES * k(C_IL),
                peak: curves::ENV_OCTAVES * k(C_AL),
                rest: 0.0,
            },
            filter_rates: filter(filter_release),
            amp_rates: amp(amp_release),
            sustained_filter: (sustain > 0.0).then(|| filter(filter_release.max(sustain))),
            sustained_amp: (sustain > 0.0).then(|| amp(amp_release.max(sustain))),
            amp_sustain: k(C_SUSTAIN),
            vcf_level: k(C_VCF_LEVEL),
            sine_level: k(C_SINE),
            level: k(C_LEVEL),
            initial_br: k(C_INITIAL_BR),
            initial_lv: k(C_INITIAL_LV),
            after_br: k(C_AFTER_BR),
            after_lv: k(C_AFTER_LV),
        }
    }

    /// The amplifier envelope's targets.
    pub(super) fn amp_levels(&self) -> Levels {
        Levels { start: 0.0, peak: 1.0, rest: self.amp_sustain }
    }

    /// Whether nothing of this channel can be heard, whatever plays: its
    /// level, or both its paths, at nothing.
    pub(super) fn is_silent(&self) -> bool {
        self.level <= 0.0 || (self.vcf_level <= 0.0 && self.sine_level <= 0.0)
    }
}

/// The channel's PWM oscillator and noise generator.
#[derive(Debug, Clone)]
pub(super) struct ChannelSources {
    lfo_phase: f64,
    noise: Noise,
    channel: usize,
}

impl ChannelSources {
    pub(super) fn new(channel: usize) -> Self {
        Self { lfo_phase: 0.0, noise: Noise::new(0x0C58_0000 | channel as u32), channel }
    }

    /// One sample: the PWM oscillator's triangle (−1..1) and a noise
    /// sample scaled by the channel's NOISE lever (the noise is skipped
    /// when the lever is down).
    #[inline]
    pub(super) fn tick(&mut self, panel: &ChannelPanel, sr: f64) -> (f64, f64) {
        self.lfo_phase += panel.pwm_hz / sr;
        if self.lfo_phase >= 1.0 {
            self.lfo_phase -= 1.0;
        }
        let lfo = 1.0 - 4.0 * (self.lfo_phase - 0.5).abs();
        let noise = if panel.noise > 0.0 { panel.noise * self.noise.tick() } else { 0.0 };
        (lfo, noise)
    }

    /// Back to as built, the noise's stream from its start.
    pub(super) fn reset(&mut self) {
        *self = Self::new(self.channel);
    }
}
