//! The sources and the matrix: envelopes on time, LFOs on the song's grid
//! as the track LFOs are, and every routing moving exactly its knob by
//! exactly its amount.

use phosphor_core::modulation::{Division, Lfo as TrackLfo, Shape as TrackShape, Target, When};
use phosphor_core::transport::Transport;

use super::{frames, on, render, synth, SR};
use crate::wavetable::curves::{curve_bend, lfo_hz, lfo_knob};
use crate::wavetable::env::{Envelope, Times};
use crate::wavetable::pictures::shape_of;
use crate::wavetable::lfo::{Mode, Settings, Shape, Song, DIVISIONS};
use crate::wavetable::matrix::{destination, destination_knob, Plan, Source, Spread, SOURCE_COUNT};
use crate::wavetable::panel::{filt, filter_param, is_destination, osc, osc_param, slot, slot_param, OSCS, PARAM_COUNT};
use crate::wavetable::tick::TICK;
use crate::wavetable::bank::patch;

const TIMES: Times = Times {
    delay: 0.01,
    attack: 0.02,
    hold: 0.03,
    decay: 0.1,
    sustain: 0.4,
    release: 0.05,
    attack_bend: 0.0,
    fall_bend: 0.0,
};

/// The envelope at every tick of a held key and of its release, against
/// the shared picture of the same settings — a second, separate account of
/// the same curves — through every stage and at three bends: to a part in
/// a billion bent, and a part in a million straight, the picture's own
/// nearly-straight fall.
#[test]
fn the_envelope_runs_its_closed_form_to_the_tick() {
    let dt = TICK as f64 / SR;
    let gate_ticks = (0.3 / dt) as usize;
    for (attack, fall, within) in [(0.5, 0.5, 2e-6), (0.0, 0.75, 1e-9), (1.0, 0.1, 1e-9)] {
        let t = Times { attack_bend: curve_bend(attack), fall_bend: curve_bend(fall), ..TIMES };
        let shape = shape_of(&t);
        let gate = gate_ticks as f64 * dt;
        let mut env = Envelope::default();
        env.gate_on();
        for tick in 1..=gate_ticks + (t.release / dt) as usize + 2 {
            if tick == gate_ticks + 1 {
                env.gate_off();
            }
            let now = tick as f64 * dt;
            let level = env.advance(&t, TICK, SR);
            let want = shape.level(gate, now);
            assert!((level - want).abs() < within, "bends {attack}/{fall} at {now:.4}s: {level} against {want}");
        }
        assert!(env.is_idle(), "the release did not finish");
    }
}

/// Released, the level falls along its curve to nothing in the release's
/// time from wherever it was, and a new key climbs from there, never from
/// zero.
#[test]
fn a_release_falls_on_time_and_a_retrigger_climbs_from_where_it_is() {
    let mut env = Envelope::default();
    env.gate_on();
    env.advance(&TIMES, (0.2 * SR) as usize, SR);
    assert!((env.level() - TIMES.sustain).abs() < 1e-12, "not at sustain: {}", env.level());
    env.gate_off();
    // To the sample: one short of the release's time still sounds, the
    // release's time is silence.
    let release = (TIMES.release * SR) as usize;
    assert!(env.advance(&TIMES, release - 1, SR) > 0.0, "silent before the release's time");
    assert_eq!(env.advance(&TIMES, 1, SR), 0.0);
    assert!(env.is_idle());
    // Retriggered half way down a release: the delay holds the level, and
    // the attack climbs from it.
    env.gate_on();
    env.advance(&TIMES, (0.2 * SR) as usize, SR);
    env.gate_off();
    env.advance(&TIMES, release / 2, SR);
    let caught = env.level();
    env.gate_on();
    assert_eq!(env.advance(&TIMES, TICK, SR), caught);
}

/// The synced rates are the track LFO's own, label for label and length
/// for length.
#[test]
fn the_divisions_are_the_track_lfos() {
    for (label, beats) in DIVISIONS {
        let division = Division::from_label(label).unwrap_or_else(|| panic!("the track LFO has no {label}"));
        let quarters = division.ticks() as f64 / Transport::PPQ as f64;
        assert!((quarters - beats).abs() < 1e-12, "{label}: {beats} against the track's {quarters}");
    }
}

/// A free LFO is where the track LFO would be, the same settings at the
/// same moment of the song: synced or in hertz, playing or stopped.
#[test]
fn a_free_lfo_keeps_the_track_lfos_contract() {
    for (synced, division) in [(true, 8usize), (true, 13), (false, 0)] {
        // The track LFO keeps its rate in single precision; ours is read
        // from a knob, so both are given the same one.
        let hz = f64::from(lfo_hz(lfo_knob(3.7)) as f32);
        let ours = Settings {
            shape: Shape::Sine,
            mode: Mode::Free,
            hz,
            synced: synced.then_some(DIVISIONS[division].1),
            phase: 0.25,
            rise: 0.0,
            smooth: 0.0,
        };
        let mut track = TrackLfo::new(Target::Pan, 7);
        track.shape = TrackShape::Sine;
        track.sync = synced;
        track.division = Division::from_label(DIVISIONS[division].0).unwrap();
        track.hz = ours.hz as f32;
        track.phase = 90;
        for (playing, beats, seconds, bpm) in [(true, 13.375, 6.6875, 120.0), (false, 0.0, 41.3, 97.0), (true, 2.0, 1.2371, 97.0)] {
            let song = Song { playing, bpm, beats, seconds };
            let when = if playing {
                When::Song { tick: beats * Transport::PPQ as f64, seconds }
            } else {
                When::Free { seconds, bpm }
            };
            let (a, b) = (ours.free_cycles(song), track.cycles(when));
            assert!((a - b).abs() < 1e-6, "synced {synced}, playing {playing}: {a} cycles against the track's {b}");
        }
    }
}

/// A free LFO's cycle starts exactly on the beat, at 120 and at 97 BPM:
/// the saw that rises across a quarter note is at its bottom on every one.
#[test]
fn a_synced_lfo_lands_on_the_beat() {
    let quarter = 8;
    let s = Settings { shape: Shape::SawUp, mode: Mode::Free, hz: 1.0, synced: Some(DIVISIONS[quarter].1), phase: 0.0, rise: 0.0, smooth: 0.0 };
    for bpm in [120.0, 97.0] {
        for beat in [0.0, 1.0, 7.0, 31.0] {
            let at = s.free_cycles(Song { playing: true, bpm, beats: beat, seconds: beat * 60.0 / bpm });
            assert!((at - at.round()).abs() < 1e-12, "beat {beat} at {bpm}: {at} cycles");
            assert_eq!(s.shape.level(at.rem_euclid(1.0), at.floor() as i64, 0, &Default::default()), -1.0);
        }
    }
}

// ── The matrix ──

/// A panel with routings `(source, destination, amount −1..1, bipolar)`.
fn routed(routes: &[(Source, usize, f32, bool)]) -> [f32; PARAM_COUNT] {
    let mut panel = patch(0);
    for (s, &(source, dest, amount, bipolar)) in routes.iter().enumerate() {
        panel[slot_param(s, slot::SOURCE)] = crate::switch::knob_for(source as usize, SOURCE_COUNT);
        panel[slot_param(s, slot::DEST)] = destination_knob(dest);
        panel[slot_param(s, slot::AMOUNT)] = 0.5 + 0.5 * amount;
        panel[slot_param(s, slot::POLARITY)] = crate::switch::knob_for(usize::from(bipolar), 2);
    }
    panel
}

/// `plan`'s offsets for `sources` into `offsets`, the unison spread it
/// works out set aside.
fn apply(plan: &Plan, sources: &[f32; SOURCE_COUNT], offsets: &mut [f32; PARAM_COUNT]) {
    plan.apply(sources, offsets, &mut [Spread::default(); OSCS]);
}

/// Each routing moves its knob by its amount times its source, the source
/// turned to the slot's polarity: a unipolar source made bipolar swings
/// either side, a bipolar one made unipolar only up.
#[test]
fn a_routing_moves_its_knob_by_its_amount() {
    let cut = filter_param(0, filt::CUTOFF);
    let pos = osc_param(0, osc::POS);
    let mut sources = [0.0f32; SOURCE_COUNT];
    sources[Source::Velocity as usize] = 0.8;
    sources[Source::Lfo1 as usize] = -0.5;
    let mut offsets = [0.0f32; PARAM_COUNT];
    let check = |routes: &[(Source, usize, f32, bool)], dest: usize, want: f32| {
        let mut offsets = [0.0f32; PARAM_COUNT];
        apply(&Plan::read(&routed(routes)), &sources, &mut offsets);
        assert!((offsets[dest] - want).abs() < 1e-6, "{routes:?}: {} against {want}", offsets[dest]);
    };
    check(&[(Source::Velocity, cut, 0.5, false)], cut, 0.4);
    check(&[(Source::Velocity, cut, 0.5, true)], cut, 0.5 * (2.0 * 0.8 - 1.0));
    check(&[(Source::Lfo1, pos, -0.4, true)], pos, 0.2);
    check(&[(Source::Lfo1, pos, 1.0, false)], pos, 0.25);
    // Two routings on one knob add.
    check(&[(Source::Velocity, cut, 0.5, false), (Source::Lfo1, cut, 0.2, true)], cut, 0.4 - 0.1);
    // A routing touches its own knob and no other.
    apply(&Plan::read(&routed(&[(Source::Velocity, cut, 0.5, false)])), &sources, &mut offsets);
    assert!(offsets.iter().enumerate().all(|(i, &v)| i == cut || v == 0.0));
}

/// The second source scales the routing: at full via amount the routing is
/// the via source's share of itself, at none it is untouched.
#[test]
fn a_via_source_scales_its_routing() {
    let cut = filter_param(0, filt::CUTOFF);
    let mut panel = routed(&[(Source::Velocity, cut, 1.0, false)]);
    panel[slot_param(0, slot::VIA)] = crate::switch::knob_for(Source::Wheel as usize, SOURCE_COUNT);
    let mut sources = [0.0f32; SOURCE_COUNT];
    sources[Source::Velocity as usize] = 1.0;
    sources[Source::Wheel as usize] = 0.25;
    for (amount, want) in [(0.0, 1.0), (1.0, 0.25), (0.5, 0.625)] {
        panel[slot_param(0, slot::VIA_AMOUNT)] = amount;
        let mut offsets = [0.0f32; PARAM_COUNT];
        apply(&Plan::read(&panel), &sources, &mut offsets);
        assert!((offsets[cut] - want).abs() < 1e-6, "via amount {amount}: {}", offsets[cut]);
    }
}

/// A destination is any knob and never a switch: the selector's every
/// position names a knob or none, and a switch's position reads as none.
#[test]
fn a_destination_is_a_knob() {
    for index in 0..PARAM_COUNT {
        let named = destination(destination_knob(index));
        assert_eq!(named, is_destination(index).then_some(index), "control {index}");
    }
    assert_eq!(destination(0.0), None);
}

/// A slot muted, or with nothing to listen to, moves nothing; all thirty-
/// two live at once each move their own knob.
#[test]
fn the_plan_holds_only_live_routings() {
    let cut = filter_param(0, filt::CUTOFF);
    let mut panel = routed(&[(Source::Velocity, cut, 0.5, false)]);
    panel[slot_param(0, slot::ON)] = 0.0;
    let mut offsets = [0.0f32; PARAM_COUNT];
    let mut sources = [1.0f32; SOURCE_COUNT];
    apply(&Plan::read(&panel), &sources, &mut offsets);
    assert_eq!(offsets[cut], 0.0, "a muted slot moved its knob");
    let knobs: Vec<usize> = (0..PARAM_COUNT).filter(|&i| is_destination(i)).take(32).collect();
    let routes: Vec<(Source, usize, f32, bool)> = knobs.iter().map(|&k| (Source::Random, k, 0.5, false)).collect();
    sources[Source::Random as usize] = 0.5;
    let plan = Plan::read(&routed(&routes));
    apply(&plan, &sources, &mut offsets);
    for &k in &knobs {
        assert!(plan.moves(k));
        assert!((offsets[k] - 0.25).abs() < 1e-6, "control {k}: {}", offsets[k]);
    }
}

/// Played: an LFO routed onto the position moves the sound, and taking the
/// routing away leaves nothing of its last push behind.
#[test]
fn a_routing_taken_away_lets_go_of_its_knob() {
    let pos = osc_param(0, osc::POS);
    let amount = slot_param(0, slot::AMOUNT);
    let panel = routed(&[(Source::Lfo1, pos, 0.6, true)]);
    let mut moving = synth(&panel.iter().copied().enumerate().collect::<Vec<_>>());
    let mut still = synth(&[]);
    let (a, _) = render(&mut moving, &[(0, on(60, 100, 0))], frames(0.6));
    let (b, _) = render(&mut still, &[(0, on(60, 100, 0))], frames(0.6));
    assert_ne!(a, b, "the LFO moved nothing");
    // Off: from the next tick on, the sound is the panel's own.
    use phosphor_plugin::Plugin;
    moving.set_parameter(amount, 0.5);
    assert!(moving.voices.iter().all(|v| v.offsets.iter().all(|&o| o == 0.0)), "a voice kept a push");
}
