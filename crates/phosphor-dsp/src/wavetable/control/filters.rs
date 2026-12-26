//! The filters' share of a tick: each one's type, its corner with the keys
//! tracked, the numbers it slides toward, and how the two are joined.

use super::{aim, Step};
use crate::level::db_to_gain;
use crate::memo::Memo;
use crate::wavetable::curves::{bipolar, cutoff_hz, drive_db};
use crate::wavetable::filter::{self, Filter, Settings, Targets};
use crate::wavetable::panel::{filt, filter_mode, filter_param, kind_of, on, FILTERS, P_FILTER_BALANCE};
use crate::wavetable::route::Mode;
use crate::wavetable::sound::Sound;
use crate::wavetable::Context;

/// A corner, from its knob, the keys' tracking, the note and the rate the
/// filter runs at: in hertz and prewarped.
type Corner = Memo<(u32, u32, u64, bool), (f64, f64)>;

/// What a filter slides toward, and the formant's band levels, from its
/// type, corner, resonance and rate.
type Aims = Memo<(usize, u64, u64, bool), (Targets, [f64; 3])>;

/// The filters' remembered answers: each one's corner, its drive's gain,
/// its dampings, and what it slides toward.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::wavetable) struct FilterMemos {
    corner: [Corner; FILTERS],
    drive: [Memo<u32, Option<f64>>; FILTERS],
    damping: [Memo<(u64, usize), (f64, f64)>; FILTERS],
    targets: [Aims; FILTERS],
}

/// The filters' tick, `from_centre` the note's distance from middle C in
/// semitones, which key tracking moves each corner by. `memory` is the
/// voice's filters, cleared when one is switched on under a note.
pub(super) fn tick(
    sound: &mut Sound,
    memos: &mut FilterMemos,
    memory: &mut [Filter; FILTERS],
    ctx: &Context<'_>,
    knob: &dyn Fn(usize) -> f32,
    from_centre: f64,
    Step { samples, snap }: Step,
) {
    let panel = ctx.panel;
    let sr = ctx.sample_rate;
    for (n, filter) in memory.iter_mut().enumerate() {
        let f = |field: usize| filter_param(n, field);
        let resonance = f64::from(knob(f(filt::RES)));
        // The rate follows the panel's drive, not the matrix's push on it,
        // so a modulated drive never changes the rate under a note.
        let panel_drive = (panel[f(filt::DRIVE)] > 0.0).then_some(1.0);
        let wanted_kind = kind_of(panel, n);
        let wanted = (wanted_kind, Settings::folds(wanted_kind, panel_drive));
        // Switched under a sounding note, a filter crossfades between what
        // goes in and what comes out — in from nothing, its memory cleared,
        // or out, still in the road while it fades. One out of the road
        // costs its tick nothing, and lands its numbers at once on the tick
        // it comes back. A new type, or the drive leaving nothing and
        // doubling the rate, crosses out and back the same way, landing
        // while the filter is out, its memory cleared.
        let s = &mut sound.filters[n];
        let was_present = s.presence.present();
        let settled = s.switch.settle(wanted, &s.presence, snap);
        let (kind, oversampled) = settled.key;
        s.presence.set(if on(panel[f(filt::ON)]) && settled.heard { 1.0 } else { 0.0 }, snap);
        s.presence.tick(samples);
        if !s.presence.present() {
            continue;
        }
        if !was_present || settled.landed {
            filter.start(kind, resonance);
        }
        let snap = snap || !was_present || settled.landed;
        let drive_knob = knob(f(filt::DRIVE));
        let drive = memos.drive[n].get(drive_knob.to_bits(), || (drive_knob > 0.0).then(|| db_to_gain(drive_db(drive_knob))));
        let rate = if oversampled { 2.0 * sr } else { sr };
        let (cut, key) = (knob(f(filt::CUTOFF)), knob(f(filt::KEY)));
        let (hz, g) = memos.corner[n].get((cut.to_bits(), key.to_bits(), from_centre.to_bits(), oversampled), || {
            let tracked = cutoff_hz(cut) * (from_centre / 12.0 * f64::from(key)).exp2();
            (tracked, filter::prewarped(tracked, rate))
        });
        let mut settings = Settings {
            kind,
            hz,
            g,
            resonance,
            drive,
            mix: f64::from(knob(f(filt::MIX))),
            pan: bipolar(knob(f(filt::PAN))),
            gains: [0.0; 3],
            oversampled,
            dc_pole: ctx.dc_pole,
        };
        let damping = memos.damping[n].get((resonance.to_bits(), kind as usize), || settings.damping());
        let key = (kind as usize, hz.to_bits(), resonance.to_bits(), oversampled);
        let (targets, gains) = memos.targets[n].get(key, || (settings.targets(rate, damping), Settings::formant_gains(kind, hz)));
        settings.gains = gains;
        let s = &mut sound.filters[n];
        s.settings = settings;
        s.slide.aim(&targets, samples, snap);
    }
    // Likewise the balance, which only leans with the filters side by side.
    sound.mode = filter_mode(panel);
    aim(&mut sound.balance, knob(P_FILTER_BALANCE), samples, snap || sound.mode == Mode::Serial);
}
