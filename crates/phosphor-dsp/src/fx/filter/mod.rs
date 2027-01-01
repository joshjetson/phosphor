//! The filter: a musician's resonant filter with drive, a song-locked LFO
//! and an envelope follower on its cutoff — the auto-filter every DAW has.
//!
//! # What it is
//!
//! ```text
//! in ─┬─ drive ─ ↑2 ─ lp/hp/bp/notch/peak · 12/24 · ladder ─ ↓2 ─ makeup ─┐
//!     └───────── ↑2 ─────────────── (the same timing) ───────── ↓2 ───────┴─ mix · output
//!          cutoff = knob × 2^(lfo + envelope), worked every sample
//! ```
//!
//! * **Types**: the wavetable voice's — two-pole and four-pole state
//!   variable low-, high- and band-passes, a notch, a peak, and the house
//!   IR3109 ladder — run by [`section`], whose resonance goes on past the
//!   top of the voice's Q into self-oscillation that stays in tune and at a
//!   level, rather than stopping short or running away.
//! * **Drive** lifts the signal into a soft clipper and into the resonance's
//!   own saturator, and takes the lift back off afterwards: louder is not
//!   what it does, bending is.
//! * **Modulation** ([`modulation`]): the LFO in octaves, free or synced,
//!   with a stereo phase; the follower in octaves, hearing the track or the
//!   slot's key.
//!
//! # What it keeps from the rest of the house
//!
//! The corner is worked from its knob and its modulation **every sample**,
//! and the coefficients with it, so the fastest sweep has no steps in it to
//! zipper. Every knob glides per sample. The filter runs at twice the rate
//! through the house halfband at every setting, since the ladder, the drive
//! and the resonance's saturator all bend what passes, and one character
//! at every setting is worth more than a cheaper clean one; the dry side of
//! `mix` runs through its own copy of the same halfbands, so a half mix is
//! in time with itself rather than combing. A change of type crosses over
//! in 20 ms. Zero latency is reported: the halfbands' 2.4 samples are the
//! tape's and the time processor's, too little to shift a mix by. The LFO
//! is seated on the song and everything else is counted in samples, so a
//! render cut into any blocks is the same render.

mod modulation;
mod params;
mod section;
mod sounds;
#[cfg(test)]
mod tests;

pub use params::*;
pub use section::response_db;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use phosphor_plugin::TransportInfo;

use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::ladder::{gain_for, ringing_at};
use crate::level::{db_to_gain, finite_or_silent, tanh_bounded};
use crate::memo::Memo;
use crate::oversample::Oversampler;
use crate::wavetable::filter::Kind;
use modulation::{Follower, Lfo};
use section::{damping, ladder_terms, Coeffs, Core};

/// How long a change of type takes to cross over.
const CROSS_SECONDS: f64 = 0.020;
/// The drive's lift past which its clipper is wholly in the path: below it
/// the clipper fades in, so turning the drive up from zero never steps.
const DRIVE_FADE_DB: f64 = 3.0;
/// The lowest and highest the corner goes, whatever the modulation asks:
/// past the top the 2× rate's prewarp would run away, and the halfband has
/// already closed above the audible band.
const FLOOR_HZ: f64 = 10.0;
const CEILING_HZ: f64 = 30_000.0;

/// The inputs a channel's coefficients are worked from: the type, and the
/// bits of the corner, the resonance and the rate.
type CoeffsKey = (Kind, u64, u64, u64);

/// One channel: the filter twice over — the type now and the one being
/// crossed from — the halfbands round it, the dry side's twins, and the
/// last coefficients each type was worked to, so a corner that holds still
/// costs no `tan` and no `powf`.
struct Channel {
    cores: [Core; 2],
    twice: Oversampler,
    dry: Oversampler,
    coeffs: [Memo<CoeffsKey, (Coeffs, f64)>; 2],
}

impl Channel {
    fn new() -> Self {
        Self {
            cores: [Core::new(), Core::new()],
            twice: Oversampler::new(),
            dry: Oversampler::new(),
            coeffs: [Memo::new(), Memo::new()],
        }
    }

    fn clear(&mut self) {
        self.cores.iter_mut().for_each(Core::clear);
        self.twice.clear();
        self.dry.clear();
    }
}

/// What the panel reads back: where the corner is now and how open the
/// envelope is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reading {
    pub cutoff_hz: f64,
    /// The follower's envelope, 0 to 1.
    pub envelope: f64,
    /// The LFO's place in its cycle, 0 to 1.
    pub lfo_phase: f64,
}

/// The stereo filter.
pub struct Filter {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    channels: [Channel; 2],
    lfo: Lfo,
    follower: Follower,
    kind: Kind,
    /// The type being crossed from, the core it runs in, and how far across.
    previous: Kind,
    active: usize,
    across: f64,
    cross_step: f64,
    host_a: f64,
    linear_step: f64,
    /// The corner in octaves (log₂ of hertz), so it glides evenly in pitch.
    cutoff: Smoother,
    resonance: Smoother,
    drive: Smoother,
    blend: Smoother,
    lfo_amount: Smoother,
    env_amount: Smoother,
    /// The right channel's LFO lag, in cycles.
    phase: Smoother,
    mix: Smoother,
    output: Smoother,
    /// Whether the dry side's halfbands are running: only while a mix
    /// under 100 % asks for them.
    dry_running: bool,
    reading: Reading,
}

impl Filter {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let mut filter = Self {
            sample_rate: 0.0,
            params: default_natural_params(),
            channels: [Channel::new(), Channel::new()],
            lfo: Lfo::new(),
            follower: Follower::new(),
            kind: Kind::Lp24,
            previous: Kind::Lp24,
            active: 0,
            across: 1.0,
            cross_step: 1.0,
            host_a: 1.0,
            linear_step: 1.0,
            cutoff: Smoother::default(),
            resonance: Smoother::default(),
            drive: Smoother::default(),
            blend: Smoother::default(),
            lfo_amount: Smoother::default(),
            env_amount: Smoother::default(),
            phase: Smoother::default(),
            mix: Smoother::default(),
            output: Smoother::default(),
            dry_running: false,
            reading: Reading::default(),
        };
        filter.set_sample_rate(sample_rate);
        filter
    }

    /// Redesign for a new rate. Allocates nothing.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        if (fs - self.sample_rate).abs() < 1.0 {
            return;
        }
        self.sample_rate = fs;
        self.host_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.linear_step = 1.0 / (SMOOTH_SECONDS * fs);
        self.cross_step = 1.0 / (CROSS_SECONDS * fs);
        self.lfo.set_rate(fs);
        self.follower.invalidate();
        self.snap();
        self.reset();
    }

    /// Drop every tail: the filters silent, the LFO at the top of its
    /// cycle, the follower at rest.
    pub fn reset(&mut self) {
        self.channels.iter_mut().for_each(Channel::clear);
        self.lfo.reset();
        self.follower.reset();
        self.dry_running = false;
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot, and the first block should
    /// be the filter that was saved rather than the factory one gliding
    /// towards it.
    pub fn snap(&mut self) {
        self.resolve(&TransportInfo::default(), 0);
        self.previous = self.kind;
        self.across = 1.0;
        let all = [
            &mut self.cutoff,
            &mut self.resonance,
            &mut self.drive,
            &mut self.blend,
            &mut self.lfo_amount,
            &mut self.env_amount,
            &mut self.phase,
            &mut self.mix,
            &mut self.output,
        ];
        for s in all {
            s.snap(s.target);
        }
    }

    /// One control, in its own unit. Real-time safe.
    pub fn set_param_natural(&mut self, index: usize, value: f32) {
        let Some(info) = natural_param(index) else { return };
        if value.is_finite() {
            self.params[index] = value.clamp(info.min, info.max);
        }
    }

    /// A control's current value, in its own unit.
    #[must_use]
    pub fn param_natural(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// Where the corner, the envelope and the LFO were at the end of the
    /// last block.
    #[must_use]
    pub fn reading(&self) -> Reading {
        self.reading
    }

    /// The targets for a block of `frames` at the song's position
    /// `transport`, and a type change begun.
    fn resolve(&mut self, transport: &TransportInfo, frames: usize) {
        let p = self.params.map(f64::from);
        let kind = kind_of(&self.params);
        if kind != self.kind {
            // The core that ran the old type keeps running it, fading out;
            // the other takes the new one up from the old one's memory, so
            // a sweep carries on across the change.
            for channel in &mut self.channels {
                channel.cores[1 - self.active] = channel.cores[self.active].clone();
            }
            self.active = 1 - self.active;
            self.previous = self.kind;
            self.kind = kind;
            self.across = 0.0;
        }
        self.cutoff.target = p[PARAM_CUTOFF].log2();
        self.resonance.target = p[PARAM_RESONANCE] / 100.0;
        self.drive.target = db_to_gain(p[PARAM_DRIVE]);
        self.blend.target = (p[PARAM_DRIVE] / DRIVE_FADE_DB).min(1.0);
        self.lfo_amount.target = p[PARAM_LFO_AMOUNT];
        self.env_amount.target = p[PARAM_ENV_AMOUNT];
        self.phase.target = p[PARAM_PHASE] / 360.0;
        self.mix.target = p[PARAM_MIX] / 100.0;
        self.output.target = db_to_gain(p[PARAM_OUTPUT]);
        self.lfo.resolve(&self.params, transport, self.sample_rate, frames);
        self.follower.resolve(&self.params, self.sample_rate);
    }

    /// Rewrite one block in place, at the song's position at its start;
    /// `key` is the slot's sidechain, which the follower hears in place of
    /// the track when there is one.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: &TransportInfo, key: Option<(&[f32], &[f32])>) {
        let frames = left.len().min(right.len());
        self.resolve(transport, frames);
        let wave = wave_of(&self.params);
        self.follow_mix();
        // A bad sample is silence at the door; and should anything still go
        // wrong inside — a state run off to infinity — the block's end finds
        // it and the filter starts again from silence, rather than every
        // sample after it being lost.
        let mut sound = true;
        for n in 0..frames {
            let input = [finite_or_silent(left[n]), finite_or_silent(right[n])];
            let heard = match key {
                Some((kl, kr)) => {
                    let at = |k: &[f32]| finite_or_silent(k.get(n).copied().unwrap_or(0.0)).abs();
                    at(kl).max(at(kr))
                }
                None => input[0].abs().max(input[1].abs()),
            };
            let frame = self.tick(input.map(f64::from), wave, f64::from(heard));
            sound &= frame[0].is_finite() && frame[1].is_finite();
            left[n] = frame[0] as f32;
            right[n] = frame[1] as f32;
        }
        if !sound {
            self.channels.iter_mut().for_each(Channel::clear);
            self.follower.reset();
        }
    }

    /// Whether a block of silence would put out zeros and leave every
    /// memory as it is: both cores of both channels empty, and every
    /// halfband. The glides, the LFO and the follower may still be moving;
    /// [`Self::rest`] moves them.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.channels.iter().all(|c| c.cores.iter().all(Core::is_silent) && c.twice.is_silent() && c.dry.is_silent())
    }

    /// Stand in for [`Self::process`] over `frames` frames of silence while
    /// [`Self::is_silent`] says so: the block's targets read, and every
    /// glide, the LFO, the follower and the crossover moved sample by
    /// sample exactly as the frames would have moved them. The reading is
    /// the one the last frame would have left.
    pub fn rest(&mut self, frames: usize, transport: &TransportInfo) {
        self.resolve(transport, frames);
        self.follow_mix();
        let wave = wave_of(&self.params);
        for n in 0..frames {
            let m = self.motion(wave, 0.0);
            if n + 1 == frames {
                let pitch = m.octave + m.lfo_amount * m.levels[0] + m.env_amount * m.envelope;
                self.reading = Reading { cutoff_hz: corner_hz(pitch), envelope: m.envelope, lfo_phase: self.lfo.phase() };
            }
        }
    }

    /// Start or stop the dry side's halfbands for this block's mix.
    fn follow_mix(&mut self) {
        // The dry side runs while a mix under 100 % is asked for, and is
        // cleared when it stops, so it starts again from silence rather
        // than from a stale history.
        let dry_wanted = self.mix.target < 1.0 || self.mix.value < 1.0;
        if self.dry_running && !dry_wanted {
            self.channels.iter_mut().for_each(|c| c.dry.clear());
        }
        self.dry_running = dry_wanted;
    }

    /// One frame of everything that moves whether anything is heard or
    /// not, `heard` the follower's input: shared by a frame of sound and a
    /// frame of rest, so the two move it alike.
    #[inline]
    fn motion(&mut self, wave: crate::synth::Wave, heard: f64) -> Motion {
        let a = self.host_a;
        let octave = self.cutoff.advance(a);
        let res = self.resonance.advance(a);
        let drive = self.drive.advance(a);
        let blend = self.blend.advance(a);
        let lfo_amount = self.lfo_amount.advance(a);
        let env_amount = self.env_amount.advance(a);
        let offset = self.phase.advance(a);
        let mix = self.mix.advance_linear(self.linear_step);
        let output = self.output.advance(a);
        let levels = self.lfo.tick(wave, offset);
        let envelope = self.follower.tick(heard, env_amount != 0.0);
        self.across = (self.across + self.cross_step).min(1.0);
        Motion { octave, res, drive, blend, lfo_amount, env_amount, mix, output, levels, envelope }
    }

    /// One frame.
    #[inline]
    fn tick(&mut self, input: [f64; 2], wave: crate::synth::Wave, heard: f64) -> [f64; 2] {
        let Motion { octave, res, drive, blend, lfo_amount, env_amount, mix, output, levels, envelope } = self.motion(wave, heard);
        let makeup = 1.0 + blend * (1.0 / drive - 1.0);
        let rate = 2.0 * self.sample_rate;
        let (kind, previous, active, across, dry_running) = (self.kind, self.previous, self.active, self.across, self.dry_running);

        let mut out = [0.0; 2];
        for (ch, (&x, level)) in input.iter().zip(levels).enumerate() {
            let pitch = octave + lfo_amount * level + env_amount * envelope;
            let channel = &mut self.channels[ch];
            let (now, hz) = channel.coeffs[0].get((kind, pitch.to_bits(), res.to_bits(), rate.to_bits()), || coeffs(kind, pitch, res, rate));
            let before = (across < 1.0).then(|| {
                channel.coeffs[1].get((previous, pitch.to_bits(), res.to_bits(), rate.to_bits()), || coeffs(previous, pitch, res, rate)).0
            });
            let driven = blend.mul_add(tanh_bounded(x * drive) - x, x);
            let (u0, u1) = channel.twice.upsample(driven);
            let mut y = [channel.cores[active].tick(u0, &now), channel.cores[active].tick(u1, &now)];
            if let Some(before) = before {
                let fading = &mut channel.cores[1 - active];
                let z = [fading.tick(u0, &before), fading.tick(u1, &before)];
                y = [(y[0] - z[0]).mul_add(across, z[0]), (y[1] - z[1]).mul_add(across, z[1])];
            }
            let wet = channel.twice.downsample(y[0], y[1]) * makeup;
            let mixed = if dry_running {
                let (d0, d1) = channel.dry.upsample(x);
                let dry = channel.dry.downsample(d0, d1);
                (wet - dry).mul_add(mix, dry)
            } else {
                wet
            };
            out[ch] = mixed * output;
            if ch == 0 {
                self.reading = Reading { cutoff_hz: hz, envelope, lfo_phase: self.lfo.phase() };
            }
        }
        out
    }
}

/// One frame's glides, LFO levels and envelope.
struct Motion {
    octave: f64,
    res: f64,
    drive: f64,
    blend: f64,
    lfo_amount: f64,
    env_amount: f64,
    mix: f64,
    output: f64,
    levels: [f64; 2],
    envelope: f64,
}

/// The corner in hertz a `pitch` octaves above 1 Hz names, held where the
/// filter can go: what the coefficients are worked at and the panel reads.
fn corner_hz(pitch: f64) -> f64 {
    pitch.exp2().clamp(FLOOR_HZ, CEILING_HZ)
}

/// The numbers one channel's filter of `kind` runs on, at `rate`, for a
/// corner `pitch` octaves above 1 Hz and the resonance travel `res` — and
/// the corner in hertz, held where the filter can go.
fn coeffs(kind: Kind, pitch: f64, res: f64, rate: f64) -> (Coeffs, f64) {
    let hz = corner_hz(pitch);
    if kind == Kind::Ladder {
        let (gain, lift) = ladder_terms(res);
        return (Coeffs { kind, g: gain_for(ringing_at(hz, res, rate), rate), flat: gain, k: lift }, hz);
    }
    let flat_q = kind.flat_q();
    let g = (std::f64::consts::PI * hz.min(0.45 * rate) / rate).tan();
    (Coeffs { kind, g, flat: 1.0 / flat_q, k: damping(res, flat_q) }, hz)
}
