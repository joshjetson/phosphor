//! The audio path: nothing allocated, no table built, and a table swapped
//! under a sounding note faded in rather than clicked.

use phosphor_plugin::{MidiEvent, Plugin};

use super::{frames, off, on, render, synth, BLOCK};
use crate::switch::knob_for;
use crate::synth::tests::allocations_during;
use crate::wavetable::matrix::{destination_knob, Source, SOURCE_COUNT};
use crate::wavetable::filter::Kind;
use crate::wavetable::panel::{
    filt, filter_param, is_destination, osc, osc_param, slot, slot_param, FILTERS, FILTER_MODES, FILTER_TYPES,
    MAX_POLY, OSCS, PARAM_COUNT, P_FILTER_MODE, P_NOISE_ON, P_POLY, P_SUB_ON, ROUTES, SLOTS, UNISON_MAX, WARPS,
};
use crate::wavetable::table::build::BUILDS;
use crate::wavetable::table::factory;
use crate::wavetable::warp::Warp;
use crate::wavetable::WavetableSynth;

/// The heaviest panel there is: sixteen voices, both oscillators at
/// sixteen unison, each warped and oversampled and A reading B; the sub and
/// noise on; a formant filter beside a comb; every slot of the matrix live
/// on a knob of its own.
fn heaviest() -> WavetableSynth {
    let mut panel = vec![
        (P_POLY, knob_for(MAX_POLY - 1, MAX_POLY)),
        (P_SUB_ON, 1.0),
        (P_NOISE_ON, 1.0),
        (P_FILTER_MODE, knob_for(1, FILTER_MODES)),
    ];
    for o in 0..OSCS {
        panel.extend([
            (osc_param(o, osc::ON), 1.0),
            (osc_param(o, osc::UNISON), knob_for(UNISON_MAX - 1, UNISON_MAX)),
            (osc_param(o, osc::DETUNE), 0.8),
            (osc_param(o, osc::WARP), knob_for(warp_at(if o == 0 { Warp::Fm } else { Warp::Sync }), WARPS)),
            (osc_param(o, osc::WARP_AMOUNT), 0.6),
            (osc_param(o, osc::ROUTE), knob_for(o + 1, ROUTES)),
        ]);
    }
    for (n, kind) in [Kind::Formant, Kind::CombPlus].into_iter().enumerate() {
        panel.extend([
            (filter_param(n, filt::ON), 1.0),
            (filter_param(n, filt::TYPE), knob_for(Kind::ALL.iter().position(|&k| k == kind).unwrap(), FILTER_TYPES)),
            (filter_param(n, filt::RES), 0.9),
            (filter_param(n, filt::DRIVE), 0.5),
        ]);
    }
    let knobs: Vec<usize> = (0..PARAM_COUNT).filter(|&i| is_destination(i)).collect();
    for s in 0..SLOTS {
        let source = 1 + s % (SOURCE_COUNT - 1);
        panel.push((slot_param(s, slot::SOURCE), knob_for(source, SOURCE_COUNT)));
        panel.push((slot_param(s, slot::DEST), destination_knob(knobs[s * 3 % knobs.len()])));
        panel.push((slot_param(s, slot::AMOUNT), 0.6));
        panel.push((slot_param(s, slot::VIA), knob_for(Source::Wheel as usize, SOURCE_COUNT)));
        panel.push((slot_param(s, slot::VIA_AMOUNT), 0.5));
    }
    synth(&panel)
}

fn warp_at(warp: Warp) -> usize {
    Warp::ALL.iter().position(|&w| w == warp).unwrap()
}

/// Playing the heaviest panel — sixteen notes struck and let go, the bend,
/// the wheel, pressure, the pedal, every knob turned, every warp and every
/// filter type stepped through, a table swapped under the notes — touches
/// the allocator not once, and builds no table.
#[test]
fn the_audio_path_does_not_allocate() {
    let mut s = heaviest();
    let other = factory::table(1);
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let notes: Vec<MidiEvent> = (0..16).map(|i| on(40 + i * 3, 100, u32::from(i) * 5)).collect();
    let builds = BUILDS.with(std::cell::Cell::get);
    let allocations = allocations_during(|| {
        let mut outs: [&mut [f32]; 2] = [&mut left, &mut right];
        s.process(&[], &mut outs, &notes);
        for block in 0..40u8 {
            let events = [
                MidiEvent { sample_offset: 3, status: 0xE0, data1: 0, data2: block * 3 },
                MidiEvent { sample_offset: 9, status: 0xB0, data1: 1, data2: block * 2 },
                MidiEvent { sample_offset: 17, status: 0xA0, data1: 43, data2: block },
                MidiEvent { sample_offset: 40, status: 0xB0, data1: 64, data2: if block % 8 < 4 { 127 } else { 0 } },
                off(40 + (block % 16) * 3, 60),
                on(40 + (block % 16) * 3, 90, 61),
            ];
            s.set_parameter(osc_param(0, osc::POS), f32::from(block) / 40.0);
            s.set_parameter(slot_param(usize::from(block % 32), slot::AMOUNT), 0.3);
            let at = usize::from(block);
            s.set_parameter(osc_param(at % OSCS, osc::WARP), knob_for(at % WARPS, WARPS));
            s.set_parameter(filter_param(at % FILTERS, filt::TYPE), knob_for(at % FILTER_TYPES, FILTER_TYPES));
            if block == 20 {
                let _ = s.set_wavetable(0, other.clone());
            }
            let mut outs: [&mut [f32]; 2] = [&mut left, &mut right];
            s.process(&[], &mut outs, &events);
        }
    });
    assert_eq!(allocations, 0, "the audio path allocated {allocations} times");
    assert_eq!(BUILDS.with(std::cell::Cell::get), builds, "a table was built on the audio path");
}

/// The heaviest panel turned every way at once under a held chord — a warp,
/// a filter type, the way the filters join and a source's road changed
/// every block, the combs at full resonance — and every sample is a number
/// inside full scale.
#[test]
fn every_switch_thrown_under_a_chord_breaks_nothing() {
    let mut s = heaviest();
    s.set_parameter(filter_param(1, filt::RES), 1.0);
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let chord: Vec<MidiEvent> = [48u8, 55, 60, 64, 67].iter().map(|&n| on(n, 110, 0)).collect();
    for block in 0..600usize {
        s.set_parameter(osc_param(block % OSCS, osc::WARP), knob_for(block * 5 % WARPS, WARPS));
        s.set_parameter(filter_param(block % FILTERS, filt::TYPE), knob_for(block * 7 % FILTER_TYPES, FILTER_TYPES));
        s.set_parameter(P_FILTER_MODE, knob_for(block / 13 % FILTER_MODES, FILTER_MODES));
        s.set_parameter(osc_param(block % OSCS, osc::ROUTE), knob_for(block / 3 % ROUTES, ROUTES));
        let mut outs: [&mut [f32]; 2] = [&mut left, &mut right];
        s.process(&[], &mut outs, if block == 0 { &chord } else { &[] });
        for x in left.iter().chain(&right) {
            assert!(x.is_finite() && x.abs() <= 1.0, "block {block} put out {x}");
        }
    }
}

/// A table swapped under a held note fades across its ticks: the output
/// never moves further in one sample than either table's own note does.
#[test]
fn table_swap_mid_note_does_not_click() {
    let steepest = |x: &[f32]| x.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0f32, f32::max);
    let held = |table: usize, position: f32| {
        let mut s = synth(&[(osc_param(0, osc::TABLE), knob_for(table, factory::COUNT)), (osc_param(0, osc::POS), position)]);
        let (left, _) = render(&mut s, &[(0, on(60, 100, 0))], frames(0.3));
        steepest(&left[frames(0.1)..])
    };
    // The saw of "Basic Shapes", swapped for the square end of "Saw Square".
    let saw = 2.0 / 3.0;
    let steady = held(0, saw).max(held(2, saw));
    let mut s = synth(&[(osc_param(0, osc::POS), saw)]);
    let (before, _) = render(&mut s, &[(0, on(60, 100, 0))], frames(0.2));
    let _ = s.set_wavetable(0, factory::table(2));
    let (after, _) = render(&mut s, &[], frames(0.1));
    let joined: Vec<f32> = before[frames(0.15)..].iter().chain(&after).copied().collect();
    let swept = steepest(&joined);
    assert!(swept <= steady * 1.5, "the swap stepped {swept} against {steady} held");
}
