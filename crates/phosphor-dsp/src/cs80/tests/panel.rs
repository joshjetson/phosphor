//! The panel: every name unique, the channels laid out alike, the switches
//! stepping and reading, the readouts through the laws.

use super::super::*;

#[test]
fn every_name_is_unique_and_short() {
    for (i, a) in PARAM_NAMES.iter().enumerate() {
        assert!(!a.is_empty() && a.len() <= 8, "{a:?} at {i}");
        for b in &PARAM_NAMES[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

/// The two channels' blocks hold the same levers in the same places.
#[test]
fn the_channels_are_laid_out_alike() {
    for offset in 0..CH_STRIDE {
        let (one, two) = (PARAM_NAMES[ch(0, offset)], PARAM_NAMES[ch(1, offset)]);
        assert_eq!(one.strip_prefix("I "), two.strip_prefix("II "), "offset {offset}");
        assert_eq!(channel_of(ch(1, offset)), Some((1, offset)));
        assert_eq!(is_discrete(ch(0, offset)), is_discrete(ch(1, offset)));
    }
    assert_eq!(channel_of(GLOBAL_COUNT - 1), None);
    assert_eq!(channel_of(PARAM_COUNT), None);
    assert_eq!(PARAM_COUNT, 88);
}

#[test]
fn the_switches_read_and_step() {
    let feet = ch(0, C_FEET);
    let mut value = 0.0;
    let mut seen = Vec::new();
    for _ in 0..6 {
        seen.push(discrete_label(feet, value).unwrap());
        value = step_discrete(feet, value, true);
    }
    assert_eq!(seen, ["16'", "8'", "5 1/3'", "4'", "2 2/3'", "2'"]);
    assert_eq!(discrete_label(P_BEND, 0.0), Some("RIBBON"));
    assert_eq!(discrete_label(P_CHORUS, 1.0), Some("TREMOLO"));
    assert_eq!(discrete_label(P_SUB_FUNCTION, 1.0), Some("NOISE"));
    assert_eq!(discrete_label(ch(1, C_LPF), 0.3), None);
    assert_eq!(step_discrete(ch(1, C_LPF), 0.3, true), 0.3);
}

#[test]
fn the_readouts_follow_the_laws() {
    assert!((param_hz(P_SUB_SPEED, 0.5).unwrap() - 1.0 / 0.150).abs() < 1e-9);
    assert!((param_hz(ch(1, C_LPF), 1.0).unwrap() - 20_480.0).abs() < 1e-6);
    assert!((param_seconds(ch(0, C_F_ATTACK), 0.2).unwrap() - 0.004).abs() < 1e-4);
    assert!((param_seconds(P_PORTA, 1.0).unwrap() - 0.160).abs() < 1e-9);
    assert_eq!(param_seconds(P_MIX, 0.3), None);
}

/// A patch keeps the performance levers the player set; everything else
/// comes from the patch.
#[test]
fn a_patch_keeps_the_performance_levers() {
    let mut current = PARAM_DEFAULTS;
    current[P_BEND] = 1.0;
    current[P_VOLUME] = 0.33;
    current[P_PORTA] = 0.77;
    current[ch(0, C_LPF)] = 0.01;
    let loaded = params_for_patch_keeping(patch_knob(7), &current);
    assert_eq!(patch_index(loaded[P_PATCH]), 7);
    assert_eq!(loaded[P_BEND], 1.0);
    assert_eq!(loaded[P_VOLUME], 0.33);
    assert_ne!(loaded[P_PORTA], 0.77, "portamento is the patch's");
    assert_ne!(loaded[ch(0, C_LPF)], 0.01);
    // A short panel saved before a lever existed takes the defaults.
    let short = params_for_patch_keeping(patch_knob(0), &current[..3]);
    assert_eq!(short[P_BEND], PARAM_DEFAULTS[P_BEND]);
}
