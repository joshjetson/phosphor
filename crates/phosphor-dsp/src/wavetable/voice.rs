//! One voice: its note, its sources (envelopes, LFOs, the note's own
//! random level and pressure), the knobs the matrix moves for it, and the
//! sound — two oscillators, the sub and the noise, each to the filter it
//! names, the two filters joined in series or side by side, then the
//! amplifier.
//!
//! What each tick works out from the panel is [`super::control`]'s, into
//! [`super::sound`]; this file holds the voice's state, its notes, and the
//! per-sample loop that slides between ticks.

use super::alloc::Strike;
use super::control::Memos;
use super::env::Envelope;
use super::filter::{Coeffs, Filter};
use super::lfo::Lfo;
use super::matrix::Spread;
use super::osc::{Osc, Place, Reading, Source};
use super::panel::{filt, filter_param, kind_of, osc, osc_param, ENVS, FILTERS, LFOS, OSCS, PARAM_COUNT};
use super::route::{balance, Buses, Mode, Pair};
use super::sound::{FilterSound, OscSound, Side, Sound};
use super::sub_noise::{NoiseSource, Sub};
use super::tick::{Fade, TICK};
use super::warp::Shaping;
use super::Context;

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
    /// How hard its key was let go, 0..1: nothing while it is held.
    pub(super) release_velocity: f32,
    /// The knobs the matrix moves for this voice, by how far.
    pub(super) offsets: [f32; PARAM_COUNT],
    pub(super) osc: [Osc; OSCS],
    /// Each oscillator's last sample, before its level and pan: what the
    /// other one's warp reads, a sample late, so neither waits on the
    /// other and either may read the other at once.
    last: [f32; OSCS],
    pub(super) sub: Sub,
    pub(super) noise: NoiseSource,
    pub(super) filters: [Filter; FILTERS],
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
            release_velocity: 0.0,
            offsets: [0.0; PARAM_COUNT],
            osc: [Osc::default(); OSCS],
            last: [0.0; OSCS],
            sub: Sub::default(),
            noise: NoiseSource::new(index as u32 + 1),
            filters: std::array::from_fn(|_| Filter::default()),
            sound: None,
            memos: Memos::default(),
        }
    }

    /// Room for everything sized by the sample rate: where the instrument
    /// is started, never on the audio thread.
    pub fn prepare(&mut self, sample_rate: f64) {
        self.filters.iter_mut().for_each(|f| f.prepare(sample_rate));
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
    /// again; on a voice that was silent it also starts the stacks' phases,
    /// the sub's and the filters' memory afresh — a voice taken over while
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
        self.release_velocity = 0.0;
        self.envs.iter_mut().for_each(Envelope::gate_on);
        for l in 0..LFOS {
            let settings = super::control::lfo_settings(ctx.panel, &|i| ctx.panel[i], l);
            self.lfos[l].start(&settings);
        }
        if fresh {
            // One seed for every note and oscillator: the note's serial
            // counts in steps of as many oscillators as there are.
            for (o, oscillator) in self.osc.iter_mut().enumerate() {
                let knob = |field: usize| f64::from(ctx.panel[osc_param(o, field)]);
                oscillator.start(knob(osc::PHASE), knob(osc::PHASE_RAND), serial.wrapping_mul(OSCS as u64) + o as u64);
            }
            self.last = [0.0; OSCS];
            self.sub.start();
            for (n, filter) in self.filters.iter_mut().enumerate() {
                filter.start(kind_of(ctx.panel, n), f64::from(ctx.panel[filter_param(n, filt::RES)]));
            }
        }
    }

    /// The next `left.len()` samples of this voice, all inside the current
    /// tick, added into the block's outputs.
    pub(super) fn render(&mut self, ctx: &Context<'_>, left: &mut [f32], right: &mut [f32]) {
        let Some(sound) = self.sound.as_mut() else { return };
        debug_assert!(left.len() <= TICK);
        for (l_out, r_out) in left.iter_mut().zip(right.iter_mut()) {
            // The oscillators, each hearing the other as it was a sample
            // ago, and each sent where it goes when it is heard.
            let mut oscs = Buses::default();
            let mut mono = [0.0f32; OSCS];
            let reads: [bool; OSCS] = std::array::from_fn(|o| sound.oscs[o].runs && sound.oscs[o].warp.uses_other());
            for (o, own_mono) in mono.iter_mut().enumerate() {
                let s = &mut sound.oscs[o];
                if !s.runs {
                    continue;
                }
                let other = OSCS - 1 - o;
                let (pair, own) = sample(&mut self.osc[o], s, ctx, o, self.last[other], reads[other]);
                *own_mono = own;
                if s.presence.present() {
                    s.road.send(&mut oscs, sound.mode, faded(&mut s.presence, pair));
                }
            }
            self.last = mono;

            let mut sides = Buses::default();
            if sound.sub.presence.present() {
                let y = self.sub.tick(ctx.shapes, &sound.sub_lanes, sound.sub_frame.key(), sound.sub_step);
                send_side(&mut sound.sub, &mut sides, sound.mode, y);
            }
            if sound.noise.presence.present() {
                let y = self.noise.tick(sound.noise_kind.key(), sound.colour, sound.tilt, sound.clock) as f32;
                send_side(&mut sound.noise, &mut sides, sound.mode, y);
            }

            let gains = match sound.mode {
                Mode::Parallel => balance(f64::from(sound.balance.next())),
                Mode::Serial => (1.0, 1.0),
            };
            let [first, second] = &mut self.filters;
            let [first_sound, second_sound] = &mut sound.filters;
            let (wl, wr) = oscs.plus(sides).finish(
                sound.mode,
                gains,
                |p| through(first, first_sound, p),
                |p| through(second, second_sound, p),
            );
            let amp = f64::from(sound.amp.next());
            *l_out += (wl * amp) as f32;
            *r_out += (wr * amp) as f32;
        }
    }
}

/// One sample of oscillator `o`: its stereo pair at its level, and its mono
/// sum before its level, which the other oscillator hears when it is
/// `listening`. `heard` is the other oscillator's last mono sample.
#[inline]
fn sample(osc: &mut Osc, s: &mut OscSound, ctx: &Context<'_>, o: usize, heard: f32, listening: bool) -> ((f32, f32), f32) {
    let place = Place {
        position: s.position.next(),
        spread: Spread { scale: s.spread_scale.next(), shift: s.spread_shift.next() },
    };
    let now = Source { table: ctx.tables[o], lanes: &s.lanes };
    let before = ctx.before[o].map(|(table, _)| (Source { table, lanes: &s.old_lanes }, s.old_share.next()));
    let shaping = Shaping::new(s.warp, f64::from(s.warp_amount.next()), s.reach);
    let reading = Reading::new(now, before, place, shaping, f64::from(heard), ctx.dc_pole);
    let gain = s.level.next();
    let out = osc.sample(&reading, &s.stack, s.oversampled, listening);
    ((out.left * gain, out.right * gain), out.mono)
}

/// A source's stereo sample at its presence: whole, or while it fades in or
/// out, its share of it.
#[inline]
fn faded(presence: &mut Fade, (left, right): (f32, f32)) -> (f32, f32) {
    if !presence.fading() {
        return (left, right);
    }
    let share = presence.next();
    (left * share, right * share)
}

/// One sample `y` of a side source, at its gains and presence, along its
/// road.
#[inline]
fn send_side(side: &mut Side, buses: &mut Buses, mode: Mode, y: f32) {
    let pair = (y * side.left.next(), y * side.right.next());
    side.road.send(buses, mode, faded(&mut side.presence, pair));
}

/// One stereo sample through a filter, or past it when it is out of the
/// road — and, while it is switched in or out, crossfaded between the two.
#[inline]
fn through(filter: &mut Filter, s: &mut FilterSound, p: Pair) -> Pair {
    if !s.presence.present() {
        return p;
    }
    let targets = s.slide.next();
    let wet = filter.tick(p, &s.settings, &Coeffs::new(s.settings.kind, &targets));
    if !s.presence.fading() {
        return wet;
    }
    let share = f64::from(s.presence.next());
    (p.0 + (wet.0 - p.0) * share, p.1 + (wet.1 - p.1) * share)
}
