//! One voice: its note, its sources (envelopes, LFOs, the note's own
//! random level and pressure), the knobs the matrix moves for it, and the
//! sound — oscillator, sub and noise into the filter, then the amplifier.
//!
//! What each tick works out from the panel is [`super::control`]'s; this
//! file holds the voice's state, its notes, and the per-sample loop that
//! slides between ticks.

use super::alloc::Strike;
use super::control::Memos;
use super::env::Envelope;
use super::filter::{Coeffs, Filter, Kind, Settings as FilterSettings};
use super::lfo::Lfo;
use super::osc::{Osc, Source};
use super::panel::{filt, filter_param, osc, osc_param, ENVS, FILTER_TYPES, LFOS, OSCS, PARAM_COUNT};
use super::sub_noise::{NoiseKind, NoiseSource, Sub};
use super::table::read::Lanes;
use super::tick::{Ramp, TICK};
use super::unison::Stack;
use super::Context;
use crate::switch::selector;

/// One source beside the oscillators, as a tick sets it: on or off, and
/// its two channel gains slid across the tick.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Side {
    pub on: bool,
    pub left: Ramp,
    pub right: Ramp,
}

/// Everything one tick works out for a voice's sound.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sound {
    pub osc_on: [bool; OSCS],
    pub stacks: [Stack; OSCS],
    pub lanes: [Lanes; OSCS],
    /// A swapped table fading out: the lanes it is read through and its
    /// share of the sound.
    pub old_lanes: [Lanes; OSCS],
    pub old_share: [Ramp; OSCS],
    pub position: [Ramp; OSCS],
    pub level: [Ramp; OSCS],
    pub sub: Side,
    pub sub_frame: usize,
    pub sub_lanes: Lanes,
    pub sub_step: u32,
    pub noise: Side,
    pub noise_kind: NoiseKind,
    pub colour: f64,
    pub tilt: f64,
    pub clock: f64,
    pub filter_on: bool,
    pub filter: FilterSettings,
    /// The filter's corner and dampings, slid across the tick.
    pub g: Ramp,
    pub k1: Ramp,
    pub k2: Ramp,
    pub amp: Ramp,
}

#[derive(Debug, Clone)]
pub struct Voice {
    pub(super) note: u8,
    pub(super) velocity: f64,
    /// Which note this is since the instrument started: what its random
    /// levels and its unison phases are drawn under.
    pub(super) serial: u64,
    /// The pitch it is at now and gliding to, in semitones.
    pub(super) pitch: f64,
    pub(super) target_pitch: f64,
    /// Semitones the glide moves a second; zero when it jumps.
    pub(super) glide_rate: f64,
    pub(super) envs: [Envelope; ENVS],
    pub(super) lfos: [Lfo; LFOS],
    /// The key's own pressure, 0..1, if it has had any.
    pub(super) pressure: Option<f32>,
    /// The knobs the matrix moves for this voice, by how far.
    pub(super) offsets: [f32; PARAM_COUNT],
    pub(super) osc: [Osc; OSCS],
    pub(super) sub: Sub,
    pub(super) noise: NoiseSource,
    pub(super) filter: Filter,
    pub(super) sound: Option<Sound>,
    pub(super) memos: Memos,
}

impl Voice {
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self {
            note: 0,
            velocity: 0.0,
            serial: 0,
            pitch: 0.0,
            target_pitch: 0.0,
            glide_rate: 0.0,
            envs: [Envelope::default(); ENVS],
            lfos: [Lfo::default(); LFOS],
            pressure: None,
            offsets: [0.0; PARAM_COUNT],
            osc: [Osc::default(); OSCS],
            sub: Sub::default(),
            noise: NoiseSource::new(index as u32 + 1),
            filter: Filter::default(),
            sound: None,
            memos: Memos::default(),
        }
    }

    /// Silent: nothing left to render.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.envs[0].is_idle()
    }

    /// The key is still down (or the pedal holds it).
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.envs[0].is_held()
    }

    /// How loud it is now: the amplifier's envelope.
    #[must_use]
    pub fn loudness(&self) -> f64 {
        self.envs[0].level()
    }

    /// Every envelope to its release.
    pub fn release(&mut self) {
        self.envs.iter_mut().for_each(Envelope::gate_off);
    }

    /// Silent at once, for a reset — and nothing remembered from before it,
    /// which may have been at another sample rate.
    pub fn kill(&mut self) {
        self.envs.iter_mut().for_each(Envelope::reset);
        self.sound = None;
        self.memos = Memos::default();
    }

    /// A note arrives. A new articulation starts the envelopes and LFOs
    /// again; on a voice that was silent it also starts the stack's phases,
    /// the sub's and the filter's memory afresh — a voice taken over while
    /// it sounds keeps them, so it never clicks. A legato note only moves
    /// the pitch.
    pub(super) fn begin(&mut self, ctx: &Context<'_>, strike: Strike, serial: u64, fresh: bool) {
        self.note = strike.note;
        self.target_pitch = f64::from(strike.note);
        match strike.glide {
            Some((from, rate)) => {
                if fresh {
                    self.pitch = from;
                }
                self.glide_rate = rate;
            }
            None => {
                self.pitch = self.target_pitch;
                self.glide_rate = 0.0;
            }
        }
        if !strike.retrigger {
            return;
        }
        self.velocity = strike.velocity;
        self.serial = serial;
        self.pressure = None;
        self.envs.iter_mut().for_each(Envelope::gate_on);
        for l in 0..LFOS {
            let settings = super::control::lfo_settings(ctx.panel, &|i| ctx.panel[i], l);
            self.lfos[l].start(&settings);
        }
        if fresh {
            for (o, oscillator) in self.osc.iter_mut().enumerate() {
                let knob = |field: usize| f64::from(ctx.panel[osc_param(o, field)]);
                oscillator.start(knob(osc::PHASE), knob(osc::PHASE_RAND), serial.wrapping_mul(OSCS as u64 + 1) + o as u64);
            }
            self.sub.start();
            let kind = Kind::ALL[selector(ctx.panel[filter_param(0, filt::TYPE)], FILTER_TYPES)];
            self.filter.start(kind, f64::from(ctx.panel[filter_param(0, filt::RES)]));
        }
    }

    /// The next `left.len()` samples of this voice, all inside the current
    /// tick, added into the block's outputs.
    pub(super) fn render(&mut self, ctx: &Context<'_>, left: &mut [f32], right: &mut [f32]) {
        let Some(sound) = self.sound.as_mut() else { return };
        let n = left.len();
        debug_assert!(n <= TICK);
        let mut l = [0.0f32; TICK];
        let mut r = [0.0f32; TICK];
        for (o, oscillator) in self.osc.iter_mut().enumerate() {
            if !sound.osc_on[o] {
                continue;
            }
            let now = Source { table: ctx.tables[o], lanes: &sound.lanes[o] };
            let before = ctx.before[o].map(|(table, _)| (Source { table, lanes: &sound.old_lanes[o] }, &mut sound.old_share[o]));
            let out = (&mut l[..n], &mut r[..n]);
            oscillator.render(now, before, &sound.stacks[o], &mut sound.position[o], &mut sound.level[o], out);
        }
        for j in 0..n {
            let (mut side_l, mut side_r) = (0.0f32, 0.0f32);
            if sound.sub.on {
                let y = self.sub.tick(ctx.shapes, &sound.sub_lanes, sound.sub_frame, sound.sub_step);
                side_l += y * sound.sub.left.next();
                side_r += y * sound.sub.right.next();
            }
            if sound.noise.on {
                let y = self.noise.tick(sound.noise_kind, sound.colour, sound.tilt, sound.clock) as f32;
                side_l += y * sound.noise.left.next();
                side_r += y * sound.noise.right.next();
            }
            let dry = (f64::from(l[j] + side_l), f64::from(r[j] + side_r));
            let (g, k1, k2) = (sound.g.next(), sound.k1.next(), sound.k2.next());
            let (wl, wr) = if sound.filter_on {
                let coeffs = Coeffs::new(sound.filter.kind, f64::from(g), (f64::from(k1), f64::from(k2)));
                self.filter.tick(dry, &sound.filter, &coeffs)
            } else {
                dry
            };
            let amp = f64::from(sound.amp.next());
            left[j] += (wl * amp) as f32;
            right[j] += (wr * amp) as f32;
        }
    }
}
