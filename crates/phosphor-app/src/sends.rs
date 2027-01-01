//! A send's amount as the player reads and sets it: a percentage.
//!
//! 100% is unity — the track's whole signal, after its fader, into the
//! return — and 0% is off. Between them the level is the square of the
//! fraction: 50% is −12 dB, 10% is −40 dB (where a send used to bottom
//! out), 70% about −3. It is the curve the percentage send knobs of FL
//! Studio, Reason and Bitwig feel like: halfway sounds like a moderate send,
//! not a whisper, and the bottom of the travel is still something rather
//! than a stretch that does nothing.
//!
//! What a song stores is still the linear gain, so a song written before
//! percentages plays exactly as it did: its level reads back as whatever
//! percentage it is (a −6 dB send reads 71%), and only a player's change
//! puts it on a whole percentage.

/// One press: one percent.
pub const STEP: i32 = 1;

/// A stride, `H`/`L`: ten percent.
pub const STRIDE: i32 = 10;

/// The percentage a send of linear `gain` reads, 0 to 100.
#[must_use]
pub fn percent(gain: f32) -> f32 {
    (gain.clamp(0.0, 1.0)).sqrt() * 100.0
}

/// The linear gain `percent` sends: 0 is off, 100 is unity.
#[must_use]
pub fn gain(percent: f32) -> f32 {
    let fraction = (percent / 100.0).clamp(0.0, 1.0);
    fraction * fraction
}

/// A send `steps` presses on from `gain`, a whole percentage: from off, the
/// first press up opens it that many percent (`l` 1%, `L` 10%); down from
/// the bottom closes it. The current level is put on the whole percentages
/// first, so an old song's 71% steps to 72, not to 71.7.
#[must_use]
pub fn stepped(gain_now: f32, steps: i32) -> f32 {
    let now = percent(gain_now).round() as i32;
    gain((now + steps).clamp(0, 100) as f32)
}

/// A typed amount — `35`, `35%`, `off`, `-inf` — as a gain, or `None` when
/// it is not one.
#[must_use]
pub fn parse(text: &str) -> Option<f32> {
    let text = text.trim().trim_end_matches('%').trim();
    if text.eq_ignore_ascii_case("off") || text.eq_ignore_ascii_case("-inf") {
        return Some(0.0);
    }
    let value: f32 = text.parse().ok()?;
    value.is_finite().then(|| gain(value.clamp(0.0, 100.0)))
}

/// How a send reads in words: `35%`, or `off`.
#[must_use]
pub fn words(gain: f32) -> String {
    if gain <= 0.0 {
        "off".into()
    } else {
        format!("{:.0}%", percent(gain))
    }
}

/// A send's number in the three columns of the track row, the cursor on
/// it: its return's letter and the percentage, `A35`, `A 5` — or `100`
/// whole, where the letter would make a fourth column (the hint bar names
/// the return). `None` while it is off. The row draws it at rest as the
/// letter and a small bar.
#[must_use]
pub fn cell_number(letter: char, gain: f32) -> Option<String> {
    (gain > 0.0).then(|| match percent(gain).round().max(1.0) as i32 {
        100 => "100".to_string(),
        n => format!("{letter}{n:>2}"),
    })
}

/// The same level in decibels, for the reader who mixes in them:
/// `−18 dB`.
#[must_use]
pub fn db_words(gain: f32) -> String {
    match phosphor_dsp::meter::db_of(gain) {
        Some(db) => format!("{:.0} dB", db).replace('-', "\u{2212}"),
        None => "\u{2212}inf dB".into(),
    }
}

/// What the status line says a send is now: `off`, or `35% (−9 dB)`.
#[must_use]
pub fn said(gain: f32) -> String {
    if gain <= 0.0 {
        "off".into()
    } else {
        format!("{} ({})", words(gain), db_words(gain))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The law's reference points, and every whole percentage reads back as
    /// itself.
    #[test]
    fn percentages_and_gains_round_trip() {
        assert_eq!(gain(0.0), 0.0);
        assert_eq!(gain(100.0), 1.0);
        assert!((phosphor_dsp::meter::db_of(gain(50.0)).unwrap() + 12.04).abs() < 0.01);
        assert!((phosphor_dsp::meter::db_of(gain(10.0)).unwrap() + 40.0).abs() < 0.01);
        for p in 0..=100 {
            assert_eq!(percent(gain(p as f32)).round() as i32, p, "{p}%");
        }
    }

    /// An old song's level is read as it is, and only an edit snaps it.
    #[test]
    fn an_old_level_reads_as_its_percentage_and_steps_from_the_nearest() {
        let old = 0.5; // −6 dB, saved before percentages
        assert_eq!(words(old), "71%");
        assert_eq!(percent(stepped(old, 1)).round() as i32, 72);
        assert_eq!(cell_number('A', old).as_deref(), Some("A71"));
    }

    #[test]
    fn a_send_opens_and_closes_at_the_ends() {
        assert_eq!(percent(stepped(0.0, STEP)).round() as i32, 1);
        assert_eq!(percent(stepped(0.0, STRIDE)).round() as i32, 10);
        assert_eq!(stepped(gain(1.0), -STEP), 0.0);
        assert_eq!(stepped(0.0, -STEP), 0.0);
        assert_eq!(stepped(1.0, STRIDE), 1.0);
        assert_eq!(cell_number('A', 0.0), None);
        assert_eq!(cell_number('B', 1.0).as_deref(), Some("100"));
        assert_eq!(cell_number('B', gain(5.0)).as_deref(), Some("B 5"));
        assert_eq!(words(0.0), "off");
    }

    #[test]
    fn typed_amounts() {
        assert_eq!(parse("35"), Some(gain(35.0)));
        assert_eq!(parse("35%"), Some(gain(35.0)));
        assert_eq!(parse("off"), Some(0.0));
        assert_eq!(parse("-inf"), Some(0.0));
        assert_eq!(parse("0"), Some(0.0));
        assert_eq!(parse("140"), Some(1.0));
        assert_eq!(parse("loud"), None);
        assert_eq!(db_words(gain(50.0)), "\u{2212}12 dB");
    }
}
