//! The analyser reads what the tap carries, where it is: a sine lights its
//! own frequency, an EQ's boost stands over its input by the boost, and
//! silence falls to the floor and rests.

use phosphor_core::fx::tap::TapAt;
use phosphor_core::fx::{Effect, FxChain, FxContext, FxScratch, FxTarget};
use phosphor_dsp::fx::eq::BandParam;

use super::*;
use crate::state::FxType;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;

/// An analyser on slot 0 of a chain holding `effect`, the chain tapped.
fn rig(effect: Box<dyn Effect>) -> (Analyser, FxChain) {
    let (analyser, tap, _keep) = Analyser::open(Aim { at: TapAt::Strip(FxTarget::Master), slot: 0 }, RATE);
    let mut chain = FxChain::new(RATE);
    assert!(chain.insert(0, effect).is_none());
    chain.set_tap(Some(tap));
    (analyser, chain)
}

/// A wire: what comes in goes out.
struct Wire;

impl Effect for Wire {
    fn name(&self) -> &'static str {
        "wire"
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &mut [f32], _: &mut [f32], _: &FxContext<'_>) {}
    fn reset(&mut self) {}
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<phosphor_core::fx::FxParamInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
}

/// Run `frames` of `signal` through the chain a block at a time, the
/// analyser reading after each block as a frame would, the clock moving
/// on a block's worth of milliseconds; answers the clock.
fn play(analyser: &mut Analyser, chain: &mut FxChain, frames: usize, mut signal: impl FnMut(usize) -> f32, mut now_ms: f64) -> f64 {
    let ctx = FxContext::bare(RATE as f32);
    let mut scratch = FxScratch::new(BLOCK);
    let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    let mut at = 0;
    while at < frames {
        for i in 0..BLOCK {
            l[i] = signal(at + i);
            r[i] = l[i];
        }
        chain.process(&mut l, &mut r, &ctx, &mut scratch);
        at += BLOCK;
        now_ms += BLOCK as f64 * 1000.0 / f64::from(RATE);
        analyser.update(now_ms as u64);
    }
    now_ms
}

/// Where band `band` sits across the picture, 0 to 1.
fn place(band: usize) -> f64 {
    (band as f64 + 0.5) / BANDS as f64
}

/// The loudest band of a side.
fn loudest(analyser: &Analyser, which: Which) -> usize {
    (0..BANDS).max_by(|&a, &b| analyser.band_db(which, a).total_cmp(&analyser.band_db(which, b))).unwrap()
}

/// A 1 kHz sine peaks in the band holding 1 kHz, give or take one, on
/// both sides of a wire; a sine at half scale reads about −6 dB at 1 kHz,
/// where the tilt is nothing; its level meter says the same.
#[test]
fn a_sine_peaks_at_its_own_frequency() {
    let (mut analyser, mut chain) = rig(Box::new(Wire));
    let sine = |i: usize| 0.5 * (std::f32::consts::TAU * 1_000.0 * i as f32 / RATE as f32).sin();
    play(&mut analyser, &mut chain, RATE as usize / 2, sine, 0.0);
    let expected = (0..BANDS).min_by(|&a, &b| {
        let off = |band: usize| (band_centre(band, BANDS, RANGE) / 1_000.0).log2().abs();
        off(a).total_cmp(&off(b))
    });
    for which in [Which::In, Which::Out] {
        let peak = loudest(&analyser, which);
        assert!(peak.abs_diff(expected.unwrap()) <= 1, "{which:?} peaked in band {peak}, 1 kHz is {expected:?}");
        let db = analyser.band_db(which, peak);
        assert!((db + 6.0).abs() < 1.0, "{which:?} read {db} dB");
        assert!((analyser.level_db(which) + 6.0).abs() < 0.5, "{which:?} level {}", analyser.level_db(which));
        // Two octaves away is far down.
        let far = analyser.db_at(which, place(peak) + 2.0 / (RANGE.1 / RANGE.0).log2() as f64);
        assert!(far < db - 40.0, "{which:?} two octaves up read {far} beside {db}");
    }
}

/// Pink noise through an EQ with a 6 dB bell at 1 kHz: the output stands
/// 6 dB over the input at 1 kHz, within a decibel, and level with it an
/// octave and a half either side of the bell's reach.
#[test]
fn an_eq_boost_shows_in_the_output_over_the_input() {
    let mut eq = crate::fx::build(FxType::Eq).unwrap();
    eq.init(f64::from(RATE), BLOCK);
    // Band 4 is a bell at 800 Hz: moved to 1 kHz, Q 1, +6 dB.
    eq.set_parameter(BandParam::Freq.index(3), 1_000.0);
    eq.set_parameter(BandParam::Gain.index(3), 6.0);
    let (mut analyser, mut chain) = rig(eq);
    // Paul Kellet's economy pink filter over a small white generator.
    let mut seed = 0x1234_5678_u32;
    let (mut b0, mut b1, mut b2) = (0.0f32, 0.0f32, 0.0f32);
    let pink = move |_: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let white = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        b0 = 0.99765 * b0 + white * 0.099_046;
        b1 = 0.963 * b1 + white * 0.296_516_4;
        b2 = 0.57 * b2 + white * 1.052_691_3;
        (b0 + b1 + b2 + white * 0.1848) * 0.05
    };
    play(&mut analyser, &mut chain, RATE as usize * 2, pink, 0.0);
    let at = |hz: f32| ((hz / RANGE.0).ln() / (RANGE.1 / RANGE.0).ln()) as f64;
    let lift = |hz: f32| analyser.db_at(Which::Out, at(hz)) - analyser.db_at(Which::In, at(hz));
    assert!((lift(1_000.0) - 6.0).abs() < 1.0, "the boost read {} dB at 1 kHz", lift(1_000.0));
    for hz in [100.0, 10_000.0] {
        assert!(lift(hz).abs() < 1.0, "{} dB at {hz} Hz, far from the bell", lift(hz));
    }
}

/// Silence after sound falls to the floor at the release and then rests;
/// no frames at all — the song stopped, no sound device — rests the same.
#[test]
fn silence_falls_to_the_floor_and_rests() {
    let (mut analyser, mut chain) = rig(Box::new(Wire));
    let sine = |i: usize| 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin();
    let now = play(&mut analyser, &mut chain, RATE as usize / 4, sine, 0.0);
    assert!(analyser.moving());
    // Three seconds of silence: a band at −6 falls 90 dB in three.
    let now = play(&mut analyser, &mut chain, RATE as usize * 3 + RATE as usize / 2, |_| 0.0, now);
    assert!(!analyser.moving(), "still moving after silence");
    assert!((0..BANDS).all(|b| analyser.band_db(Which::Out, b) <= FLOOR_DB));

    let (mut analyser, mut chain) = rig(Box::new(Wire));
    play(&mut analyser, &mut chain, RATE as usize / 4, sine, now);
    let mut clock = now as u64 + 250;
    for _ in 0..200 {
        clock += READ_MS;
        analyser.update(clock);
    }
    assert!(!analyser.moving(), "nothing arriving kept it moving");
}

/// The view steps round its three and is kept as a word; a word this
/// build does not know is the default.
#[test]
fn the_view_steps_round_and_is_kept() {
    let mut view = View::default();
    assert_eq!(view, View::InAndOut);
    for _ in 0..3 {
        let saved = view.to_pref();
        assert_eq!(View::from_pref(Some(&saved)), view);
        view = view.next();
    }
    assert_eq!(view, View::InAndOut);
    assert_eq!(View::from_pref(Some(&"sideways".into())), View::InAndOut);
    assert_eq!(View::from_pref(None), View::InAndOut);
}
