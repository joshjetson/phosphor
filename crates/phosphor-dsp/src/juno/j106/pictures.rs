//! The Juno-106 panel's pictures: the five every pictured instrument
//! answers (see `synth::shapes`), read through the same laws the firmware
//! and the voices run.

use crate::synth::{ladder_db, one_pole_db, shelf_db, EnvCurve, EnvShape, LfoPicture, Wave};

use super::super::ladder::ringing_at;
use super::super::switches::selector;
use super::circuits::{HPF_CORNERS, SHELF_POLE_HZ, SHELF_TOP_DB, SHELF_ZERO_HZ};
use super::curves::{self, ENV_FULL, TICK_SECONDS};
use super::panel::{byte, param_hz, P_ATTACK, P_CUTOFF, P_DECAY, P_HPF, P_LFO_DELAY, P_LFO_RATE, P_RELEASE, P_RESO, P_SUSTAIN};

/// One panel value, 0 where the block is short.
fn knob(params: &[f32], index: usize) -> f32 {
    params.get(index).copied().unwrap_or(0.0)
}

/// The envelope, which the filter's `env mod` sweeps: a straight attack,
/// then the CPU's falls toward sustain and, from sustain, toward nothing.
///
/// Not constant time: each fall runs the CPU's multiply to fit its curve
/// (see `curves::fall`), a few thousand integer steps at most. It is drawn
/// on the interface thread, never the audio one, and two falls cost a few
/// microseconds of a frame, so it is worked out fresh rather than cached
/// behind state a pure function of the panel should not carry.
#[must_use]
pub fn filter_env(params: &[f32]) -> EnvShape {
    let b = |index: usize| byte(knob(params, index));
    let sustain = curves::sustain_level(b(P_SUSTAIN));
    let (decay, decay_fall) = curves::fall(curves::decay_multiplier(b(P_DECAY)), ENV_FULL - sustain);
    let (release, release_fall) = curves::fall(curves::decay_multiplier(b(P_RELEASE)), sustain);
    EnvShape {
        delay: 0.0,
        attack: curves::attack_line_seconds(b(P_ATTACK)),
        decay,
        sustain: f64::from(sustain) / f64::from(ENV_FULL),
        release,
        curve: EnvCurve { attack_aim: 1.0, attack_constants: 1.0, linear_attack: true, decay: decay_fall, release: release_fall },
    }
}

/// The same envelope: the VCA's `ENV` position plays it.
#[must_use]
pub fn amp_env(params: &[f32]) -> EnvShape {
    filter_env(params)
}

/// Where the `freq` slider puts the corner at middle C, with the envelope,
/// the LFO and the lever at rest.
#[must_use]
pub fn filter_corner_hz(params: &[f32]) -> f64 {
    param_hz(P_CUTOFF, knob(params, P_CUTOFF)).unwrap_or(0.0)
}

/// A voice's filtering at `hz`, then the high-pass after the voice sum: the
/// ladder at the corner the voice asks it for, with the input lift the
/// resonance brings, and the switch's shelf or one-pole.
#[must_use]
pub fn filter_db(params: &[f32], hz: f64, sample_rate: f64) -> f64 {
    let resonance = f64::from(byte(knob(params, P_RESO))) / 127.0;
    let corner = ringing_at(filter_corner_hz(params), resonance, sample_rate).min(sample_rate * 0.45);
    let lift = 20.0 * (1.0 + resonance * 0.5).log10();
    let ladder = ladder_db(hz, corner, resonance * 4.0, sample_rate) + lift;
    ladder
        + match selector(knob(params, P_HPF), 4) {
            0 => shelf_db(hz, SHELF_POLE_HZ, SHELF_ZERO_HZ, SHELF_TOP_DB, sample_rate),
            1 => 0.0,
            position => one_pole_db(hz, HPF_CORNERS[position - 2], true, sample_rate),
        }
}

/// The triangle LFO from the first key: held silent, faded in, and running
/// from its centre upward, as the counter starts.
#[must_use]
pub fn lfo_picture(params: &[f32]) -> LfoPicture {
    let delay = byte(knob(params, P_LFO_DELAY));
    let hold = f64::from(curves::lfo_hold_ticks(delay)) * TICK_SECONDS;
    let fade = f64::from(curves::lfo_fade_ticks(delay)) * TICK_SECONDS;
    LfoPicture::delayed(Wave::Triangle, curves::lfo_hz(byte(knob(params, P_LFO_RATE))), hold, fade).starting_at(0.25)
}
