//! Every switch thrown under a held note fades: an oscillator, the sub or
//! the noise switched on or off, a filter switched in or out, a source
//! moved to another filter — and the switches no crossfade can carry (a
//! warp's type, a stack's size, oversampling, a filter's type or rate, the
//! sub's shape, the noise's type) dip their part out and back. Judged on sines, whose steepest move is small
//! enough that a switch made in one sample would stand out tens of times
//! over: across the switch the output moves no more than twice as far in a
//! sample as the note held in either state — a fade adds the difference
//! between the two states, spread across it, to the note's own slope.

use phosphor_plugin::Plugin;

use super::{frames, on, render, steepest, synth};
use crate::switch::knob_for;
use crate::testkit::rms;
use crate::wavetable::curves::cutoff_knob;
use crate::wavetable::filter::Kind;
use crate::wavetable::panel::{
    filt, filter_param, osc, osc_param, switch, FILTER_TYPES, OSCS, P_NOISE_ON, P_NOISE_TYPE, P_SUB_ON, P_SUB_ROUTE, P_SUB_SHAPE, ROUTES,
    SUB_SHAPES, UNISON_MAX,
};
use crate::wavetable::route::Route;
use crate::wavetable::sub_noise::NoiseKind;
use crate::wavetable::warp::{Hq, Warp};

/// `extra` on top of both oscillators playing the sine at the front of
/// "Basic Shapes" (B a fifth up), so every source is smooth.
fn on_sines(extra: &[(usize, f32)]) -> Vec<(usize, f32)> {
    let mut panel: Vec<(usize, f32)> = (0..OSCS).map(|o| (osc_param(o, osc::POS), 0.0)).collect();
    panel.push((osc_param(1, osc::SEMI), knob_for(19, crate::wavetable::panel::SEMITONES)));
    panel.extend_from_slice(extra);
    panel
}

/// A held note on `panel`, `change` (index, knob) thrown mid-note: the
/// steepest move across the switch, against the steepest of the note held
/// in either state.
fn across(panel: &[(usize, f32)], change: (usize, f32)) -> (f32, f32) {
    let held = |extra: Option<(usize, f32)>| {
        let mut p = panel.to_vec();
        p.extend(extra);
        let mut s = synth(&p);
        let (left, _) = render(&mut s, &[(0, on(48, 100, 0))], frames(0.4));
        steepest(&left[frames(0.2)..])
    };
    let steady = held(None).max(held(Some(change)));
    let mut s = synth(panel);
    let (before, _) = render(&mut s, &[(0, on(48, 100, 0))], frames(0.3));
    s.set_parameter(change.0, change.1);
    let (after, _) = render(&mut s, &[], frames(0.1));
    let joined: Vec<f32> = before[frames(0.25)..].iter().chain(&after).copied().collect();
    (steepest(&joined), steady)
}

fn assert_smooth(name: &str, panel: &[(usize, f32)], change: (usize, f32)) {
    let (switched, steady) = across(&on_sines(panel), change);
    assert!(switched <= steady * 2.0, "{name}: moved {switched} in a sample against {steady} held");
}

fn lowpass(n: usize, hz: f64) -> [(usize, f32); 3] {
    [
        (filter_param(n, filt::ON), switch(true)),
        (filter_param(n, filt::TYPE), knob_for(Kind::ALL.iter().position(|&k| k == Kind::Lp24).unwrap(), FILTER_TYPES)),
        (filter_param(n, filt::CUTOFF), cutoff_knob(hz)),
    ]
}

fn route(to: Route) -> f32 {
    knob_for(Route::ALL.iter().position(|&r| r == to).unwrap(), ROUTES)
}

#[test]
fn an_oscillator_fades_in_and_out() {
    assert_smooth("A off", &[(osc_param(1, osc::ON), switch(true))], (osc_param(0, osc::ON), switch(false)));
    assert_smooth("B on", &[], (osc_param(1, osc::ON), switch(true)));
}

#[test]
fn the_sub_fades_in_and_out() {
    assert_smooth("sub on", &[], (P_SUB_ON, switch(true)));
    assert_smooth("sub off", &[(P_SUB_ON, switch(true))], (P_SUB_ON, switch(false)));
}

/// Noise alone, switched on from silence under a held note: its first
/// samples are a small share of it, fading in rather than arriving whole.
#[test]
fn the_noise_fades_in() {
    let mut s = synth(&[(osc_param(0, osc::ON), switch(false))]);
    let _ = render(&mut s, &[(0, on(48, 100, 0))], frames(0.2));
    s.set_parameter(P_NOISE_ON, switch(true));
    let (after, _) = render(&mut s, &[], frames(0.3));
    let (first, steady) = (rms(&after[..4]), rms(&after[frames(0.1)..]));
    assert!(first < steady * 0.3, "the noise arrived at {first} against {steady}");
}

#[test]
fn a_filter_crossfades_in_and_out() {
    assert_smooth("filter 1 off", &lowpass(0, 300.0), (filter_param(0, filt::ON), switch(false)));
    let mut open = lowpass(0, 300.0).to_vec();
    open[0] = (filter_param(0, filt::ON), switch(false));
    assert_smooth("filter 1 on", &open, (filter_param(0, filt::ON), switch(true)));
    let second = lowpass(1, 300.0);
    assert_smooth("filter 2 on", &[second[1], second[2]], second[0]);
}

/// A selector's knob at the place of `item` in `all`.
fn place<T: PartialEq>(all: &[T], item: T) -> f32 {
    knob_for(all.iter().position(|x| *x == item).unwrap(), all.len())
}

fn warp(w: Warp) -> (usize, f32) {
    (osc_param(0, osc::WARP), place(&Warp::ALL, w))
}

const AMOUNT: (usize, f32) = (osc_param(0, osc::WARP_AMOUNT), 0.5);

fn hq(h: Hq) -> (usize, f32) {
    (osc_param(0, osc::HQ), place(&Hq::ALL, h))
}

/// The switches no crossfade can carry dip their part out and back: the
/// warp's type ...
#[test]
fn a_warps_type_dips_across() {
    assert_smooth("warp to sync", &[AMOUNT], warp(Warp::Sync));
    assert_smooth("warp sync to mirror", &[AMOUNT, warp(Warp::Sync)], warp(Warp::Mirror));
}

/// ... the stack's size ...
#[test]
fn the_stacks_size_dips_across() {
    let voices = |n: usize| (osc_param(0, osc::UNISON), knob_for(n - 1, UNISON_MAX));
    assert_smooth("unison 1 to 4", &[], voices(4));
    assert_smooth("unison 4 to 2", &[voices(4)], voices(2));
}

/// ... and oversampling, the auto setting flipping it too as a warp that
/// wants it arrives.
#[test]
fn oversampling_dips_across() {
    assert_smooth("oversampling on", &[AMOUNT, warp(Warp::Fm), hq(Hq::Off)], hq(Hq::On));
    assert_smooth("oversampling off", &[AMOUNT, warp(Warp::Fm), hq(Hq::On)], hq(Hq::Off));
    assert_smooth("auto oversampling flips", &[AMOUNT, hq(Hq::Auto)], warp(Warp::Fm));
}

/// A filter's type changed under a note crosses to the dry sound and back.
#[test]
fn a_filters_type_crosses_over() {
    let kind = |k: Kind| (filter_param(0, filt::TYPE), place(&Kind::ALL, k));
    assert_smooth("low-pass to high-pass", &lowpass(0, 300.0), kind(Kind::Hp24));
    assert_smooth("low-pass to ladder", &lowpass(0, 300.0), kind(Kind::Ladder));
}

/// So does its drive leaving nothing, which doubles the rate it runs at.
#[test]
fn a_filters_rate_crosses_over() {
    assert_smooth("drive leaves nothing", &lowpass(0, 300.0), (filter_param(0, filt::DRIVE), 0.3));
}

#[test]
fn the_subs_shape_dips_across() {
    let shape = |s: usize| (P_SUB_SHAPE, knob_for(s, SUB_SHAPES));
    assert_smooth("sub sine to triangle", &[(P_SUB_ON, switch(true)), shape(0)], shape(1));
}

/// Noise is all steps, so its type change is judged by the dip itself: a
/// moment after the change the noise is a small share of either type,
/// faded out before the new one lands, rather than one cut to the other.
#[test]
fn the_noises_type_dips_across() {
    let mut s = synth(&[(osc_param(0, osc::ON), switch(false)), (P_NOISE_ON, switch(true))]);
    let (before, _) = render(&mut s, &[(0, on(48, 100, 0))], frames(0.3));
    s.set_parameter(P_NOISE_TYPE, place(&NoiseKind::ALL, NoiseKind::Pink));
    let (after, _) = render(&mut s, &[], frames(0.2));
    let quieter = rms(&before[frames(0.2)..]).min(rms(&after[frames(0.1)..]));
    let at_the_bottom = rms(&after[116..140]);
    assert!(at_the_bottom < quieter * 0.3, "the noise changed type at {at_the_bottom} against {quieter}");
}

#[test]
fn a_source_moved_to_another_filter_fades_across() {
    let panel = lowpass(0, 300.0);
    assert_smooth("A to direct", &panel, (osc_param(0, osc::ROUTE), route(Route::Direct)));
    let mut sub = panel.to_vec();
    sub.push((P_SUB_ON, switch(true)));
    assert_smooth("sub to direct", &sub, (P_SUB_ROUTE, route(Route::Direct)));
}
