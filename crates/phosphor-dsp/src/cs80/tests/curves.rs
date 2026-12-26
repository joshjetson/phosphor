//! Every law against the anchor it was drawn through.

use super::super::curves::*;

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance * b.abs()
}

/// The filter envelope's attack passes through 4 ms at +8 V and 125 ms at
/// +3 V, and spans about 1 ms to 1 s.
#[test]
fn the_filter_attack_meets_its_calibration() {
    assert!(close(filter_attack_seconds(0.2), 0.004, 0.01));
    assert!(close(filter_attack_seconds(0.7), 0.125, 0.01));
    assert!(close(filter_attack_seconds(0.0), 0.001, 0.02));
    assert!(close(filter_attack_seconds(1.0), 1.0, 0.02));
}

#[test]
fn the_amplifier_envelope_spans_its_chip() {
    assert!(close(attack_seconds(0.0), 0.001, 1e-9));
    assert!(close(attack_seconds(1.0), 1.0, 1e-9));
    assert!(close(fall_seconds(0.0), 0.010, 1e-9));
    assert!(close(fall_seconds(1.0), 10.0, 1e-9));
}

/// 150 ms at the middle of every speed lever; 18 ms at the top of the sub
/// oscillator's, 5 ms at the top of the PWM oscillators' and the ring's.
#[test]
fn the_speeds_meet_their_periods() {
    assert!(close(1.0 / speed_hz(0.5, SUB_TOP_HZ), 0.150, 1e-9));
    assert!(close(1.0 / speed_hz(1.0, SUB_TOP_HZ), 0.018, 1e-9));
    assert!(close(speed_hz(0.0, SUB_TOP_HZ), 0.8, 0.01));
    assert!(close(speed_hz(1.0, FAST_TOP_HZ), 200.0, 1e-9));
    assert!(close(speed_hz(0.0, FAST_TOP_HZ), 0.222, 0.01));
    assert!(close(1.0 / tremolo_hz(1.0), 0.056, 1e-9));
    assert!(close(ring_attack_seconds(0.5), 0.0316, 0.01));
}

/// 17 ms and 160 ms a semitone at the ends, so LONG crosses an octave in
/// about two seconds; nothing at all at the very bottom.
#[test]
fn portamento_runs_at_the_glide_clock() {
    assert_eq!(porta_seconds_per_semitone(0.0), 0.0);
    assert!(close(porta_seconds_per_semitone(1e-9), 0.017, 1e-6));
    assert!(close(porta_seconds_per_semitone(1.0), 0.160, 1e-9));
    assert!(close(12.0 * porta_seconds_per_semitone(1.0), 1.92, 1e-9));
}

#[test]
fn the_pulse_runs_from_square_to_ninety_percent() {
    assert_eq!(duty(0.0, 0.0, 0.0), 0.5);
    assert!(close(duty(1.0, 0.0, 0.0), 0.9, 1e-12));
    assert!(close(duty(0.0, 1.0, 1.0), 0.9, 1e-12));
    assert_eq!(duty(0.0, 1.0, -1.0), 0.5);
    assert!(close(duty(1.0, 1.0, 1.0), 0.9, 1e-12), "held inside the travel");
}

#[test]
fn the_footages_are_exact_ratios() {
    assert_eq!(FEET_RATIOS, [0.5, 1.0, 1.5, 2.0, 3.0, 4.0]);
}

/// Ten octaves from 20 Hz; the resonance from 0.5 to its cap.
#[test]
fn the_filter_levers_span_the_band() {
    assert!(close(cutoff_hz(0.0), 20.0, 1e-12));
    assert!(close(cutoff_hz(1.0), 20_480.0, 1e-12));
    assert!(close(resonance_q(0.0), 0.5, 1e-12));
    assert!(close(resonance_q(1.0), 6.0, 1e-12));
}

/// Keyboard scaling is zero at the pivot and full at either end.
#[test]
fn keyboard_scaling_reaches_from_the_middle() {
    assert_eq!(scale_reach(SCALE_PIVOT), (0.0, 0.0));
    assert_eq!(scale_reach(SCALE_PIVOT - SCALE_SPAN), (1.0, 0.0));
    assert_eq!(scale_reach(SCALE_PIVOT + SCALE_SPAN), (0.0, 1.0));
    assert_eq!(scale_reach(0.0), (1.0, 0.0));
}

#[test]
fn the_mix_plays_both_at_its_centre() {
    assert_eq!(mix_gains(0.5), [1.0, 1.0]);
    assert_eq!(mix_gains(0.0), [1.0, 0.0]);
    assert_eq!(mix_gains(1.0), [0.0, 1.0]);
    assert_eq!(initial_level(0.0, 0.1), 1.0);
    assert_eq!(initial_level(1.0, 0.5), 0.25);
    assert_eq!(sustain_seconds(0.0), 0.0);
}
