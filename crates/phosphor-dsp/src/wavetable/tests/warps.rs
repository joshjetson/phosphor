//! The warps: every smooth map smooth and no steeper than the stretch its
//! band is chosen for, the aliasing each warp leaves measured on held
//! notes across the keyboard, nothing done at no amount, and the warps
//! that read the other oscillator reading it as they say.

use super::{frames, on, render, render_blocks, synth, SR};
use crate::switch::knob_for;
use crate::testkit::{alias_db, rms};
use crate::wavetable::curves::note_hz;
use crate::wavetable::panel::{osc, osc_param, switch, HQ_MODES, WARPS};
use crate::wavetable::warp::{Hq, Shaping, Warp, SYNC_MAX};

/// Oscillator A's panel on `warp` at `amount`, oversampled as `hq` says;
/// where the warp reads B, B plays the sine at the front of "Basic Shapes"
/// at A's pitch, unheard — the modulator FM is played with.
fn warped(warp: Warp, amount: f32, hq: Hq) -> Vec<(usize, f32)> {
    let w = Warp::ALL.iter().position(|&x| x == warp).unwrap();
    let h = Hq::ALL.iter().position(|&x| x == hq).unwrap();
    vec![
        (osc_param(0, osc::WARP), knob_for(w, WARPS)),
        (osc_param(0, osc::WARP_AMOUNT), amount),
        (osc_param(0, osc::HQ), knob_for(h, HQ_MODES)),
        (osc_param(1, osc::POS), 0.0),
    ]
}

/// Where the aliasing is counted up to: under the fold floor, above which
/// the oscillators let partials fold on purpose (see `table::read`).
const HEARD: f64 = 18_000.0;

/// The notes measured: A2, A4, A6, A7.
const NOTES: [u8; 4] = [45, 69, 93, 105];

/// The aliasing of a held `note` on `panel`, in decibels under the whole:
/// a window of 2¹⁵ samples once the note has settled.
fn alias_of(panel: &[(usize, f32)], note: u8) -> f64 {
    let mut s = synth(panel);
    let (left, _) = render(&mut s, &[(0, on(note, 100, 0))], frames(0.25) + (1 << 15));
    alias_db(&left[frames(0.25)..], &[note_hz(f64::from(note))], SR, HEARD)
}

/// Each warp's aliasing on the Init saw at an amount of 63 % (sync's ratio
/// ×10.45, short of a whole number, where it jumps), oversampled as `auto`
/// has it, on [`NOTES`] — measured, and kept within 3 dB of it. The plain
/// read is the S1 table's own figure. Sync and flip jump on purpose and
/// keep what the softened jump leaves; quantize steps and means to.
const FLOORS: [(Warp, [f64; 4]); 14] = [
    (Warp::Off, [-101.2, -94.6, -128.5, -142.8]),
    (Warp::Sync, [-87.5, -79.5, -61.1, -29.4]),
    (Warp::SyncWindow, [-115.8, -132.0, -93.6, -39.6]),
    (Warp::BendUp, [-107.7, -100.8, -137.2, -119.0]),
    (Warp::BendDown, [-116.5, -105.1, -138.5, -122.1]),
    (Warp::BendBoth, [-108.7, -101.6, -126.2, -117.2]),
    (Warp::PulseWidth, [-107.7, -128.6, -97.4, -80.2]),
    (Warp::Asym, [-100.1, -94.4, -136.7, -121.5]),
    (Warp::Mirror, [-109.7, -115.8, -138.0, -102.0]),
    (Warp::Flip, [-74.9, -69.6, -63.6, -59.0]),
    (Warp::Quantize, [-36.5, -30.2, -23.5, -20.6]),
    (Warp::Fm, [-98.4, -135.9, -122.0, -66.9]),
    (Warp::Am, [-99.3, -92.9, -138.4, -144.2]),
    (Warp::Ring, [-98.9, -92.5, -137.2, -142.0]),
];

#[test]
fn every_warp_aliases_no_more_than_measured() {
    for (warp, floors) in FLOORS {
        for (&note, floor) in NOTES.iter().zip(floors) {
            let db = alias_of(&warped(warp, 0.63, Hq::Auto), note);
            assert!(db < floor + 3.0, "{} on note {note}: {db:.1} dB against {floor}", warp.label(0));
        }
    }
}

/// Oversampling takes away what the jumps leave: sync and flip at least
/// 20 dB cleaner than at the session's rate, on a low note and a high one.
#[test]
fn oversampling_cleans_what_the_jumps_leave() {
    for warp in [Warp::Sync, Warp::Flip] {
        for note in [45, 93] {
            let (plain, twice) = (alias_of(&warped(warp, 0.63, Hq::Off), note), alias_of(&warped(warp, 0.63, Hq::Auto), note));
            assert!(twice < plain - 20.0, "{} on {note}: {twice:.1} oversampled against {plain:.1}", warp.label(0));
        }
    }
}

/// Every smooth map is a whole cycle with no corner: it starts at the
/// cycle's start, never runs backwards, its slope — measured — is the
/// slope it reports, never steeper than its stretch, and the same at both
/// ends of the cycle, so the cycle joins itself without a corner. (The
/// pulse's ends are rounded from a tenth of its travel on; short of that it
/// is all but the plain read.)
#[test]
fn the_smooth_maps_have_no_corner_and_keep_to_their_stretch() {
    let smooth = [Warp::BendUp, Warp::BendDown, Warp::BendBoth, Warp::Asym, Warp::PulseWidth];
    for warp in smooth {
        for amount in [0.2, 0.5, 1.0] {
            let s = Shaping::new(warp, amount, f64::INFINITY);
            let stretch = s.stretch(1.0, 1.0);
            let n = 20_000;
            let phase = |t: f64| s.read(t, 0.0).phase;
            // To the fast sine's own accuracy (`turns`).
            assert!(phase(0.0).abs() < 1e-7, "{warp:?} does not start at the cycle's start");
            for i in 0..n {
                let (t, h) = (f64::from(i) / f64::from(n), 1e-7);
                // Round the cycle: the read coming back to its start is a
                // cycle on, not a step back.
                let measured = (phase((t + h).min(1.0 - 1e-12)) - phase(t) + 0.5).rem_euclid(1.0) - 0.5;
                let (measured, reported) = (measured / h, s.read(t, 0.0).rate);
                assert!(measured >= -1e-6, "{warp:?} at {amount} runs backwards at {t}");
                assert!(reported <= stretch + 1e-9, "{warp:?} at {amount}: slope {reported} past its stretch {stretch}");
                assert!((measured - reported).abs() < 1e-3 * stretch, "{warp:?} at {amount}, {t}: {measured} against {reported}");
            }
            let (start, end) = (s.read(0.0, 0.0).rate, s.read(1.0 - 1e-12, 0.0).rate);
            assert!((start - end).abs() < 1e-6 * stretch, "{warp:?} at {amount} has a corner where the cycle joins: {start} against {end}");
        }
    }
}

/// At no amount a warp leaves the table alone, to the bit: the same note
/// as no warp at all, for every warp but quantize, which always steps.
#[test]
fn a_warp_at_no_amount_is_no_warp() {
    let play = |panel: &[(usize, f32)]| {
        let mut s = synth(panel);
        render(&mut s, &[(0, on(57, 100, 0))], frames(0.2)).0
    };
    let plain = play(&warped(Warp::Off, 0.0, Hq::Off));
    for warp in Warp::ALL.into_iter().filter(|&w| w != Warp::Quantize) {
        assert_eq!(play(&warped(warp, 0.0, Hq::Off)), plain, "{} at nothing changed the sound", warp.label(0));
    }
}

/// A's FM reads B whether or not B is heard, and before B's level: B
/// switched off, A still moves with it; B's level knob, unheard, changes
/// nothing; and with A off as well, there is nothing at all.
#[test]
fn fm_reads_the_other_oscillator_unheard_and_before_its_level() {
    let play = |extra: &[(usize, f32)]| {
        let mut panel = warped(Warp::Fm, 0.5, Hq::Auto);
        panel.extend_from_slice(extra);
        let mut s = synth(&panel);
        render(&mut s, &[(0, on(57, 100, 0))], frames(0.3)).0
    };
    let b_off = play(&[]);
    let unwarped = {
        let mut s = synth(&[(osc_param(1, osc::POS), 0.0)]);
        render(&mut s, &[(0, on(57, 100, 0))], frames(0.3)).0
    };
    assert_ne!(b_off, unwarped, "A did not hear B with B switched off");
    assert_eq!(play(&[(osc_param(1, osc::LEVEL), 0.1)]), b_off, "B's level changed how far it moves A");
    let silent = play(&[(osc_param(0, osc::ON), switch(false))]);
    assert!(rms(&silent) == 0.0, "B was heard with neither oscillator on");
}

/// Each oscillator reads the other a sample late, so the two may read each
/// other at once — and the same notes render the same whatever the blocks.
#[test]
fn cross_modulation_renders_the_same_at_any_block_size() {
    let mut panel = warped(Warp::Fm, 0.4, Hq::Auto);
    panel.extend([
        (osc_param(1, osc::ON), switch(true)),
        (osc_param(1, osc::WARP), knob_for(Warp::ALL.iter().position(|&w| w == Warp::Ring).unwrap(), WARPS)),
        (osc_param(1, osc::WARP_AMOUNT), 0.7),
    ]);
    let events = [(0, on(52, 100, 0)), (3_001, on(59, 90, 0))];
    let render_with = |block: usize| {
        let mut s = synth(&panel);
        render_blocks(&mut s, &events, frames(0.3), block)
    };
    let whole = render_with(128);
    for block in [7, 64, 333] {
        assert_eq!(render_with(block), whole, "blocks of {block} rendered differently");
    }
}

/// Sync is held to what the band can carry: on a note so high that its
/// ratio would read the table past the limit, it reads no further than the
/// limit allows — and below that, it runs at the ratio the knob says.
#[test]
fn sync_is_held_inside_the_band() {
    assert_eq!(Shaping::new(Warp::Sync, 1.0, 5.5).stretch(1.0, 1.0), 5.5);
    assert_eq!(Shaping::new(Warp::Sync, 1.0, f64::INFINITY).stretch(1.0, 1.0), SYNC_MAX);
}

#[test]
#[ignore = "a measurement: prints each warp's aliasing, to set `FLOORS` by"]
fn measure_warps() {
    for &warp in &Warp::ALL {
        for hq in [Hq::Off, Hq::Auto] {
            let line: Vec<String> =
                NOTES.iter().map(|&note| format!("{:7.1}", alias_of(&warped(warp, 0.63, hq), note))).collect();
            println!("{:12} {:4} {}", warp.label(0), Hq::LABELS[hq as usize], line.join(" "));
        }
    }
}
