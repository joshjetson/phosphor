//! The panel's pictures, one set per channel (`CHANNEL` 0 is I, 1 is II):
//! the six every pictured instrument answers (see `synth::shapes`), read
//! through the same lever reading and laws the voices play by.
//!
//! The VCF envelope runs from IL up to AL and rests at the levers' cutoff
//! between them; drawn on its own scale, IL at the bottom and AL at the
//! top, it is exactly the shape an ADSR draws, its rest the sustain.

use crate::synth::{svf_db, EnvShape, LfoPicture, Wave};

use super::channel::ChannelPanel;
use super::curves;
use super::filters::{prewarped, resonance_gain};
use super::globals::Globals;
use super::panel::*;
use super::sub_osc::WAVES;

/// The panel as a full block: a short one (saved before a lever existed)
/// takes the defaults for the rest.
fn full(params: &[f32]) -> [f32; PARAM_COUNT] {
    std::array::from_fn(|i| params.get(i).copied().unwrap_or(PARAM_DEFAULTS[i]))
}

/// Channel `CHANNEL`'s levers as its voices read them.
fn channel<const CHANNEL: usize>(params: &[f32]) -> ChannelPanel {
    // The rates are not drawn from; any rate does.
    ChannelPanel::read(&full(params), CHANNEL, 1.0, 1.0)
}

fn seconds<const CHANNEL: usize>(params: &[f32], offset: usize) -> f64 {
    param_seconds(ch(CHANNEL, offset), params.get(ch(CHANNEL, offset)).copied().unwrap_or(0.0)).unwrap_or(0.0)
}

/// The VCF envelope, IL at the bottom of the picture and AL at the top.
/// With both at nothing it moves nothing, and draws as a flat line.
#[must_use]
pub fn filter_env<const CHANNEL: usize>(params: &[f32]) -> EnvShape {
    let levels = channel::<CHANNEL>(params).filter_levels;
    let span = levels.peak - levels.start;
    if span <= 0.0 {
        return EnvShape::new(0.0, 0.0, 0.0, 0.0);
    }
    let rest = (levels.rest - levels.start) / span;
    EnvShape::new(seconds::<CHANNEL>(params, C_F_ATTACK), seconds::<CHANNEL>(params, C_F_DECAY), rest, seconds::<CHANNEL>(params, C_F_RELEASE))
}

/// The VCA envelope.
#[must_use]
pub fn amp_env<const CHANNEL: usize>(params: &[f32]) -> EnvShape {
    let panel = channel::<CHANNEL>(params);
    EnvShape::new(seconds::<CHANNEL>(params, C_ATTACK), seconds::<CHANNEL>(params, C_DECAY), panel.amp_sustain, seconds::<CHANNEL>(params, C_RELEASE))
}

/// The controls behind channel `CHANNEL`'s pictures: the LPF lever and its
/// resonance, whose corner the picture marks, and the envelopes' times and
/// the VCA's sustain. The VCF envelope's rest is a ratio of the IL and AL
/// levers, not one lever, so it has none; and with both at nothing it draws
/// flat, and none of its times move the picture either.
#[must_use]
pub fn picture_controls<const CHANNEL: usize>(params: &[f32]) -> crate::synth::PictureControls {
    let at = |offset: usize| ch(CHANNEL, offset);
    let levels = channel::<CHANNEL>(params).filter_levels;
    let filter_env = if levels.peak > levels.start {
        [Some(at(C_F_ATTACK)), Some(at(C_F_DECAY)), None, Some(at(C_F_RELEASE))]
    } else {
        [None; 4]
    };
    crate::synth::PictureControls {
        cutoff: Some(at(C_LPF)),
        resonance: Some(at(C_RES_L)),
        filter_env,
        amp_env: crate::synth::PictureControls::adsr([at(C_ATTACK), at(C_DECAY), at(C_SUSTAIN), at(C_RELEASE)]),
    }
}

/// Where the LPF lever puts the low-pass's corner at middle C, with the
/// master BRILLIANCE lever and nothing else moving it.
#[must_use]
pub fn filter_corner_hz<const CHANNEL: usize>(params: &[f32]) -> f64 {
    corners_at_c::<CHANNEL>(params).1
}

/// The two corners at middle C: (high-pass, low-pass).
fn corners_at_c<const CHANNEL: usize>(params: &[f32]) -> (f64, f64) {
    let panel = channel::<CHANNEL>(params);
    let lift = (Globals::read(&full(params)).brilliance + panel.feet_octaves).exp2();
    (curves::cutoff_hz(panel.hpf) * lift, curves::cutoff_hz(panel.lpf) * lift)
}

/// The channel's filtering at `hz`: the high-pass and then the low-pass,
/// each the exact response of the state-variable filter the voice runs, at
/// the level each takes its input at (see `filters::resonance_gain`).
#[must_use]
pub fn filter_db<const CHANNEL: usize>(params: &[f32], hz: f64, sample_rate: f64) -> f64 {
    let panel = channel::<CHANNEL>(params);
    let (high, low) = corners_at_c::<CHANNEL>(params);
    let level_db = 20.0 * (resonance_gain(panel.high_q) * resonance_gain(panel.low_q)).log10();
    svf_db(hz, prewarped(high, sample_rate), 1.0 / panel.high_q, (0.0, 0.0, 1.0), sample_rate)
        + svf_db(hz, prewarped(low, sample_rate), 1.0 / panel.low_q, (1.0, 0.0, 0.0), sample_rate)
        + level_db
}

/// How fast the NOISE function's steps are drawn. NOISE has no speed (a
/// new level every control tick); the picture draws a run of steps.
const NOISE_PICTURE_HZ: f64 = 200.0;

/// The sub oscillator: one for the instrument, the same on either
/// channel's pages.
#[must_use]
pub fn lfo_picture(params: &[f32]) -> LfoPicture {
    let p = full(params);
    let hz = curves::speed_hz(f64::from(p[P_SUB_SPEED]), curves::SUB_TOP_HZ);
    match WAVES.get(crate::switch::selector(p[P_SUB_FUNCTION], SUB_FUNCTIONS.len())) {
        Some(&wave) => LfoPicture::free(wave, hz),
        None => LfoPicture::free(Wave::SampleHold, NOISE_PICTURE_HZ),
    }
}
