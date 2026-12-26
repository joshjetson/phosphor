//! The generator against the instrument's published numbers.

use super::RATE;
use crate::organ::tonewheel::gears::{bin_partner, gear_of, teeth_of, wheel_hz, MANUAL_FIRST, WHEELS};
use crate::organ::tonewheel::ToneGenerator;
use crate::testkit::{crossing_hz, tone_amplitude};

/// Twelve-tone equal temperament at A = 440, for the note wheel `n` plays:
/// wheel 1 is C1 (MIDI 24), one semitone a wheel, and the top seven are C8
/// to F#8.
fn equal_tempered_hz(n: usize) -> f64 {
    let midi = 23 + n as i32;
    440.0 * 2f64.powf(f64::from(midi - 69) / 12.0)
}

fn cents(hz: f64, reference: f64) -> f64 {
    1200.0 * (hz / reference).log2()
}

/// The frequencies the specification prints, worked from the gears here.
#[test]
fn the_wheels_turn_at_the_published_frequencies() {
    for (n, published) in [(1, 32.692), (46, 440.000), (84, 3949.714), (91, 5924.571)] {
        assert!((wheel_hz(n) - published).abs() < 1.0e-3, "wheel {n}: {} against {published}", wheel_hz(n));
    }
    assert_eq!(wheel_hz(46), 440.0, "A is exact on the 88/64 gear");
}

/// Each gear's distance from equal temperament, which every octave of that
/// note shares, against the service-manual ratios' own arithmetic.
#[test]
fn each_note_sits_where_its_gear_puts_it() {
    let expected = [-0.58, -0.68, 0.20, -0.09, -0.15, -0.68, 0.03, 0.02, -0.71, 0.0, -0.29, -0.59];
    for n in 1..85 {
        let off = cents(wheel_hz(n), equal_tempered_hz(n));
        assert!((off - expected[gear_of(n)]).abs() < 0.006, "wheel {n}: {off:.3} cents");
    }
}

/// The top seven ride the F to B gears with 192 teeth, so they come out a
/// little sharp: +1.25 (D#8) to +1.98 cents (C#8), +1.64 on average.
#[test]
fn the_top_seven_wheels_are_a_little_sharp() {
    let offs: Vec<f64> = (85..=WHEELS).map(|n| cents(wheel_hz(n), equal_tempered_hz(n))).collect();
    assert!(offs.iter().all(|&c| (1.24..=1.99).contains(&c)), "{offs:?}");
    let mean = offs.iter().sum::<f64>() / offs.len() as f64;
    assert!((mean - 1.64).abs() < 0.01, "{mean}");
}

/// Teeth double each octave from 2 to 128, and the top seven have 192.
#[test]
fn the_teeth_double_each_octave() {
    for n in 1..=84 {
        assert_eq!(teeth_of(n), 2 << ((n - 1) / 12));
    }
    assert!((85..=WHEELS).all(|n| teeth_of(n) == 192));
}

/// A wheel's partner shares its bin: the same gear, and for the lower wheels
/// the one sixteen times its teeth, four octaves up. The pairing goes both
/// ways, and 37-41 have none.
#[test]
fn bin_partners_share_a_gear() {
    for n in 1..=WHEELS {
        match bin_partner(n) {
            Some(p) => {
                assert_eq!(bin_partner(p), Some(n), "wheel {n}");
                assert_eq!(gear_of(p), gear_of(n), "wheel {n} and {p}");
                if n <= 36 {
                    assert_eq!(teeth_of(p), 16 * teeth_of(n));
                }
            }
            None => assert!((37..=41).contains(&n), "wheel {n} has no partner"),
        }
    }
}

/// Render the generator for `seconds`, keeping one wheel.
fn render(generator: &mut ToneGenerator, wheel: usize, seconds: f64) -> Vec<f32> {
    (0..(seconds * RATE) as usize).map(|_| generator.tick()[wheel]).collect()
}

/// A rendered wheel plays its frequency, low and high, and the tuning knob
/// moves every wheel by the same ratio.
#[test]
fn a_rendered_wheel_plays_its_frequency() {
    let mut generator = ToneGenerator::new();
    generator.set_speed(RATE, 1.0);
    for n in [1, 13, 46, 73, 91] {
        let measured = crossing_hz(&render(&mut generator, n, 2.0), RATE);
        assert!((measured / wheel_hz(n) - 1.0).abs() < 2.0e-6, "wheel {n}: {measured} against {}", wheel_hz(n));
    }
    let sharp = 2f64.powf(30.0 / 1200.0);
    generator.set_speed(RATE, sharp);
    let measured = crossing_hz(&render(&mut generator, 46, 2.0), RATE);
    assert!((measured / (440.0 * sharp) - 1.0).abs() < 2.0e-6, "{measured}");
}

/// The manual wheels are sines; the pedals' own wheels carry odd harmonics
/// at 1/3 and 1/5 of the fundamental and no even ones.
#[test]
fn the_pedal_wheels_are_complex_and_the_rest_are_sines() {
    let mut generator = ToneGenerator::new();
    generator.set_speed(RATE, 1.0);
    let low = render(&mut generator, 1, 2.0);
    let f = wheel_hz(1);
    let fundamental = tone_amplitude(&low, f, RATE);
    assert!((fundamental - 1.0).abs() < 0.01, "{fundamental}");
    assert!((tone_amplitude(&low, 3.0 * f, RATE) / fundamental - 1.0 / 3.0).abs() < 0.005);
    assert!((tone_amplitude(&low, 5.0 * f, RATE) / fundamental - 0.2).abs() < 0.005);
    assert!(tone_amplitude(&low, 2.0 * f, RATE) < 1.0e-3);
    let sine = render(&mut generator, MANUAL_FIRST, 2.0);
    let g = wheel_hz(MANUAL_FIRST);
    assert!(tone_amplitude(&sine, 3.0 * g, RATE) < 1.0e-4);
}

/// With leakage on, a wheel carries its partner at the leakage's gain; off,
/// nothing of it.
#[test]
fn a_wheel_picks_up_its_partner() {
    let mut generator = ToneGenerator::new();
    generator.set_speed(RATE, 1.0);
    let partner_of_13 = bin_partner(13).expect("wheel 13 has a partner");
    let clean = render(&mut generator, 13, 1.0);
    assert!(tone_amplitude(&clean, wheel_hz(partner_of_13), RATE) < 1.0e-4);
    generator.set_leakage(0.01);
    let leaky = render(&mut generator, 13, 1.0);
    let picked = tone_amplitude(&leaky, wheel_hz(partner_of_13), RATE);
    assert!((picked - 0.01).abs() < 2.0e-4, "{picked}");
}

/// A wheel with a tuned filter keeps little of its partner: wheel 44, the
/// 5⅓′ of middle C, carried wheel 87's D at 4.7 kHz as loudly as wheel 13
/// carries its partner, a whistle a tritone off every C played with that
/// bar out. Its filter, tuned twelve times lower, takes it down by more
/// than 25 dB; the untuned wheel 13 keeps all of its own.
#[test]
fn a_tuned_wheel_filters_out_its_partner() {
    let mut generator = ToneGenerator::new();
    generator.set_speed(RATE, 1.0);
    generator.set_leakage(0.01);
    let tuned = render(&mut generator, 44, 1.0);
    let picked = tone_amplitude(&tuned, wheel_hz(87), RATE);
    assert!(picked < 0.01 * 0.056, "wheel 44 keeps {picked} of wheel 87");
    let high = render(&mut generator, 73, 1.0);
    let hum = tone_amplitude(&high, wheel_hz(25), RATE);
    assert!(hum < 0.01 * 0.056, "wheel 73 keeps {hum} of wheel 25");
}

/// After a reset the generator plays the same samples again.
#[test]
fn a_reset_replays_the_same_render() {
    let mut generator = ToneGenerator::new();
    generator.set_speed(RATE, 1.0);
    let first: Vec<f32> = (0..4_096).map(|_| generator.tick().iter().sum()).collect();
    generator.reset();
    let again: Vec<f32> = (0..4_096).map(|_| generator.tick().iter().sum()).collect();
    assert_eq!(first, again);
}
