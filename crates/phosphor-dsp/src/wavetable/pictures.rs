//! The panel's pictures: the six every pictured instrument answers (see
//! `synth::shapes`), and the table's own — a frame as points, and a
//! frame's harmonics — read through the same laws the voice plays by.
//!
//! The envelopes' bends are the voice's power curve, which the shared
//! shapes already draw exactly: a bent rise is a charge aiming past its
//! top (or, bent the other way, past its bottom), a bent fall a fall aiming
//! past its target, each arriving on time.

use phosphor_plugin::wavetable::{Wavetable, FRAME};
use rustfft::num_complex::Complex;

use super::control::{env_times, lfo_settings};
use super::curves::cutoff_hz;
use super::filter::{Kind, Settings};
use super::panel::*;
use crate::synth::shapes::power_db;
use crate::synth::{svf_db, svf_response, Attack, EnvCurve, EnvShape, Fall, LfoPicture, Wave};

/// Bends this close to straight are straight, as the voice's power curve
/// takes them.
const STRAIGHT: f64 = 1.0e-3;

/// How bent the shared shape draws a straight fall, having no straight
/// fall of its own: a part in a million off the line, far under a pixel.
const NEARLY_STRAIGHT: f64 = 1.0e-5;

/// A rise bent by `bend` (the power curve's exponent) as the shared shape.
fn rise(bend: f64) -> Attack {
    if bend.abs() < STRAIGHT {
        Attack::Linear
    } else {
        Attack::Charge { aim: 1.0 / (1.0 - bend.exp()), constants: -bend }
    }
}

/// A fall bent by `bend` as the shared shape.
fn fall(bend: f64) -> Fall {
    let k = if bend.abs() < STRAIGHT { NEARLY_STRAIGHT } else { -bend };
    Fall { constants: k, undershoot: (-k).exp() / (1.0 - (-k).exp()) }
}

/// Envelope `e` of `params` as a picture.
#[must_use]
pub fn env_shape(params: &[f32], e: usize) -> EnvShape {
    shape_of(&env_times(&|i| params.get(i).copied().unwrap_or(0.0), e))
}

/// An envelope's settings as the shared picture of them.
pub(super) fn shape_of(t: &super::env::Times) -> EnvShape {
    EnvShape {
        delay: t.delay,
        attack: t.attack,
        hold: t.hold,
        decay: t.decay,
        sustain: t.sustain,
        release: t.release,
        curve: EnvCurve { attack: rise(t.attack_bend), decay: fall(t.fall_bend), release: fall(t.fall_bend) },
    }
}

/// Envelope `E` as a picture (0 is ENV 1, the amplifier's): the form a
/// panel's table of pictures takes.
#[must_use]
pub fn env_picture<const E: usize>(params: &[f32]) -> EnvShape {
    env_shape(params, E)
}

fn knob(params: &[f32], index: usize) -> f32 {
    params.get(index).copied().unwrap_or(0.0)
}

/// The controls behind a layer's pictures: envelope `FILTER_ENV`'s and
/// envelope `AMP_ENV`'s four times and levels, and filter `N`'s cutoff and
/// resonance — the resonance only while the filter is on, since an off one
/// draws flat whatever it is set to; its corner is still marked and moves.
/// The delay and hold knobs are left out: the picture's four handles are
/// attack to release.
#[must_use]
pub fn picture_controls<const FILTER_ENV: usize, const AMP_ENV: usize, const N: usize>(
    params: &[f32],
) -> crate::synth::PictureControls {
    let stages = |e: usize| {
        crate::synth::PictureControls::adsr([env::ATTACK, env::DECAY, env::SUSTAIN, env::RELEASE].map(|field| env_param(e, field)))
    };
    crate::synth::PictureControls {
        cutoff: Some(filter_param(N, filt::CUTOFF)),
        resonance: on(knob(params, filter_param(N, filt::ON))).then_some(filter_param(N, filt::RES)),
        filter_env: stages(FILTER_ENV),
        amp_env: stages(AMP_ENV),
    }
}

/// Where filter `N`'s cutoff knob puts its corner, at middle C (where key
/// tracking moves nothing).
#[must_use]
pub fn filter_corner_hz<const N: usize>(params: &[f32]) -> f64 {
    cutoff_hz(knob(params, filter_param(N, filt::CUTOFF)))
}

/// Filter `N`'s response at `hz`, in decibels, at middle C: the sections,
/// the comb's loop or the formant's bands the voice runs, at the numbers —
/// and the rate — it runs them at. With the filter off, flat. Drawn wet:
/// the mix and the drive are left out.
#[must_use]
pub fn filter_db<const N: usize>(params: &[f32], hz: f64, sample_rate: f64) -> f64 {
    let f = |field: usize| knob(params, filter_param(N, field));
    if !on(f(filt::ON)) {
        return 0.0;
    }
    let kind = kind_of(params, N);
    let corner = filter_corner_hz::<N>(params);
    let resonance = f64::from(f(filt::RES));
    let oversampled = Settings::folds(kind, (f(filt::DRIVE) > 0.0).then_some(1.0));
    let sample_rate = if oversampled { 2.0 * sample_rate } else { sample_rate };
    if kind == Kind::Ladder {
        return crate::ladder::response_db(hz, corner, resonance, sample_rate);
    }
    let g = super::filter::prewarped(corner, sample_rate);
    let gains = Settings::formant_gains(kind, corner);
    // The coupling's corner is far under any the picture draws.
    let settings = Settings { kind, hz: corner, g, resonance, drive: None, mix: 1.0, pan: 0.0, gains, oversampled, dc_pole: 1.0 };
    let targets = settings.targets(sample_rate, settings.damping());
    match kind {
        Kind::CombPlus | Kind::CombMinus => {
            let delay = super::comb::delay_for(corner, sample_rate);
            power_db(super::comb::response(hz, delay, targets.k[0], sample_rate))
        }
        Kind::Formant => {
            let k = targets.k[0];
            let band = |i: usize| svf_response(hz, targets.g[i], k, kind.mix(k), sample_rate);
            let sum = (0..3).map(|i| (band(i), settings.gains[i])).fold((0.0, 0.0), |acc, (h, gain)| (acc.0 + gain * h.0, acc.1 + gain * h.1));
            power_db(sum)
        }
        _ => {
            let (k1, k2) = (targets.k[0], targets.k[1]);
            let first = svf_db(hz, g, k1, kind.mix(k1), sample_rate);
            if kind.is_four_pole() {
                first + svf_db(hz, g, k2, kind.mix(k1), sample_rate)
            } else {
                first
            }
        }
    }
}

/// The tempo a synced LFO's picture is drawn at.
const PICTURE_BPM: f64 = 120.0;

/// LFO `L` (0 is LFO 1) from a key-down, at 120 BPM where it is synced:
/// its shape (the random pair drawn as sample and hold), rate, phase and
/// rise.
#[must_use]
pub fn lfo_picture<const L: usize>(params: &[f32]) -> LfoPicture {
    let panel = full_panel(params);
    let s = lfo_settings(&panel, &|i| panel[i], L);
    let wave = s.shape.wave().unwrap_or(Wave::SampleHold);
    LfoPicture::delayed(wave, s.cycles_per_second(PICTURE_BPM), 0.0, s.rise).starting_at(s.phase)
}

/// `params` as a whole panel: a shorter one, saved before a control was
/// added, has the Init patch's settings where it stops.
fn full_panel(params: &[f32]) -> [f32; PARAM_COUNT] {
    let mut panel = super::bank::patch(0);
    for (slot, value) in panel.iter_mut().zip(params) {
        *slot = *value;
    }
    panel
}

// ── The table ──

/// Frame `frame` of `table` as `width` points across one cycle, −1..1:
/// what the picture of a frame draws.
#[must_use]
pub fn frame_points(table: &Wavetable, frame: usize, width: usize) -> Vec<f32> {
    let cycle = table.cycle(frame);
    (0..width).map(|x| cycle[x * FRAME / width.max(1)]).collect()
}

/// The table at a position between frames, as the voice blends it: frame
/// `below` and the next mixed by `toward`, `width` points across a cycle.
#[must_use]
pub fn blended_points(table: &Wavetable, position: f32, width: usize) -> Vec<f32> {
    let frames = super::table::read::Frames::at(table, position);
    let below = frame_points(table, frames.below, width);
    if frames.toward == 0.0 {
        return below;
    }
    let above = frame_points(table, frames.below + 1, width);
    below.iter().zip(&above).map(|(b, a)| b + (a - b) * frames.toward).collect()
}

/// The first `count` harmonics' levels of frame `frame`, each against the
/// loudest, 0..1: the spectrum picture's bars.
#[must_use]
pub fn harmonics(table: &Wavetable, frame: usize, count: usize) -> Vec<f32> {
    let mut buffer: Vec<Complex<f64>> = table.cycle(frame).iter().map(|&v| Complex::new(f64::from(v), 0.0)).collect();
    rustfft::FftPlanner::new().plan_fft_forward(FRAME).process(&mut buffer);
    let levels: Vec<f64> = buffer.iter().skip(1).take(count).map(|c| c.norm()).collect();
    let loudest = levels.iter().copied().fold(0.0, f64::max);
    levels.iter().map(|&l| if loudest > 0.0 { (l / loudest) as f32 } else { 0.0 }).collect()
}
