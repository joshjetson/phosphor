//! Every factory preset, held to what a player hears — and to what the
//! owner has heard go wrong on other instruments: no offset at the output,
//! no step where a note starts or ends, no pitched tone the note does not
//! have at any moment of it, no chord into the saturator, and no two
//! presets that sound alike. New presets join the bank and these tests at
//! once.

use phosphor_plugin::{MidiEvent, Plugin};

use super::{frames, off, on, render, steepest, synth, SR};
use crate::level::SATURATION_KNEE;
use crate::switch::selector;
use crate::testkit::{alias_db, dc_db, peak, rms};
use crate::wavetable::bank::{patch, patch_knob, PATCH_COUNT, PATCH_NAMES};
use crate::wavetable::control::oscs::{tuning, unison};
use crate::wavetable::curves::note_hz;
use crate::wavetable::matrix::{destination, Plan, Source, Spread, SOURCE_COUNT};
use crate::wavetable::panel::{
    env, env_param, on as switched_on, osc, osc_param, osc_of, slot, slot_param, switch, ENVS, OSCS, PARAM_COUNT,
    P_NOISE_ON, P_PATCH, P_SUB_OCT, P_SUB_ON, SLOTS, SUB_OCTAVES,
};
use crate::wavetable::unison::Stack;
use crate::wavetable::WavetableSynth;

/// The notes the moments are held on: C3, and C6, where a drive or a
/// ladder folds most.
const NOTES: [u8; 2] = [48, 84];

/// The window the meter reads: 2¹⁵ samples, once the note has settled.
const WINDOW: usize = 1 << 15;

/// A synth on preset `index`, then every control of `panel` that differs
/// from the preset set on top — the preset itself when `panel` is it.
fn on_preset(index: usize, panel: &[f32; PARAM_COUNT]) -> WavetableSynth {
    let mut s = synth(&[(P_PATCH, patch_knob(index))]);
    let preset = patch(index);
    for (i, (&want, &was)) in panel.iter().zip(&preset).enumerate() {
        if i != P_PATCH && want != was {
            s.set_parameter(i, want);
        }
    }
    s.deliver_factory_tables();
    s
}

/// Preset `index` held still for the alias meter: its noise off, which is
/// no pitched tone; every route onto an oscillator's tuning at nothing, so
/// a vibrato leaves the harmonics where the meter looks for them; and each
/// unison stack gathered to one voice — a ladder or a drive mixes detuned
/// voices into tones that are no voice's harmonics, which is distortion
/// doing its work and not aliasing, and would pass for it.
fn held_still(index: usize) -> [f32; PARAM_COUNT] {
    let mut panel = patch(index);
    panel[P_NOISE_ON] = switch(false);
    for o in 0..OSCS {
        panel[osc_param(o, osc::UNISON)] = 0.0;
    }
    for s in 0..SLOTS {
        let dest = destination(panel[slot_param(s, slot::DEST)]);
        if matches!(dest.and_then(osc_of), Some((_, osc::FINE | osc::OCT | osc::SEMI))) {
            panel[slot_param(s, slot::AMOUNT)] = 0.5;
        }
    }
    panel
}

/// Preset `index` frozen at one moment of a note: its matrix applied once,
/// each envelope at its level in `envs`, the LFO at `lfo`, the velocity at
/// 100 and the key `note` — then its routes taken away and the amplifier
/// held open, so that moment's timbre plays as a steady tone the meters
/// can read. Held still as [`held_still`] holds it.
fn frozen(index: usize, envs: [f32; ENVS], lfo: f32, note: u8) -> [f32; PARAM_COUNT] {
    let mut panel = held_still(index);
    let mut sources = [0.0f32; SOURCE_COUNT];
    for (e, &level) in envs.iter().enumerate() {
        sources[Source::Env1 as usize + e] = level;
    }
    sources[Source::Lfo1 as usize] = lfo;
    sources[Source::Velocity as usize] = 100.0 / 127.0;
    sources[Source::Note as usize] = (f32::from(note) - 60.0) / 120.0;
    sources[Source::Random as usize] = 0.5;
    let mut offsets = [0.0f32; PARAM_COUNT];
    // Unison spread is held still with everything else: the voices stay on
    // the position.
    Plan::read(&panel).apply(&sources, &mut offsets, &mut [Spread::default(); OSCS]);
    for (knob, offset) in panel.iter_mut().zip(offsets) {
        *knob = (*knob + offset).clamp(0.0, 1.0);
    }
    for s in 0..SLOTS {
        panel[slot_param(s, slot::ON)] = switch(false);
    }
    // The amplifier open at once and held: no swell inside the window.
    for field in [env::DELAY, env::ATTACK, env::HOLD] {
        panel[env_param(0, field)] = 0.0;
    }
    panel[env_param(0, env::SUSTAIN)] = 1.0;
    panel
}

/// The moments of a note a preset's timbre passes through: its envelopes
/// at their peak, at their sustain, and run down to nothing — where a
/// pluck's filter or table ends, which may be another sound again — the
/// LFO at either end.
fn moments(index: usize) -> Vec<([f32; ENVS], f32)> {
    let preset = patch(index);
    let sustain: [f32; ENVS] = std::array::from_fn(|e| preset[env_param(e, env::SUSTAIN)]);
    [[1.0; ENVS], sustain, [0.0; ENVS]].into_iter().flat_map(|envs| [(envs, 1.0), (envs, -1.0)]).collect()
}

/// Every fundamental a held `note` on `panel` sounds: each unison voice of
/// each oscillator that is on, and the sub.
fn fundamentals(panel: &[f32; PARAM_COUNT], note: u8) -> Vec<f64> {
    let knob = |i: usize| panel[i];
    let mut hz = Vec::new();
    for o in (0..OSCS).filter(|&o| switched_on(panel[osc_param(o, osc::ON)])) {
        let pitch = note_hz(f64::from(note) + tuning(panel, &knob, o));
        let stack = Stack::new(unison(panel, &knob, o));
        hz.extend(stack.ratios[..stack.count].iter().map(|r| pitch * r));
    }
    if switched_on(panel[P_SUB_ON]) {
        let a = note_hz(f64::from(note) + tuning(panel, &knob, 0));
        hz.push(a / f64::from(2u32 << selector(panel[P_SUB_OCT], SUB_OCTAVES)));
    }
    hz
}

/// What a frozen moment measures, held: its aliasing and its offset, each
/// in dB under the moment itself, and its level in dBFS.
struct Moment {
    alias: f64,
    dc: f64,
    level: f64,
}

fn measure(index: usize, panel: &[f32; PARAM_COUNT], note: u8) -> Moment {
    let (left, _) = render(&mut on_preset(index, panel), &[(0, on(note, 100, 0))], frames(0.5) + WINDOW);
    let window = &left[frames(0.5)..];
    let level = 20.0 * rms(window).max(1.0e-12).log10();
    Moment { alias: alias_db(window, &fundamentals(panel, note), SR, 18_000.0), dc: dc_db(window), level }
}

/// Every moment of preset `index` on every note, measured.
fn every_moment(index: usize) -> Vec<(u8, Moment)> {
    NOTES
        .iter()
        .flat_map(|&note| moments(index).into_iter().map(move |(envs, lfo)| (note, measure(index, &frozen(index, envs, lfo, note), note))))
        .collect()
}

/// Whether a preset makes a pitch at all: an oscillator or the sub heard.
fn pitched(index: usize) -> bool {
    let p = patch(index);
    (0..OSCS).any(|o| switched_on(p[osc_param(o, osc::ON)])) || switched_on(p[P_SUB_ON])
}

/// No moment of any preset sounds a tone its note does not have: the
/// aliasing at every moment the timbre passes through, on C3 and C6, is at
/// least 90 dB under the preset's loudest moment on that note. Measured:
/// the worst is Growl on C6 with its filter opened, -101 dB, its drive
/// running at twice the rate. A preset of noise alone has no pitch to
/// alias, and is said to be one.
#[test]
fn no_preset_sounds_a_tone_it_does_not_have() {
    for (index, name) in PATCH_NAMES.iter().enumerate() {
        if !pitched(index) {
            assert!(switched_on(patch(index)[P_NOISE_ON]), "{name} makes no sound at all");
            continue;
        }
        let measured = every_moment(index);
        for &note in &NOTES {
            let on_note = || measured.iter().filter(|(n, _)| *n == note).map(|(_, m)| m);
            let loudest = on_note().map(|m| m.level).fold(f64::MIN, f64::max);
            for m in on_note() {
                let under = m.alias + m.level - loudest;
                assert!(under < -90.0, "{name} on note {note}: aliasing {under:.1} dB under its loudest");
            }
        }
    }
}

/// No preset holds an offset at any moment it passes through: the DC at
/// every moment, held, is at least 100 dB under the preset's loudest.
/// Measured: the worst is -164 dB, a ladder now coupled out through the DC
/// blocker (it was -42 before it was).
#[test]
fn no_preset_holds_an_offset() {
    for (index, name) in PATCH_NAMES.iter().enumerate().filter(|&(i, _)| pitched(i)) {
        let measured = every_moment(index);
        let loudest = measured.iter().map(|(_, m)| m.level).fold(f64::MIN, f64::max);
        for (note, m) in &measured {
            let under = m.dc + m.level - loudest;
            assert!(under < -100.0, "{name} on note {note}: an offset {under:.1} dB under its loudest");
        }
    }
}


/// No preset steps where a note starts or ends: a chord's first samples are
/// a small share of its peak (an attack starts from nothing), its last
/// sound before silence fades to nearly nothing, and one note let go moves
/// no faster than it did held. Measured: the first four samples at most
/// 0.046 of the peak (Reso Pluck), the last millisecond 0.009 (Dark Pad),
/// the letting go at most 1.6 times as steep (Wobble, whose LFO is opening
/// its filter as it goes).
#[test]
fn no_preset_steps_where_a_note_starts_or_ends() {
    for (index, name) in PATCH_NAMES.iter().enumerate() {
        let preset = patch(index);
        let chord: Vec<(usize, MidiEvent)> =
            [48u8, 52, 55].iter().flat_map(|&n| [(0, on(n, 100, 0)), (frames(1.0), off(n, 0))]).collect();
        let (left, _) = render(&mut on_preset(index, &preset), &chord, frames(5.0));
        let loud = peak(&left);
        assert!(peak(&left[..4]) < 0.1 * loud, "{name} starts with a step");
        let last = left.iter().rposition(|x| x.abs() > 1.0e-6).expect("it sounded");
        assert!(last < left.len() - 1, "{name} is still sounding four seconds after it was let go");
        assert!(peak(&left[last.saturating_sub(frames(0.001))..=last]) < 0.02 * loud, "{name} stops with a step");
        let one = [(0, on(48, 100, 0)), (frames(1.0), off(48, 0))];
        let (single, _) = render(&mut on_preset(index, &preset), &one, frames(1.5));
        let (held, letting_go) = (steepest(&single[frames(0.98)..frames(1.0)]), steepest(&single[frames(1.0)..frames(1.002)]));
        assert!(letting_go <= 2.0 * held, "{name} steps as it is let go: {letting_go} against {held}");
    }
}

/// No preset drives a chord into the saturator: four notes at full
/// velocity, at the default volume, peak under its knee. Measured: the
/// loudest is Hollow Pad at 0.20, against a knee of 0.75.
#[test]
fn no_chord_reaches_the_saturator() {
    for (index, name) in PATCH_NAMES.iter().enumerate() {
        let chord: Vec<(usize, MidiEvent)> = [48u8, 52, 55, 59].iter().map(|&n| (0, on(n, 127, 0))).collect();
        let (left, right) = render(&mut on_preset(index, &patch(index)), &chord, frames(2.0));
        let top = peak(&left).max(peak(&right));
        assert!(top < f64::from(SATURATION_KNEE), "{name} peaks at {top:.3}");
    }
}

/// Bands a timbre is measured in: 24 a third of an octave apart, from
/// 60 Hz up.
const BANDS: usize = 24;

/// How a preset sounds, as numbers two presets can be told apart by: a
/// chord on it, cut into four quarters of half a second, each quarter's
/// spectrum summed into third-octave bands, in decibels under the chord's
/// loudest band — its timbre and how it moves, its level aside.
fn timbre(index: usize) -> Vec<f64> {
    use rustfft::num_complex::Complex;
    const LEN: usize = 4096;
    let chord: Vec<(usize, MidiEvent)> = [48u8, 55, 64].iter().map(|&n| (0, on(n, 100, 0))).collect();
    let (left, _) = render(&mut on_preset(index, &patch(index)), &chord, frames(0.5));
    let fft = rustfft::FftPlanner::new().plan_fft_forward(LEN);
    let quarter = left.len() / 4;
    let mut bands: Vec<f64> = (0..4)
        .flat_map(|q| {
            let mut buffer: Vec<Complex<f64>> = left[q * quarter..q * quarter + LEN].iter().map(|&x| Complex::new(f64::from(x), 0.0)).collect();
            fft.process(&mut buffer);
            let mut energy = [0.0f64; BANDS];
            for (bin, value) in buffer.iter().enumerate().take(LEN / 2).skip(1) {
                let hz = bin as f64 * SR / LEN as f64;
                let band = (3.0 * (hz / 60.0).log2()).floor();
                if (0.0..BANDS as f64).contains(&band) {
                    energy[band as usize] += value.norm_sqr();
                }
            }
            energy
        })
        .map(|e| 10.0 * e.max(1.0e-20).log10())
        .collect();
    let top = bands.iter().copied().fold(f64::MIN, f64::max);
    // Each band within 60 dB of the loudest: what lies under that is
    // nothing the ear tells apart.
    bands.iter_mut().for_each(|b| *b = (*b - top).max(-60.0));
    bands
}

/// How far apart two presets sound: the root mean square of their bands'
/// differences, in decibels.
fn apart(a: &[f64], b: &[f64]) -> f64 {
    (a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f64>() / a.len() as f64).sqrt()
}

/// No two presets sound alike: every pair's timbres — spectrum and motion,
/// level aside — stand at least 1.5 dB apart on average across their bands:
/// the same sound to the ear, not merely different samples, is what this
/// refuses. Measured, the closest pair is Minor Stab and Major Stab at
/// 2.38 dB (one interval a semitone apart), then Digital Keys and Rate Seq
/// at 2.68. (That no two panels are alike is the program banks' own test.)
#[test]
fn every_preset_is_its_own_sound() {
    let timbres: Vec<Vec<f64>> = (0..PATCH_COUNT).map(timbre).collect();
    for a in 0..PATCH_COUNT {
        for b in a + 1..PATCH_COUNT {
            let gap = apart(&timbres[a], &timbres[b]);
            assert!(gap >= 1.5, "{} and {} sound alike: {gap:.2} dB apart", PATCH_NAMES[a], PATCH_NAMES[b]);
        }
    }
}

/// The closest pairs, printed: where the floor above comes from.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_the_closest_presets() {
    let timbres: Vec<Vec<f64>> = (0..PATCH_COUNT).map(timbre).collect();
    let mut pairs: Vec<(f64, usize, usize)> =
        (0..PATCH_COUNT).flat_map(|a| (a + 1..PATCH_COUNT).map(move |b| (a, b))).map(|(a, b)| (apart(&timbres[a], &timbres[b]), a, b)).collect();
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
    for (gap, a, b) in pairs.iter().take(8) {
        println!("{gap:6.2} dB  {} / {}", PATCH_NAMES[*a], PATCH_NAMES[*b]);
    }
}
