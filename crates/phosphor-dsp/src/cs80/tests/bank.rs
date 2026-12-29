//! The bank: the chart as read, the patches built from it, their names.

use super::super::bank::{self, chart_as_read};
use super::super::*;

/// The chart's every number as read. A stray edit to one cell changes this
/// sum, and the test says so: re-read the scan before changing the table.
#[test]
fn the_chart_is_as_read() {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for row in chart_as_read() {
        for &value in row {
            hash ^= u64::from((value * 2.0) as u8);
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
    }
    assert_eq!(chart_as_read().len(), 22);
    assert_eq!(hash, CHART_HASH, "the chart changed: {hash:#x}");
}

const CHART_HASH: u64 = 0xde2b_5381_32a8_3c6e;

/// Every chart value is a lever position, and every switch on or off.
#[test]
fn the_chart_holds_lever_positions() {
    for row in chart_as_read() {
        for &value in &row[..24] {
            assert!((0.0..=10.0).contains(&value) && (value * 2.0).fract() == 0.0);
        }
        assert!(row[24] == 0.0 || row[24] == 1.0);
        assert!(row[25] == 0.0 || row[25] == 1.0);
    }
}

/// BRASS 1, as the plan read it by eye before the chart was measured: saw
/// only, LPF 4, RES L 4, IL and AL 7, the touch levers 2 / 10 / 5 / 7.
#[test]
fn brass_one_is_the_brass_the_eye_read() {
    let p = bank::PATCH_PANELS[2];
    let at = |offset: usize| p[ch(0, offset)] * 10.0;
    assert_eq!(discrete_label(ch(0, C_SAW), p[ch(0, C_SAW)]), Some("ON"));
    assert_eq!(discrete_label(ch(0, C_SQUARE), p[ch(0, C_SQUARE)]), Some("OFF"));
    assert_eq!([at(C_LPF), at(C_RES_L), at(C_IL), at(C_AL)], [4.0, 4.0, 7.0, 7.0]);
    assert_eq!([at(C_INITIAL_BR), at(C_INITIAL_LV), at(C_AFTER_BR), at(C_AFTER_LV)], [2.0, 10.0, 5.0, 7.0]);
    assert_eq!(discrete_label(ch(0, C_FEET), p[ch(0, C_FEET)]), Some("8'"));
}

#[test]
fn every_patch_has_a_name_and_a_label_that_fits() {
    assert_eq!(PATCH_COUNT, BANK_SIZES.iter().sum::<usize>());
    // Banks A and B; the library's labels are checked in `library.rs`.
    for i in 0..FACTORY_COUNT {
        let label = PATCH_LABELS[i];
        assert!(!PATCH_NAMES[i].is_empty());
        assert!(label.len() <= 12, "{label:?}");
        let bank = if i < YAMAHA_COUNT { 'A' } else { 'B' };
        let number = if i < YAMAHA_COUNT { i + 1 } else { i - YAMAHA_COUNT + 1 };
        assert_eq!(&label[..4], format!("{bank}{number:02} "), "{label:?}");
        assert_eq!(patch_index(bank::PATCH_PANELS[i][P_PATCH]), i);
        for value in bank::PATCH_PANELS[i] {
            assert!((0.0..=1.0).contains(&value), "patch {i}");
        }
    }
    assert_eq!(patch_index(PARAM_DEFAULTS[P_PATCH]), DEFAULT_PATCH);
}
