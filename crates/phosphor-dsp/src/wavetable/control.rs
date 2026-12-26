//! A voice's control tick: its sources stepped on, the matrix applied, and
//! every knob it plays from — the panel's, moved by the matrix — turned
//! into the units its sound runs in and slid toward across the tick.
//!
//! The order is the one the sound depends on: the sources first (an
//! envelope's level is what the matrix reads), then the offsets, then each
//! part of the sound from its knobs. Nothing here allocates; the costliest
//! steps — the unison stack's ratios and pans — are worked again only when
//! the knobs behind them have moved.

use super::curves::{
    bipolar, curve_bend, cutoff_hz, detune_cents, drive_db, fine_cents, level_gain, lfo_hz, note_hz, rise_seconds,
    segment_seconds, smooth_seconds, volume_db,
};
use super::env::Times;
use super::filter::{self, Kind, Settings as FilterSettings};
use super::lfo::{Mode, Settings as LfoSettings, Shape, DIVISIONS};
use super::matrix::{Source, SOURCE_COUNT};
use super::osc::{step_for, CYCLE};
use super::panel::{
    env, filt, filter_param, lfo, lfo_param, on, osc, osc_param, env_param, ENVS, FILTER_TYPES, LFOS, NOISE_TYPES,
    OCTAVES, OSCS, PARAM_COUNT, P_NOISE_COLOUR, P_NOISE_LEVEL, P_NOISE_ON, P_NOISE_PAN, P_NOISE_TYPE, P_SUB_LEVEL,
    P_SUB_OCT, P_SUB_ON, P_SUB_PAN, P_SUB_SHAPE, P_VEL_AMP, P_VOLUME, SEMITONES, SUB_OCTAVES, SUB_SHAPES, UNISON_MAX,
};
use super::sub_noise::{NoiseKind, NoiseSource};
use super::table::read::{Band, Lanes};
use super::tick::Ramp;
use super::unison::{pan_gains, Settings as Unison, Stack};
use super::voice::{Side, Sound, Voice};
use super::Context;
use crate::level::db_to_gain;
use crate::memo::Memo;
use crate::noise::white_noise;
use crate::switch::selector;

/// The note a voice's `note` source and the filter's key tracking are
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
        shape: Shape::ALL[selector(panel[at(lfo::SHAPE)], Shape::ALL.len())],
        mode: Mode::ALL[selector(panel[at(lfo::MODE)], Mode::ALL.len())],
        hz: lfo_hz(knob(at(lfo::RATE))),
        synced,
        phase: f64::from(knob(at(lfo::PHASE))),
        rise: rise_seconds(knob(at(lfo::RISE))),
        smooth: smooth_seconds(knob(at(lfo::SMOOTH))),
    }
}

/// An oscillator's unison controls in their units.
fn unison(panel: &[f32; PARAM_COUNT], knob: &dyn Fn(usize) -> f32, o: usize) -> Unison {
    let k = |field: usize| knob(osc_param(o, field));
    Unison {
        count: selector(panel[osc_param(o, osc::UNISON)], UNISON_MAX) + 1,
        cents: detune_cents(k(osc::DETUNE)),
        spread: f64::from(k(osc::SPREAD)),
        blend: f64::from(k(osc::BLEND)),
        width: f64::from(k(osc::WIDTH)),
        pan: bipolar(k(osc::PAN)),
    }
}

/// An oscillator's pitch offset from its note, in semitones.
fn tuning(panel: &[f32; PARAM_COUNT], knob: &dyn Fn(usize) -> f32, o: usize) -> f64 {
    let octave = selector(panel[osc_param(o, osc::OCT)], OCTAVES) as f64 - 3.0;
    let semi = selector(panel[osc_param(o, osc::SEMI)], SEMITONES) as f64 - 12.0;
    12.0 * octave + semi + fine_cents(knob(osc_param(o, osc::FINE))) / 100.0
}

/// A side source's two gains: a level and a pan.
fn side(on: bool, level: f32, pan: f32) -> (bool, f32, f32) {
    let gain = level_gain(level);
    let (l, r) = pan_gains(bipolar(pan));
    (on, (gain * l) as f32, (gain * r) as f32)
}

fn aim_side(side: &mut Side, (on, l, r): (bool, f32, f32), samples: usize, snap: bool) {
    side.on = on;
    aim(&mut side.left, l, samples, snap);
    aim(&mut side.right, r, samples, snap);
}

fn aim(ramp: &mut Ramp, target: f32, samples: usize, snap: bool) {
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
    hz: [Memo<u64, f64>; OSCS],
    band: [Memo<(u64, u64), Band>; OSCS],
    sub_band: Memo<(u64, u64), Band>,
    tilt: Memo<u64, f64>,
    corner: Memo<(u32, u32, u64), f64>,
    drive: Memo<u32, Option<f64>>,
    damping: Memo<(u64, usize), (f64, f64)>,
    volume: Memo<u32, f64>,
}

impl Sound {
    /// A voice's first sound: everything at rest, the stacks and lanes for
    /// one voice of the first level, to be set by its first tick.
    pub(super) fn new(ctx: &Context<'_>) -> Self {
        let lone = Stack::new(Unison { count: 1, cents: 0.0, spread: 0.0, blend: 0.0, width: 0.0, pan: 0.0 });
        let rest = Band { level: 0, upper: 0.0 };
        Self {
            osc_on: [false; OSCS],
            stacks: [lone; OSCS],
            lanes: std::array::from_fn(|o| Lanes::new(ctx.tables[o], rest)),
            old_lanes: std::array::from_fn(|o| Lanes::new(ctx.tables[o], rest)),
            old_share: [Ramp::default(); OSCS],
            position: [Ramp::default(); OSCS],
            level: [Ramp::default(); OSCS],
            sub: Side::default(),
            sub_frame: 0,
            sub_lanes: Lanes::new(ctx.shapes, rest),
            sub_step: 0,
            noise: Side::default(),
            noise_kind: NoiseKind::White,
            colour: 0.0,
            tilt: 1.0,
            clock: 0.0,
            filter_on: false,
            filter: FilterSettings { kind: Kind::Lp12, g: 1.0, resonance: 0.0, drive: None, mix: 1.0, pan: 0.0 },
            g: Ramp::default(),
            k1: Ramp::default(),
            k2: Ramp::default(),
            amp: Ramp::default(),
        }
    }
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
            sources[Source::Lfo1 as usize + l] = self.lfos[l].advance(&settings, ctx.song, seconds, self.serial) as f32;
        }
        sources[Source::Velocity as usize] = self.velocity as f32;
        sources[Source::Note as usize] = ((self.pitch - KEY_CENTRE) / NOTE_SPAN) as f32;
        sources[Source::Wheel as usize] = ctx.wheel;
        sources[Source::Bend as usize] = ctx.lever;
        sources[Source::Pressure as usize] = self.pressure.unwrap_or(ctx.pressure);
        sources[Source::Random as usize] = (0.5 + 0.5 * white_noise(self.serial ^ 0x5EED)) as f32;
        ctx.plan.apply(&sources, &mut self.offsets);
        let knob = |index: usize| moved(&self.offsets, index);

        let sound = self.sound.get_or_insert_with(|| Sound::new(ctx));
        let memos = &mut self.memos;
        let sr = ctx.sample_rate;
        let pitch = self.pitch + ctx.bend;
        // The oscillators.
        let mut a_hz = 0.0;
        for o in 0..OSCS {
            let semitones = pitch + tuning(panel, &knob, o);
            let hz = memos.hz[o].get(semitones.to_bits(), || note_hz(semitones));
            if o == 0 {
                a_hz = hz;
            }
            let settings = unison(panel, &knob, o);
            if settings != sound.stacks[o].settings {
                sound.stacks[o] = Stack::new(settings);
            }
            let stack = &sound.stacks[o];
            let base = step_for(hz, sr);
            let snap_steps = snap || stack.count != self.osc[o].count();
            self.osc[o].aim(stack, base, samples, snap_steps);
            // The band for the sharpest the stack runs this tick.
            let sharpest = (self.osc[o].widest_step(stack) * CYCLE).max(base * stack.widest) / CYCLE * sr;
            let band = memos.band[o].get((sharpest.to_bits(), ctx.limit.to_bits()), || Band::for_pitch(sharpest, ctx.limit));
            sound.lanes[o] = Lanes::new(ctx.tables[o], band);
            // A table swapped under the note fades out across its ticks; a
            // note begun since hears only the new one.
            if let Some((old, share)) = ctx.before[o] {
                sound.old_lanes[o] = Lanes::new(old, band);
                aim(&mut sound.old_share[o], if snap { 0.0 } else { share }, samples, snap);
            }
            sound.osc_on[o] = on(panel[osc_param(o, osc::ON)]);
            aim(&mut sound.position[o], knob(osc_param(o, osc::POS)), samples, snap);
            aim(&mut sound.level[o], level_gain(knob(osc_param(o, osc::LEVEL))) as f32, samples, snap);
        }

        // The sub, under oscillator A: worked out only while it sounds.
        let sub_on = on(panel[P_SUB_ON]);
        if sub_on {
            sound.sub_frame = selector(panel[P_SUB_SHAPE], SUB_SHAPES);
            let sub_hz = a_hz / f64::from(2u32 << selector(panel[P_SUB_OCT], SUB_OCTAVES));
            sound.sub_step = step_for(sub_hz, sr) as u32;
            let band = memos.sub_band.get((sub_hz.to_bits(), ctx.limit.to_bits()), || Band::for_pitch(sub_hz, ctx.limit));
            sound.sub_lanes = Lanes::new(ctx.shapes, band);
        }
        aim_side(&mut sound.sub, side(sub_on, knob(P_SUB_LEVEL), knob(P_SUB_PAN)), samples, snap);

        // The noise, its tilt and clock following oscillator A's note.
        let noise_on = on(panel[P_NOISE_ON]);
        if noise_on {
            sound.noise_kind = NoiseKind::ALL[selector(panel[P_NOISE_TYPE], NOISE_TYPES)];
            sound.colour = bipolar(knob(P_NOISE_COLOUR));
            sound.tilt = memos.tilt.get(a_hz.to_bits(), || NoiseSource::tilt(a_hz, sr));
            sound.clock = NoiseSource::clock(a_hz, sr);
        }
        aim_side(&mut sound.noise, side(noise_on, knob(P_NOISE_LEVEL), knob(P_NOISE_PAN)), samples, snap);

        // The filter.
        let f = |field: usize| filter_param(0, field);
        let kind = Kind::ALL[selector(panel[f(filt::TYPE)], FILTER_TYPES)];
        let (cut, key) = (knob(f(filt::CUTOFF)), knob(f(filt::KEY)));
        let g = memos.corner.get((cut.to_bits(), key.to_bits(), self.pitch.to_bits()), || {
            let tracked = cutoff_hz(cut) * ((self.pitch - KEY_CENTRE) / 12.0 * f64::from(key)).exp2();
            filter::prewarped(tracked, sr)
        });
        let drive = knob(f(filt::DRIVE));
        sound.filter_on = on(panel[f(filt::ON)]);
        sound.filter = FilterSettings {
            kind,
            g,
            resonance: f64::from(knob(f(filt::RES))),
            drive: memos.drive.get(drive.to_bits(), || (drive > 0.0).then(|| db_to_gain(drive_db(drive)))),
            mix: f64::from(knob(f(filt::MIX))),
            pan: bipolar(knob(f(filt::PAN))),
        };
        let settings = sound.filter;
        let (k1, k2) = memos.damping.get((settings.resonance.to_bits(), kind as usize), || settings.damping());
        aim(&mut sound.g, g as f32, samples, snap);
        aim(&mut sound.k1, k1 as f32, samples, snap);
        aim(&mut sound.k2, k2 as f32, samples, snap);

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
