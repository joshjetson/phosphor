//! The Juno-60 panel's pictures.

use crate::switch::selector;

use crate::ladder::{response_db, ringing_at};
use super::circuits::HPF_CORNERS;
use super::curves::{attack_seconds, cutoff_hz, decay_seconds, lfo_delay_times, lfo_hz};
use super::panel::{
    P_ATTACK, P_CUTOFF, P_DECAY, P_HPF, P_LFO_DELAY, P_LFO_RATE, P_RELEASE, P_RESO, P_SUSTAIN,
};

// ── The panel's pictures ──
//
// The six every pictured instrument answers — see `synth::shapes`. One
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

/// The controls behind the pictures: the one envelope's four sliders behind
/// both envelope pictures.
#[must_use]
pub fn picture_controls(_params: &[f32]) -> crate::synth::PictureControls {
    let env = crate::synth::PictureControls::adsr([P_ATTACK, P_DECAY, P_SUSTAIN, P_RELEASE]);
    crate::synth::PictureControls { cutoff: Some(P_CUTOFF), resonance: Some(P_RESO), filter_env: env, amp_env: env }
}

/// The voice's filtering at `hz`: the high-pass switch's one-pole, then the
/// ladder, with the input lift the resonance brings.
#[must_use]
pub fn filter_db(params: &[f32], hz: f64, sample_rate: f64) -> f64 {
    let resonance = f64::from(params.get(P_RESO).copied().unwrap_or(0.0));
    let corner = ringing_at(filter_corner_hz(params), resonance, sample_rate);
    let ladder = response_db(hz, corner, resonance, sample_rate);
    match selector(params.get(P_HPF).copied().unwrap_or(0.0), 4) {
        0 => ladder,
        position => ladder + crate::synth::one_pole_db(hz, HPF_CORNERS[position - 1], true, sample_rate),
    }
}

/// The DCO and its mixer, the one oscillator page: the voice's own DCO and
/// mixer played at the panel's switches, faders and width. With the LFO or
/// the envelope sweeping the width, it is drawn at the narrow end of the
/// sweep.
#[must_use]
pub fn osc_picture(params: &[f32], _osc: usize) -> crate::osc_picture::OscPicture {
    use super::super::dco::{picture, MixLevels, Polarity};
    use super::curves::PW_SWING;
    use super::panel::{P_NOISE, P_PULSE, P_PWM, P_PWM_MODE, P_SAW, P_SUB};
    use super::voice::PwmSource;
    let p = |i: usize| params.get(i).copied().unwrap_or(0.0);
    let on = |i: usize| selector(p(i), 2) == 1;
    let levels = MixLevels { saw: on(P_SAW), pulse: on(P_PULSE), sub: f64::from(p(P_SUB)), noise: f64::from(p(P_NOISE)) };
    let moved = match PwmSource::from_index(selector(p(P_PWM_MODE), 3)) {
        PwmSource::Manual => None,
        PwmSource::Lfo => Some("lfo"),
        PwmSource::Env => Some("env"),
    };
    let depth = f64::from(p(P_PWM)) * PW_SWING;
    picture(levels, 0.5 - depth, Polarity::Falling, moved.filter(|_| depth > 0.0))
}

/// The triangle LFO, its delay held then faded in.
#[must_use]
pub fn lfo_picture(params: &[f32]) -> crate::synth::LfoPicture {
    let (hold, fade) = lfo_delay_times(f64::from(params.get(P_LFO_DELAY).copied().unwrap_or(0.0)));
    let hz = lfo_hz(f64::from(params.get(P_LFO_RATE).copied().unwrap_or(0.0)));
    crate::synth::LfoPicture::delayed(crate::synth::Wave::Triangle, hz, hold, fade)
}
