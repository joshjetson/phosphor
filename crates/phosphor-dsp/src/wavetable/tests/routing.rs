//! Where the sources go, and how the two filters join: each road exactly
//! the road it says, an off filter a wire wherever it stands, the balance
//! as it leans, and the comb and formant filters sounding as they claim.

use super::{frames, on, render, synth, SR};
use crate::switch::knob_for;
use crate::testkit::{peak, rms};
use crate::wavetable::comb;
use crate::wavetable::curves::cutoff_knob;
use crate::wavetable::filter::Kind;
use crate::wavetable::formant;
use crate::wavetable::panel::{
    filt, filter_param, osc, osc_param, switch, FILTER_MODES, FILTER_TYPES, NOISE_TYPES, P_FILTER_MODE, P_NOISE_ON,
    P_NOISE_TYPE, ROUTES,
};
use crate::wavetable::pictures::filter_db;
use crate::wavetable::route::{balance, Mode, Route};
use crate::synth::shapes::power_db;

fn route(index: usize, to: Route) -> (usize, f32) {
    (index, knob_for(Route::ALL.iter().position(|&r| r == to).unwrap(), ROUTES))
}

fn mode(m: Mode) -> (usize, f32) {
    (P_FILTER_MODE, knob_for(Mode::ALL.iter().position(|&x| x == m).unwrap(), FILTER_MODES))
}

/// Filter `n` on, of `kind`, at a corner of `hz`.
fn filter(n: usize, kind: Kind, hz: f64) -> [(usize, f32); 3] {
    [
        (filter_param(n, filt::ON), switch(true)),
        (filter_param(n, filt::TYPE), knob_for(Kind::ALL.iter().position(|&k| k == kind).unwrap(), FILTER_TYPES)),
        (filter_param(n, filt::CUTOFF), cutoff_knob(hz)),
    ]
}

/// A held note on `panel`.
fn play(panel: &[(usize, f32)]) -> Vec<f32> {
    let mut s = synth(panel);
    render(&mut s, &[(0, on(52, 100, 0))], frames(0.3)).0
}

/// The note with no filter in the road at all.
fn unfiltered() -> Vec<f32> {
    play(&[(filter_param(0, filt::ON), switch(false))])
}

/// A source sent direct goes round both filters, to the bit.
#[test]
fn direct_goes_round_the_filters() {
    let mut panel = vec![route(osc_param(0, osc::ROUTE), Route::Direct)];
    panel.extend(filter(0, Kind::Lp24, 200.0));
    panel.extend(filter(1, Kind::Hp24, 5_000.0));
    assert_eq!(play(&panel), unfiltered());
}

/// In series, a source sent to filter 2 alone skips filter 1: with filter 2
/// off it passes as it came.
#[test]
fn filter_two_alone_skips_filter_one() {
    let mut panel = vec![route(osc_param(0, osc::ROUTE), Route::Second)];
    panel.extend(filter(0, Kind::Lp24, 200.0));
    assert_eq!(play(&panel), unfiltered());
}

/// Side by side, a source sent to both goes half to each, so through two
/// open filters it is exactly as loud as through one — and an off filter
/// side by side is a wire too.
#[test]
fn side_by_side_both_is_one_filters_worth_and_off_is_a_wire() {
    let both = [mode(Mode::Parallel), route(osc_param(0, osc::ROUTE), Route::Both), (filter_param(0, filt::ON), switch(false))];
    assert_eq!(play(&both), unfiltered());
    let mut alone = vec![mode(Mode::Parallel), route(osc_param(0, osc::ROUTE), Route::Second)];
    alone.extend(filter(0, Kind::Lp24, 200.0));
    assert_eq!(play(&alone), unfiltered());
}

/// The balance: both whole at the centre, each fading out in a straight
/// line as it leans away, alone at either end.
#[test]
fn the_balance_leans_from_one_filter_to_the_other() {
    assert_eq!(balance(0.0), (1.0, 0.0));
    assert_eq!(balance(0.25), (1.0, 0.5));
    assert_eq!(balance(0.5), (1.0, 1.0));
    assert_eq!(balance(0.75), (0.5, 1.0));
    assert_eq!(balance(1.0), (0.0, 1.0));
}

/// Oscillator B switched on is a second saw as loud as A: Init leaves it
/// ready.
#[test]
fn oscillator_b_is_ready_to_be_switched_on() {
    let a = play(&[]);
    let b = play(&[(osc_param(0, osc::ON), switch(false)), (osc_param(1, osc::ON), switch(true))]);
    let db = 20.0 * (rms(&b) / rms(&a)).log10();
    assert!(db.abs() < 0.5, "B alone is {db:.2} dB from A alone");
}

/// The plus comb rings at its pitch and every harmonic of it; the minus
/// comb at the odd harmonics of half its pitch — an octave down, hollow.
#[test]
fn the_combs_ring_where_they_say() {
    let f = 220.0;
    let delay = comb::delay_for(f, SR);
    let db = |hz: f64, feedback: f64| power_db(comb::response(hz, delay, feedback, SR));
    for n in 1..6 {
        let (peak_hz, between) = (f * f64::from(n), f * (f64::from(n) + 0.5));
        assert!(db(peak_hz, 0.8) > db(between, 0.8) + 15.0, "comb + does not ring at {peak_hz}");
        let (odd, even) = (0.5 * f * f64::from(2 * n - 1), f * f64::from(n));
        assert!(db(odd, -0.8) > db(even, -0.8) + 15.0, "comb - does not ring at {odd}");
    }
}

/// At the top of its resonance the comb rings on and never runs away: a
/// held noise through it as steady in its last half second as before.
#[test]
fn a_comb_at_full_resonance_never_runs_away() {
    let noise = (P_NOISE_TYPE, knob_for(0, NOISE_TYPES));
    for kind in [Kind::CombPlus, Kind::CombMinus] {
        let mut panel = vec![(osc_param(0, osc::ON), switch(false)), (P_NOISE_ON, switch(true)), noise];
        panel.extend(filter(0, kind, 330.0));
        panel.push((filter_param(0, filt::RES), 1.0));
        let mut s = synth(&panel);
        let (left, _) = render(&mut s, &[(0, on(60, 100, 0))], frames(3.0));
        assert!(left.iter().all(|x| x.is_finite()), "{kind:?} went to nothing a number can say");
        let (early, late) = (rms(&left[frames(1.0)..frames(1.5)]), rms(&left[frames(2.5)..]));
        assert!(late < early * 1.5 && late > early / 1.5, "{kind:?} drifted from {early} to {late}");
        assert!(peak(&left) < 1.0);
    }
}

/// The formant filter speaks each vowel: its picture, which the filter's
/// own response matches (`filter::each_type_matches_its_closed_form`), is
/// highest at that vowel's first two formants, each above the valley
/// between them.
#[test]
fn the_formant_filter_speaks_its_vowels() {
    for (v, &vowel) in formant::VOWELS.iter().enumerate() {
        let [(f1, _), (f2, _), _] = formant::bands(v as f64);
        // The corner whose knob puts the morph on this vowel.
        let hz = crate::wavetable::curves::cutoff_hz((v as f64 / formant::MORPH_SPAN) as f32);
        let mut panel = crate::wavetable::bank::patch(0);
        for (i, value) in filter(0, Kind::Formant, hz) {
            panel[i] = value;
        }
        panel[filter_param(0, filt::RES)] = 0.6;
        let db = |at: f64| filter_db::<0>(&panel, at, SR);
        let valley = db((f1 * f2).sqrt());
        assert!(db(f1) > valley + 3.0 && db(f2) > valley + 3.0, "{vowel}: {:.1} and {:.1} over {valley:.1}", db(f1), db(f2));
    }
}
