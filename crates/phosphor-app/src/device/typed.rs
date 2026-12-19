//! A typed value, read the way a control reads: `2.5k` and `2500` are the
//! same frequency, `300ms` and `0.3s` the same time, and a word picks a
//! patch, a wave or a mode by the start of its name.
//!
//! Nothing here knows any control's taper. A caller offers the positions a
//! control can take and how each one reads, and [`pick`] finds the one the
//! player named — so every instrument's units work without a second copy of
//! its arithmetic.

/// A number as it is typed or read: its value with any `k` applied, and —
/// when it says it is a time — how many seconds one of it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Number {
    pub value: f64,
    pub seconds: Option<f64>,
}

/// The number at the start of `text`, and what its unit makes of it.
/// `None` where the text does not start with one.
#[must_use]
pub fn number(text: &str) -> Option<Number> {
    let text = text.trim();
    let end = text
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && i == 0)))
        .map_or(text.len(), |(i, _)| i);
    let value: f64 = text[..end].parse().ok()?;
    let unit = text[end..].trim_start().to_ascii_lowercase();
    let (value, unit) = match unit.strip_prefix('k') {
        Some(rest) => (value * 1000.0, rest.to_string()),
        None => (value, unit),
    };
    let seconds = if unit.starts_with("ms") {
        Some(0.001)
    } else if unit.starts_with('s') && !unit.starts_with("sem") {
        Some(1.0)
    } else {
        None
    };
    Some(Number { value, seconds })
}

/// Whether `text` is a plain amount — a number and at most a unit — rather
/// than a name that starts with one, like a division (`1/8`) or a ratio.
fn is_amount(text: &str) -> bool {
    number(text).is_some() && !text.contains(['/', ':'])
}

/// Of `candidates` — a value and how it reads — the one `typed` names: the
/// nearest reading to a typed amount, or the first whose words start with
/// what was typed.
#[must_use]
pub fn pick(typed: &str, candidates: impl Iterator<Item = (f32, String)>) -> Option<f32> {
    let typed = typed.trim();
    if is_amount(typed) {
        let want = number(typed)?;
        let distance = |have: Number| match (want.seconds, have.seconds) {
            (Some(a), Some(b)) => (want.value * a - have.value * b).abs(),
            _ => (want.value - have.value).abs(),
        };
        return candidates
            .filter_map(|(at, reading)| number(&reading).map(|have| (at, distance(have))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(at, _)| at);
    }
    let word = typed.to_lowercase();
    let all: Vec<(f32, String)> = candidates.map(|(at, r)| (at, r.to_lowercase())).collect();
    all.iter()
        .find(|(_, r)| r.starts_with(&word) || r.split_whitespace().any(|w| w.starts_with(&word)))
        .or_else(|| all.iter().find(|(_, r)| r.contains(&word)))
        .map(|(at, _)| *at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Units read as a player types them: `k` multiplies, times convert,
    /// and a word is not a number.
    #[test]
    fn numbers_read_the_way_they_are_typed() {
        assert_eq!(number("2.5k"), Some(Number { value: 2500.0, seconds: None }));
        assert_eq!(number("300ms").map(|n| n.value * n.seconds.unwrap()), Some(0.3));
        assert_eq!(number(" 1.1s ").map(|n| n.seconds), Some(Some(1.0)));
        assert_eq!(number("+48%").map(|n| n.value), Some(48.0));
        assert_eq!(number("4.0:1").map(|n| n.value), Some(4.0));
        assert_eq!(number("brass"), None);
    }

    /// A typed amount lands on the nearest reading, across a change of
    /// unit; a word or a name on the first reading that starts with it.
    #[test]
    fn a_typed_value_finds_its_reading() {
        let times = [(0.1, "50ms"), (0.2, "300ms"), (0.3, "1.2s"), (0.4, "4.0s")].map(|(a, r)| (a, r.to_string()));
        assert_eq!(pick("0.3s", times.clone().into_iter()), Some(0.2));
        assert_eq!(pick("1s", times.clone().into_iter()), Some(0.3));
        assert_eq!(pick("280", times.into_iter()), Some(0.2));
        let patches = [(0.0, "11 STRINGS 1"), (0.5, "14 BRASS PAD"), (1.0, "21 BRASS 2")].map(|(a, r)| (a, r.to_string()));
        assert_eq!(pick("brass", patches.clone().into_iter()), Some(0.5));
        assert_eq!(pick("kazoo", patches.into_iter()), None);
        let divisions = [(0.0, "1/4  500 ms"), (1.0, "1/8  250 ms"), (2.0, "1/16  125 ms")].map(|(a, r)| (a, r.to_string()));
        assert_eq!(pick("1/8", divisions.into_iter()), Some(1.0));
    }
}
