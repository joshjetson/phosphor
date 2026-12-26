//! The Juno-60 panel's pictures.

use super::super::hpf::HPF_CORNERS;
use super::super::selector::selector;
use super::curves::{attack_seconds, cutoff_hz, decay_seconds, lfo_delay_times, lfo_hz};
use super::panel::{
    P_ATTACK, P_CUTOFF, P_DECAY, P_HPF, P_LFO_DELAY, P_LFO_RATE, P_RELEASE, P_RESO, P_SUSTAIN,
};

// ── The panel's pictures ──
//
// The five every pictured instrument answers — see `synth::shapes`. One
// envelope serves the filter and the amplifier here, as on the instrument.

/// The envelope, which the filter's `env mod` sweeps.
#[must_use]
pub fn filter_env(params: &[f32]) -> crate::synth::EnvShape {
    let p = |i: usize| f64::from(params.get(i).copied().unwrap_or(0.0));
    crate::synth::EnvShape::new(
        attack_seconds(p(P_ATTACK)),
        decay_seconds(p(P_DECAY)),
        p(P_SUSTAIN),
        decay_seconds(p(P_RELEASE)),
    )
}

/// The same envelope: the VCA's `ENV` position plays it.
#[must_use]
pub fn amp_env(params: &[f32]) -> crate::synth::EnvShape {
    filter_env(params)
}

/// Where the `freq` slider puts the corner, at middle C with the envelope
/// and the LFO at rest — where the voice clamps it, too.
#[must_use]
pub fn filter_corner_hz(params: &[f32]) -> f64 {
    cutoff_hz(f64::from(params.get(P_CUTOFF).copied().unwrap_or(0.0)))
}

/// The voice's filtering at `hz`: the high-pass switch's one-pole, then the
/// ladder, with the input lift the resonance brings.
#[must_use]
pub fn filter_db(params: &[f32], hz: f64, sample_rate: f64) -> f64 {
    let resonance = f64::from(params.get(P_RESO).copied().unwrap_or(0.0)).clamp(0.0, 1.0);
    let corner = filter_corner_hz(params).min(sample_rate * 0.45);
    let lift = 20.0 * (1.0 + resonance * 0.5).log10();
    let ladder = crate::synth::ladder_db(hz, corner, resonance * 4.0, sample_rate) + lift;
    match selector(params.get(P_HPF).copied().unwrap_or(0.0), 4) {
        0 => ladder,
        position => ladder + crate::synth::one_pole_db(hz, HPF_CORNERS[position - 1], true, sample_rate),
    }
}

/// The triangle LFO, its delay held then faded in.
#[must_use]
pub fn lfo_picture(params: &[f32]) -> crate::synth::LfoPicture {
    let (hold, fade) = lfo_delay_times(f64::from(params.get(P_LFO_DELAY).copied().unwrap_or(0.0)));
    let hz = lfo_hz(f64::from(params.get(P_LFO_RATE).copied().unwrap_or(0.0)));
    crate::synth::LfoPicture::delayed(crate::synth::Wave::Triangle, hz, hold, fade)
}
