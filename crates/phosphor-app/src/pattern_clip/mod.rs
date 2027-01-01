//! Pattern clips: a rhythm typed in Strudel's mini-notation — `bd*2 [~ sn]
//! hh*8`, `c3 e3 <g3 a3>` — that plays as a clip of notes.
//!
//! # A clip of notes, with its text
//!
//! A pattern clip is an ordinary MIDI clip whose notes were made from a
//! line of text, and which keeps the text ([`PatternSource`]). Everything
//! that plays or writes a clip — the engine, a render, an export, a freeze,
//! a linked copy — sees notes and nothing else, so a pattern plays exactly
//! as the notes it made would, and an older build opening the song plays
//! them too.
//!
//! One cycle is one bar. The notes are one time round the pattern — a bar,
//! or the few bars `<a b c>` or `/2` take to come back to the start — and
//! the clip loops them ([`super::state::clip_loop`]), so stretching it on
//! the lanes plays more cycles. `<>` and `?` count cycles from the clip's
//! start, not from the song's: moving a clip never changes what it plays.
//!
//! # The text holds while the notes are its own
//!
//! The text is stamped with the notes it made. Anything else that changes
//! them — a recording landing on the clip, a shrink that hides some — makes
//! it an ordinary clip again, because the text no longer says what plays
//! ([`crate::state::Clip::pattern_text`]); `c` in the roll does the same on
//! purpose (a print). No edit anywhere else has to know a pattern exists.

mod clip;
mod euclid;
mod eval;
mod parse;
mod parse_numbers;
mod rat;
mod voice;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_eval;

pub use clip::{landing, PatternSource};
pub use voice::Voice;

use phosphor_core::clip::NoteSnapshot;

use eval::{query, Hap, Stop};
use parse::Node;
use rat::Rat;

/// The longest a pattern takes to come round, in bars. `<a b c d e>` inside
/// `<a b c>` is fifteen; past this the clip loops the first 64.
pub const MAX_PERIOD: i64 = 64;

/// How many bars a random drop varies over before it repeats: a pattern
/// with `?` in it loops four bars, so a drop is not the same every bar.
pub const RANDOM_BARS: i64 = 4;

/// The fewest bars a new pattern clip spans — a one-bar clip plays once and
/// stops, which a player coming from live coding reads as broken.
pub const NEW_CLIP_BARS: i64 = 4;

/// The velocity of every note a pattern plays. Mini-notation has no
/// velocity of its own (Strudel sets it with `.gain`); one may come later.
pub const VELOCITY: u8 = 100;

/// The longest text a pattern may be. Far past any line a player types;
/// a longer paste is refused in words rather than read.
pub const MAX_CHARS: usize = 1000;

/// The most notes one time round may hold.
const MAX_NOTES: usize = 4096;

/// The most steps the walk takes: far past any pattern a player writes,
/// and a few milliseconds of work.
const WORK: u32 = 200_000;

/// Why a text does not read, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternError {
    /// The column, from 1, in what was typed.
    pub col: usize,
    what: String,
    hint: Option<String>,
}

impl PatternError {
    #[must_use]
    pub fn new(col: usize, what: impl Into<String>, hint: Option<&str>) -> Self {
        Self { col, what: what.into(), hint: hint.map(str::to_string) }
    }

    /// "`]` without `[` at col 9 · add a [" — the whole of it.
    #[must_use]
    pub fn words(&self) -> String {
        match &self.hint {
            Some(hint) => format!("{} \u{00b7} {hint}", self.short()),
            None => self.short(),
        }
    }

    /// The error and its column, without the hint, for a narrow screen.
    #[must_use]
    pub fn short(&self) -> String {
        format!("{} at col {}", self.what, self.col)
    }
}

/// A pattern, read for one instrument.
#[derive(Debug, Clone)]
pub struct Pattern {
    node: Node,
    /// How many cycles it takes to come back to the start, at most
    /// [`MAX_PERIOD`].
    pub period: i64,
}

impl Pattern {
    /// Read `text` for `voice`. Strudel code pasted whole — `s("bd sn")`,
    /// `note("c e g")` — reads as what is inside its quotes.
    pub fn read(text: &str, voice: &Voice) -> Result<Self, PatternError> {
        let length = text.chars().count();
        if length > MAX_CHARS {
            let what = format!("{length} characters is too long");
            return Err(PatternError::new(MAX_CHARS + 1, what, Some("at most 1000")));
        }
        let (inner, offset) = unwrap(text)?;
        let node = parse::parse(inner, offset, voice)?;
        let period = period(&node).min(i128::from(MAX_PERIOD)) as i64;
        let pattern = Self { node, period };
        // A pattern that reads but cannot be played says so now, while the
        // field is still open, not when it lands.
        pattern.events(Rat::int(pattern.period))?;
        Ok(pattern)
    }

    /// The notes struck in cycles `0..to`, in order.
    fn events(&self, to: Rat) -> Result<Vec<Hap>, PatternError> {
        let mut out = Vec::new();
        let mut budget = WORK;
        let too_many = || PatternError::new(1, "too many notes", Some("slow it down with / or fewer *"));
        match query(&self.node, Rat::ZERO, to, &mut out, &mut budget) {
            Ok(()) => {}
            Err(Stop::TooMany) => return Err(too_many()),
            Err(Stop::TooFine) => return Err(PatternError::new(1, "too finely divided", Some("fewer nested * and /"))),
        }
        out.retain(Hap::is_onset);
        if out.len() > MAX_NOTES {
            return Err(too_many());
        }
        out.sort_by(|a, b| a.whole.0.cmp(&b.whole.0).then(a.note.cmp(&b.note)));
        Ok(out)
    }

    /// How many notes a bar, on average over one time round — what the
    /// field says while it is typed.
    #[must_use]
    pub fn notes_a_bar(&self) -> f64 {
        self.events(Rat::int(self.period)).map_or(0.0, |e| e.len() as f64 / self.period as f64)
    }

    /// The notes for a clip `length` ticks long with bars `bar` ticks long,
    /// in ticks from its start, and the loop they repeat on: one time round
    /// when the clip holds one, else the clip's length of cycles, unlooped.
    pub fn notes(&self, bar: i64, length: i64) -> Result<(Vec<NoteSnapshot>, Option<i64>), PatternError> {
        let round = self.period * bar;
        let (to, span, looped) = if round <= length {
            (Rat::int(self.period), round, Some(round))
        } else {
            (Rat::new(i128::from(length), i128::from(bar)).unwrap_or(Rat::ONE), length, None)
        };
        let mut notes: Vec<NoteSnapshot> = self
            .events(to)?
            .into_iter()
            .map(|hap| {
                let start = hap.whole.0.scaled_round(bar);
                let end = hap.whole.1.scaled_round(bar).min(span);
                NoteSnapshot::new(hap.note, VELOCITY, start, (end - start).max(1))
            })
            .filter(|n| (0..span).contains(&n.start_tick))
            .collect();
        crate::state::Clip::dedup_strikes(&mut notes);
        notes.sort_by_key(|n| (n.start_tick, n.note));
        Ok((notes, looped))
    }

    /// How long a new clip of this pattern is: whole times round, at least
    /// [`NEW_CLIP_BARS`] bars.
    #[must_use]
    pub fn new_clip_bars(&self) -> i64 {
        let rounds = (NEW_CLIP_BARS + self.period - 1) / self.period;
        self.period * rounds.max(1)
    }
}

/// What the pattern field says under the text as it is typed: how it would
/// play — "6 notes a bar · round every 2 bars" — or, as the error, why it
/// would not, without the hint when `narrow`.
pub fn field_words(text: &str, voice: &Voice, narrow: bool) -> Result<String, String> {
    let pattern = Pattern::read(text, voice).map_err(|e| if narrow { e.short() } else { e.words() })?;
    let a_bar = pattern.notes_a_bar();
    let count = if a_bar.fract() == 0.0 { format!("{a_bar:.0}") } else { format!("{a_bar:.1}") };
    let notes = if count == "1" { "note" } else { "notes" };
    let round = match pattern.period {
        1 => String::new(),
        n => format!(" \u{00b7} round every {n} bars"),
    };
    Ok(format!("{count} {notes} a bar{round}"))
}

/// The pattern inside what was typed, and the column before it: quotes
/// and a `s(…)`, `sound(…)` or `note(…)` around it come off.
fn unwrap(text: &str) -> Result<(&str, usize), PatternError> {
    let lead = text.len() - text.trim_start().len();
    let mut inner = text.trim();
    let mut offset = text[..lead].chars().count();
    for call in ["s(", "sound(", "note("] {
        if let Some(rest) = inner.strip_prefix(call) {
            // The call closes after its quoted string: a `)` inside the
            // quotes is the pattern's, one after them is the call's.
            let quoted = rest.chars().next().filter(|q| ['"', '\'', '`'].contains(q));
            let from = quoted.and_then(|q| rest[1..].find(q).map(|at| at + 2)).unwrap_or(0);
            let Some(close) = rest[from..].find(')').map(|at| at + from) else {
                return Err(PatternError::new(offset + 1, format!("`{call}` is never closed"), Some("add a )")));
            };
            if !rest[close + 1..].trim().is_empty() {
                let col = offset + call.len() + rest[..=close].chars().count() + 1;
                return Err(PatternError::new(col, ".fast and friends aren't read", Some("only what's inside the quotes")));
            }
            offset += call.len();
            inner = &rest[..close];
            break;
        }
    }
    if inner.starts_with("n(") {
        return Err(PatternError::new(offset + 1, "n() is scale steps in Strudel", Some("use note() or note names")));
    }
    let lead = inner.len() - inner.trim_start().len();
    offset += inner[..lead].chars().count();
    inner = inner.trim();
    for quote in ['"', '\'', '`'] {
        if let Some(rest) = inner.strip_prefix(quote) {
            let Some(body) = rest.strip_suffix(quote) else {
                return Err(PatternError::new(offset + 1, format!("`{quote}` is never closed"), None));
            };
            return Ok((body, offset + 1));
        }
    }
    Ok((inner, offset))
}

/// How many cycles `node` takes to come back to the start — saturating,
/// the caller caps it at [`MAX_PERIOD`].
fn period(node: &Node) -> i128 {
    const FAR: i128 = 1 << 40;
    let lcm = |a: i128, b: i128| (a / gcd(a, b)).saturating_mul(b).min(FAR);
    match node {
        Node::Note(_) | Node::Rest => 1,
        Node::Seq(steps) => steps.iter().fold(1, |p, (n, _)| lcm(p, period(n))),
        Node::Stack(layers) => layers.iter().fold(1, |p, n| lcm(p, period(n))),
        Node::Euclid(child, ..) => period(child),
        Node::Degrade(child, ..) => lcm(period(child), i128::from(RANDOM_BARS)),
        // `k = p/q` times as fast: the outer cycles T with T·p/q a whole
        // number of the child's periods P.
        Node::Fast(child, k) => {
            let (p, q) = k.parts();
            let pq = period(child).saturating_mul(i128::from(q)).min(FAR);
            (pq / gcd(pq, i128::from(p))).max(1)
        }
    }
}

fn gcd(a: i128, b: i128) -> i128 {
    rat::gcd(a, b).max(1)
}

/// splitmix64's finaliser: every bit in reaches every bit out. The random
/// drop's coin and a clip's stamp of its notes both stir with it.
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
