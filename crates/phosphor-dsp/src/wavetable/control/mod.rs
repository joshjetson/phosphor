//! A voice's control tick: its sources stepped on, the matrix applied, and
//! every knob it plays from — the panel's, moved by the matrix — turned
//! into the units its sound runs in and slid toward across the tick.
//!
//! The order is the one the sound depends on: the sources first (an
//! envelope's level is what the matrix reads), then the offsets, then each
//! part of the sound from its knobs — the oscillators ([`oscs`]), the sub
//! and the noise, the filters ([`filters`]) and the amplifier. Nothing here
//! allocates; the costliest steps — the unison stack's ratios and pans, a
//! corner's `tan` — are worked again only when the knobs behind them have
//! moved.

mod filters;
pub(super) mod oscs;

use super::curves::{bipolar, curve_bend, level_gain, lfo_hz, rise_seconds, segment_seconds, smooth_seconds, volume_db};
use super::env::Times;
use super::lfo::{Mode, Settings as LfoSettings, Shape, DIVISIONS};
use super::matrix::{Source, Spread, SOURCE_COUNT};
use super::panel::{
    env, env_param, lfo, lfo_param, macro_param, on, ENVS, LFOS, MACROS, NOISE_TYPES, OSCS, PARAM_COUNT, P_NOISE_COLOUR,
    P_NOISE_LEVEL, P_NOISE_ON, P_NOISE_PAN, P_NOISE_ROUTE, P_NOISE_TYPE, P_SUB_LEVEL, P_SUB_OCT, P_SUB_ON, P_SUB_PAN,
    P_SUB_ROUTE, P_SUB_SHAPE, P_VEL_AMP, P_VOLUME, ROUTES, SUB_OCTAVES, SUB_SHAPES,
};
use super::osc::step_for;
use super::route::Route;
use super::sound::{Side, Sound};
use super::sub_noise::{NoiseKind, NoiseSource};
use super::table::read::{Band, Lanes};
use super::tick::Ramp;
use super::unison::pan_gains;
use super::voice::Voice;
use super::Context;
use crate::level::db_to_gain;
use crate::memo::Memo;
use crate::noise::white_noise;
use crate::switch::selector;

use filters::FilterMemos;
use oscs::OscMemos;

/// The note a voice's `note` source and the filters' key tracking are
/// centred on: middle C.
const KEY_CENTRE: f64 = 60.0;

/// What the `note` source swings across the keyboard: a tenth of a knob's
/// travel an octave, so 100 % on a cutoff — ten octaves along its knob —
/// tracks the keys exactly.
const NOTE_SPAN: f64 = 120.0;

/// A panel's envelope `env` in its units, its knobs read through `knob`.
pub(super) fn env_times(knob: &dyn Fn(usize) -> f32, e: usize) -> Times {
    let k = |field: usize| knob(env_param(e, field));
    Times {
        delay: segment_seconds(k(env::DELAY)),
        attack: segment_seconds(k(env::ATTACK)),
        hold: segment_seconds(k(env::HOLD)),
        decay: segment_seconds(k(env::DECAY)),
        sustain: f64::from(k(env::SUSTAIN)),
        release: segment_seconds(k(env::RELEASE)),
        attack_bend: curve_bend(k(env::ATTACK_CURVE)),
        fall_bend: curve_bend(k(env::FALL_CURVE)),
    }
}

/// A panel's LFO `l` in its units: its selectors read off the panel, its
/// knobs through `knob`.
pub(super) fn lfo_settings(panel: &[f32; PARAM_COUNT], knob: &dyn Fn(usize) -> f32, l: usize) -> LfoSettings {
    let at = |field: usize| lfo_param(l, field);
    let synced = on(panel[at(lfo::SYNC)]).then(|| DIVISIONS[selector(panel[at(lfo::DIVISION)], DIVISIONS.len())].1);
    LfoSettings {
        shape: Shape::of(panel, l),
        mode: Mode::ALL[selector(panel[at(lfo::MODE)], Mode::ALL.len())],
        hz: lfo_hz(knob(at(lfo::RATE))),
        synced,
        phase: f64::from(knob(at(lfo::PHASE))),
        rise: rise_seconds(knob(at(lfo::RISE))),
        smooth: smooth_seconds(knob(at(lfo::SMOOTH))),
    }
}

/// Where a source's route selector sends it.
pub(super) fn route(value: f32) -> Route {
    Route::ALL[selector(value, ROUTES)]
}

/// Set a side source for the tick: switched `on` or not — under a note it
/// fades in or out — its `level` and `pan` as two channel gains, and its
/// road.
/// A side source's tick: in or out (`on`), at its level and pan, along its
/// road. `on` already counts a switch of its own (its shape, its type)
/// that is dipping it out to land.
fn set_side(side: &mut Side, on: bool, level: f32, pan: f32, route: Route, Step { samples, snap }: Step) {
    let gain = level_gain(level);
    let (l, r) = pan_gains(bipolar(pan));
    side.presence.set(if on { 1.0 } else { 0.0 }, snap);
    side.presence.tick(samples);
    side.road.set(route, samples, snap);
    aim(&mut side.left, (gain * l) as f32, samples, snap);
    aim(&mut side.right, (gain * r) as f32, samples, snap);
}

/// What the note moves the oscillators by this tick: its pitch in
/// semitones, the bend in it, and how far unison spread moves each one's
/// voices off its position.
#[derive(Debug, Clone, Copy)]
pub(super) struct Moves {
    pub pitch: f64,
    pub spread: [Spread; OSCS],
}

/// How much of the tick is left, and whether every value lands at once
/// rather than sliding — a voice's first tick after silence.
#[derive(Debug, Clone, Copy)]
pub(super) struct Step {
    pub samples: usize,
    pub snap: bool,
}

/// Slide `ramp` to `target` across the tick, or land on it at once.
pub(super) fn aim(ramp: &mut Ramp, target: f32, samples: usize, snap: bool) {
    if snap {
        ramp.land(target);
    } else {
        ramp.aim(target, samples);
    }
}

/// The answers a voice's tick keeps between ticks, each keyed on exactly
/// what it is worked from (see [`Memo`]): through a held note almost all of
/// them hold still, and the `exp`, `tan` and `log2` behind them are not
/// paid again.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Memos {
    oscs: OscMemos,
    sub_band: Memo<(u64, u64), Band>,
    tilt: Memo<u64, f64>,
    filters: FilterMemos,
    volume: Memo<u32, f64>,
}

impl Voice {
    /// One control tick: the `samples` left in it, the sources moved on by
    /// as much. `snap` lands every value at once rather than sliding — a
    /// voice's first tick after silence.
    pub(super) fn control(&mut self, ctx: &Context<'_>, samples: usize, snap: bool) {
        let panel = ctx.panel;
        let seconds = samples as f64 / ctx.sample_rate;
        // The glide moves on first, so the sources' `note` hears it.
        let gap = self.target_pitch - self.pitch;
        self.pitch = if self.glide_rate > 0.0 { self.pitch + gap.clamp(-self.glide_rate * seconds, self.glide_rate * seconds) } else { self.target_pitch };

        // The sources, at the panel as the last tick's matrix left it (an
        // envelope's own times can be destinations too).
        let moved = |offsets: &[f32; PARAM_COUNT], index: usize| (panel[index] + offsets[index]).clamp(0.0, 1.0);
        let mut sources = [0.0f32; SOURCE_COUNT];
        for e in 0..ENVS {
            let times = env_times(&|i| moved(&self.offsets, i), e);
            sources[Source::Env1 as usize + e] = self.envs[e].advance(&times, samples, ctx.sample_rate) as f32;
        }
        for l in 0..LFOS {
            let settings = lfo_settings(panel, &|i| moved(&self.offsets, i), l);
            // Each LFO draws its random shapes from a sequence of its own.
            let seed = self.serial ^ (l as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            sources[Source::Lfo1 as usize + l] = self.lfos[l].advance(&settings, &ctx.curves[l], ctx.song, seconds, seed) as f32;
        }
        for m in 0..MACROS {
            sources[Source::macro_(m) as usize] = moved(&self.offsets, macro_param(m));
        }
        sources[Source::Velocity as usize] = self.velocity as f32;
        sources[Source::ReleaseVelocity as usize] = self.release_velocity;
        sources[Source::Note as usize] = ((self.pitch - KEY_CENTRE) / NOTE_SPAN) as f32;
        sources[Source::Wheel as usize] = ctx.wheel;
        sources[Source::Bend as usize] = ctx.lever;
        sources[Source::Pressure as usize] = self.pressure.unwrap_or(ctx.pressure);
        sources[Source::Random as usize] = (0.5 + 0.5 * white_noise(self.serial ^ 0x5EED)) as f32;
        let mut spread = [Spread::default(); OSCS];
        ctx.plan.apply(&sources, &mut self.offsets, &mut spread);
        let knob = |index: usize| moved(&self.offsets, index);

        let sound = self.sound.get_or_insert_with(|| Sound::new(ctx));
        let memos = &mut self.memos;
        let sr = ctx.sample_rate;
        let step = Step { samples, snap };
        let moves = Moves { pitch: self.pitch + ctx.bend, spread };
        let a_hz = oscs::tick(&mut self.osc, sound, &mut memos.oscs, ctx, &knob, moves, step);

        // The sub, under oscillator A: worked out only while it sounds. A
        // new shape dips it out and back.
        let shape = sound.sub_frame.settle(selector(panel[P_SUB_SHAPE], SUB_SHAPES), &sound.sub.presence, snap);
        let sub_on = on(panel[P_SUB_ON]) && shape.heard;
        set_side(&mut sound.sub, sub_on, knob(P_SUB_LEVEL), knob(P_SUB_PAN), route(panel[P_SUB_ROUTE]), step);
        if sound.sub.presence.present() {
            let sub_hz = a_hz / f64::from(2u32 << selector(panel[P_SUB_OCT], SUB_OCTAVES));
            sound.sub_step = step_for(sub_hz, sr) as u32;
            let band = memos.sub_band.get((sub_hz.to_bits(), ctx.limit.to_bits()), || Band::for_pitch(sub_hz, ctx.limit));
            sound.sub_lanes = Lanes::new(ctx.shapes, band);
        }

        // The noise, its tilt and clock following oscillator A's note. A
        // new type dips it out and back.
        let noise_route = route(panel[P_NOISE_ROUTE]);
        let kind = NoiseKind::ALL[selector(panel[P_NOISE_TYPE], NOISE_TYPES)];
        let noise_on = on(panel[P_NOISE_ON]) && sound.noise_kind.settle(kind, &sound.noise.presence, snap).heard;
        set_side(&mut sound.noise, noise_on, knob(P_NOISE_LEVEL), knob(P_NOISE_PAN), noise_route, step);
        if sound.noise.presence.present() {
            sound.colour = bipolar(knob(P_NOISE_COLOUR));
            sound.tilt = memos.tilt.get(a_hz.to_bits(), || NoiseSource::tilt(a_hz, sr));
            sound.clock = NoiseSource::clock(a_hz, sr);
        }

        filters::tick(sound, &mut memos.filters, &mut self.filters, ctx, &knob, self.pitch - KEY_CENTRE, step);

        // The amplifier: ENV 1, the velocity's share and the volume.
        let depth = f64::from(knob(P_VEL_AMP));
        let velocity = 1.0 - depth + depth * self.velocity * self.velocity;
        let volume_knob = knob(P_VOLUME);
        let volume = memos.volume.get(volume_knob.to_bits(), || volume_db(volume_knob).map_or(0.0, db_to_gain));
        // Never landed at once: a voice taken over while it sounds slides
        // from where it was, and a fresh one is already at nothing.
        let amp = f64::from(sources[Source::Env1 as usize]) * velocity * volume;
        sound.amp.aim(amp as f32, samples);
    }
}
