//! How a value reads on a panel.
//!
//! One spelling per unit, shared by everything that prints it: the strip's
//! pan field, an effect's readout and a pad's knob all say `L50` for the
//! same number. Two panels formatting the same value differently is how one
//! of them ends up wrong, and a player learning two dialects for one unit is
//! worse than either.

/// A pan in the three columns of a strip's row, in a form no letter of a
/// return can be taken for: `<C>` at the centre, `L20` / `R 5` off it, and
/// `<L ` / ` R>` hard over, where the number would take a fourth column.
#[must_use]
pub fn pan_cell(pan: f32) -> String {
    let amount = (pan.abs() * 100.0).round() as i32;
    match amount {
        0 => "<C>".into(),
        100.. if pan < 0.0 => "<L ".into(),
        100.. => " R>".into(),
        _ if pan < 0.0 => format!("L{amount:>2}"),
        _ => format!("R{amount:>2}"),
    }
}

/// A pan position: `C` in the middle, `L50` / `R50` either side, in whole
/// percent of the travel.
#[must_use]
pub fn pan_label(pan: f32) -> String {
    let amount = (pan.abs() * 100.0).round() as i32;
    if amount == 0 {
        "C".to_string()
    } else if pan < 0.0 {
        format!("L{amount}")
    } else {
        format!("R{amount}")
    }
}

/// A linear gain in decibels — `0 dB` at unity, `+6 dB` above it, `-oo` at
/// silence.
///
/// The fader's spelling, because the fader is where a player learns it. The
/// value is rounded to the whole decibel it is stepped in: a readout with
/// more precision than the control has reads as a knob that cannot be put
/// back where it was.
#[must_use]
pub fn db_text(gain: f32) -> String {
    if gain <= 0.0 {
        return "-oo".to_string();
    }
    match (20.0 * gain.log10()).round() as i32 {
        0 => "0 dB".to_string(),
        db if db <= -100 => "-oo".to_string(),
        db => format!("{db:+} dB"),
    }
}

/// A fader's level to a tenth of a decibel, as the mixer's readout and the
/// master's page print it: `-2.5`, `+6.0`, `−∞` at the bottom — the tenth
/// that tells an old song's −2.5 from −2.
#[must_use]
pub fn fader_db(gain: f32) -> String {
    phosphor_dsp::meter::db_of(gain).map_or("\u{2212}\u{221E}".to_string(), |db| format!("{db:+.1}"))
}

/// A time in the unit it is easiest to read: milliseconds up to a second,
/// seconds above it.
#[must_use]
pub fn ms_text(ms: f32) -> String {
    if ms < 1000.0 {
        format!("{} ms", ms.round() as i32)
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

/// A note's name on a keyboard — `C4`, `A#1`. Middle C (MIDI 60) is C4,
/// everywhere in the application: this is [`phosphor_midi::note::note_name`],
/// re-exported so the app's screens reach it where they reach every other
/// formatter.
pub use phosphor_midi::note::note_name;

#[cfg(test)]
mod tests {
    use super::*;

    /// The row's pan is three columns wherever it is, and never a bare
    /// letter a return could be taken for.
    #[test]
    fn the_rows_pan_cell_is_three_columns_and_never_a_bare_letter() {
        for (pan, cell) in [(0.0, "<C>"), (-0.2, "L20"), (0.05, "R 5"), (-1.0, "<L "), (1.0, " R>"), (0.994, "R99")] {
            assert_eq!(pan_cell(pan), cell);
        }
    }

    #[test]
    fn the_middle_of_the_pan_control_has_a_name_of_its_own() {
        assert_eq!(pan_label(0.0), "C");
        // A position that rounds to nothing is still the centre, not `L0`.
        assert_eq!(pan_label(-0.001), "C");
        assert_eq!(pan_label(-0.5), "L50");
        assert_eq!(pan_label(1.0), "R100");
    }

    #[test]
    fn silence_reads_as_silence_and_unity_carries_no_sign() {
        assert_eq!(db_text(0.0), "-oo");
        assert_eq!(db_text(-1.0), "-oo", "a negative gain is not a level");
        assert_eq!(db_text(1.0), "0 dB");
        assert!(db_text(2.0).starts_with("+6"), "{}", db_text(2.0));
        assert!(db_text(0.5).starts_with("-6"), "{}", db_text(0.5));
        // Far enough down that the decibel is meaningless.
        assert_eq!(db_text(1.0e-9), "-oo");
    }

    #[test]
    fn a_time_changes_unit_at_the_second() {
        assert_eq!(ms_text(0.0), "0 ms");
        assert_eq!(ms_text(999.4), "999 ms");
        assert_eq!(ms_text(1000.0), "1.00 s");
        assert_eq!(ms_text(2500.0), "2.50 s");
    }

    #[test]
    fn note_names_read_like_a_keyboard() {
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(21), "A0");
        assert_eq!(note_name(108), "C8");
        assert_eq!(note_name(127), "G9");
    }
}
