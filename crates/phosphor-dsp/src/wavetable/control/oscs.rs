//! The oscillators' share of a tick: each one's pitch, unison stack, warp,
//! rate and band, and the values its samples slide between.

use super::{aim, route, Moves, Step};
use crate::memo::Memo;
use crate::switch::selector;
use crate::wavetable::curves::{bipolar, detune_cents, fine_cents, level_gain, note_hz};
use crate::wavetable::osc::{step_for, Osc, CYCLE};
use crate::wavetable::panel::{on, osc, osc_param, warp_of, HQ_MODES, OCTAVES, OSCS, PARAM_COUNT, SEMITONES, UNISON_MAX};
use crate::wavetable::sound::Sound;
use crate::wavetable::table::read::{Band, Lanes};
use crate::wavetable::unison::{Settings as Unison, Stack};
use crate::wavetable::warp::{Hq, Shaping, Warp};
use crate::wavetable::Context;

/// The oscillators' remembered answers: each one's pitch in hertz and its
/// band.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::wavetable) struct OscMemos {
    hz: [Memo<u64, f64>; OSCS],
    band: [Memo<(u64, u64), Band>; OSCS],
}

/// An oscillator's unison controls in their units.
pub(in crate::wavetable) fn unison(panel: &[f32; PARAM_COUNT], knob: &dyn Fn(usize) -> f32, o: usize) -> Unison {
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
pub(in crate::wavetable) fn tuning(panel: &[f32; PARAM_COUNT], knob: &dyn Fn(usize) -> f32, o: usize) -> f64 {
    let octave = selector(panel[osc_param(o, osc::OCT)], OCTAVES) as f64 - 3.0;
    let semi = selector(panel[osc_param(o, osc::SEMI)], SEMITONES) as f64 - 12.0;
    12.0 * octave + semi + fine_cents(knob(osc_param(o, osc::FINE))) / 100.0
}

/// The oscillators' tick, the note moving them by `moves`. Returns
/// oscillator A's pitch in hertz, which the sub and the noise follow.
pub(super) fn tick(
    oscs: &mut [Osc; OSCS],
    sound: &mut Sound,
    memos: &mut OscMemos,
    ctx: &Context<'_>,
    knob: &dyn Fn(usize) -> f32,
    Moves { pitch, spread }: Moves,
    Step { samples, snap }: Step,
) -> f64 {
    let panel = ctx.panel;
    let hz: [f64; OSCS] = std::array::from_fn(|o| {
        let semitones = pitch + tuning(panel, knob, o);
        memos.hz[o].get(semitones.to_bits(), || note_hz(semitones))
    });
    let warps: [Warp; OSCS] = std::array::from_fn(|o| warp_of(panel, o));
    let heard: [bool; OSCS] = std::array::from_fn(|o| on(panel[osc_param(o, osc::ON)]));
    for o in 0..OSCS {
        let other = OSCS - 1 - o;
        let s = &mut sound.oscs[o];
        // The warp's type, the stack's size and the oversampling cannot be
        // crossfaded: changed under a note, the oscillator dips out, the
        // change lands while it is silent, and it comes back.
        let mut settings = unison(panel, knob, o);
        let hq = Hq::ALL[selector(panel[osc_param(o, osc::HQ)], HQ_MODES)];
        let wanted = (warps[o], settings.count, hq.oversampled(warps[o]));
        let settled = s.switch.settle(wanted, &s.presence, snap);
        let (warp, count, oversampled) = settled.key;
        settings.count = count;
        if settled.landed {
            oscs[o].clear_halfband();
        }
        // Switched in or out under a note, it fades.
        s.presence.set(if heard[o] && settled.heard { 1.0 } else { 0.0 }, snap);
        s.presence.tick(samples);
        // An oscillator the other one's warp reads runs, heard or not —
        // while the other one is heard to need it. One that does not run
        // costs its tick nothing, and lands everything at once on the tick
        // it runs again rather than sliding from where it stopped.
        let ran = s.runs;
        s.runs = s.presence.present() || (heard[other] && warps[other].uses_other());
        if !s.runs {
            continue;
        }
        let snap = snap || !ran;
        s.warp = warp;
        s.road.set(route(panel[osc_param(o, osc::ROUTE)]), samples, snap);
        let amount = knob(osc_param(o, osc::WARP_AMOUNT));
        // Every warp stretches the spectrum further the more of it there
        // is, so the band is chosen for the more of where the amount starts
        // this tick and where it ends.
        let widest_amount = if snap { amount } else { amount.max(s.warp_amount.value) };
        aim(&mut s.warp_amount, amount, samples, snap);

        if settings != s.stack.settings {
            s.stack = Stack::new(settings);
        }
        let rate = if oversampled { 2.0 * ctx.sample_rate } else { ctx.sample_rate };
        let base = step_for(hz[o], rate);
        // A stack that has grown or shrunk, or changed its rate, lands its
        // steps at once rather than sliding from the wrong ones.
        let snap_steps = snap || s.stack.count != oscs[o].count() || oversampled != s.oversampled;
        s.oversampled = oversampled;
        oscs[o].aim(&s.stack, base, samples, snap_steps);

        // The band for the sharpest the stack runs this tick, stretched by
        // as much as the warp ever reads the table faster. Oversampled or
        // not, the table is read under the same limit: the halfband only
        // takes away what the warp makes past it.
        let fastest = (oscs[o].widest_step(&s.stack) * CYCLE).max(base * s.stack.widest) / CYCLE * rate;
        s.reach = ctx.limit / fastest.max(1.0e-9);
        let sharpest = fastest * Shaping::new(warp, f64::from(widest_amount), s.reach).stretch(hz[o], hz[other]);
        let band = memos.band[o].get((sharpest.to_bits(), ctx.limit.to_bits()), || Band::for_pitch(sharpest, ctx.limit));
        s.lanes = Lanes::new(ctx.tables[o], band);
        // A table swapped under the note fades out across its ticks; a
        // note begun since hears only the new one.
        if let Some((old, share)) = ctx.before[o] {
            s.old_lanes = Lanes::new(old, band);
            aim(&mut s.old_share, if snap { 0.0 } else { share }, samples, snap);
        }
        aim(&mut s.position, knob(osc_param(o, osc::POS)), samples, snap);
        aim(&mut s.spread_scale, spread[o].scale, samples, snap);
        aim(&mut s.spread_shift, spread[o].shift, samples, snap);
        aim(&mut s.level, level_gain(knob(osc_param(o, osc::LEVEL))) as f32, samples, snap);
    }
    hz[0]
}
