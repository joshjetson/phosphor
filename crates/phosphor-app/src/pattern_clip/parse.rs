//! Reading a pattern's text into a tree, with every refusal at a column.
//!
//! The grammar is the core of Strudel's and TidalCycles' mini-notation:
//!
//! ```text
//! pattern := stack
//! stack   := seq ("," seq)*            a chord of sequences
//! seq     := (step | ".")*             "." splits it into groups
//! step    := term op* | "_" | "!"      "_" holds the last step, "!" repeats it
//! term    := word | number | "~" | "-" | "[" stack "]" | "<" stack ">"
//! op      := "*" n | "/" n | "!" n | "@" n | "?" [p] | "(" k "," n ["," r] ")" | ":" i
//! ```
//!
//! Words and numbers are resolved to notes here, by the track's [`Voice`],
//! so a drum the kit lacks is refused where it was typed. What the notation
//! has that Phosphor does not read yet — `{}` polymeter, `|` random choice,
//! `..` ranges — is refused by name, never silently skipped.

use super::rat::Rat;
use super::voice::Voice;
use super::PatternError;

/// The most steps a Euclidean rhythm spreads over — the step sequencer's
/// own limit, whose generator this borrows.
pub const MAX_EUCLID_STEPS: u32 = phosphor_core::pattern::MAX_STEPS as u32;

/// The largest factor `*`, `/`, `!` or `@` take: far past any musical
/// use, and small enough that the evaluator's budget is what stops a
/// runaway nesting, not arithmetic.
const MAX_FACTOR: i64 = 128;

/// A pattern, read.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Note(u8),
    Rest,
    /// Steps sharing a cycle by weight.
    Seq(Vec<(Node, Rat)>),
    /// Several at once.
    Stack(Vec<Node>),
    /// Played this many times as fast; below one, slower.
    Fast(Box<Node>, Rat),
    /// Each event dropped with this chance, the coin seeded by the `?`'s
    /// place among the pattern's `?`s.
    Degrade(Box<Node>, f64, u32),
    /// Played on the hits of E(hits, steps), turned by the third number
    /// as Strudel turns it.
    Euclid(Box<Node>, u32, u32, u32),
}

struct Parser<'a> {
    chars: Vec<char>,
    at: usize,
    /// Added to every column: where the text sits inside what was typed,
    /// when a `s("…")` around it was taken off.
    offset: usize,
    voice: &'a Voice,
    seeds: u32,
}

/// Read `text`, whose first character is at column `offset + 1` of what
/// the player typed.
pub fn parse(text: &str, offset: usize, voice: &Voice) -> Result<Node, PatternError> {
    let mut p = Parser { chars: text.chars().collect(), at: 0, offset, voice, seeds: 0 };
    p.skip_space();
    if p.peek().is_none() {
        return Err(PatternError::new(offset + 1, "type a rhythm", Some("like bd*2 [~ sn] hh*4")));
    }
    let node = p.stack(None)?;
    match p.peek() {
        None => Ok(node),
        Some(c) => Err(p.stray(c)),
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn col(&self) -> usize {
        self.offset + self.at + 1
    }

    fn err(&self, col: usize, what: impl Into<String>, hint: Option<&str>) -> PatternError {
        PatternError::new(col, what, hint)
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.at += 1;
        }
    }

    /// A character that has no business where it stands.
    fn stray(&self, c: char) -> PatternError {
        let col = self.col();
        match c {
            ']' => self.err(col, "`]` without `[`", None),
            '>' => self.err(col, "`>` without `<`", None),
            ')' => self.err(col, "`)` without `(`", None),
            '{' | '}' => self.err(col, "`{}` polymeter isn't read yet", Some("use [ ] and < >")),
            '|' => self.err(col, "`|` random choice isn't read yet", Some("try ? to drop notes")),
            '%' => self.err(col, "`%` steps isn't read yet", None),
            _ => self.err(col, format!("can't read `{c}`"), Some("steps are words, numbers, ~ [ ] < >")),
        }
    }

    /// Comma-separated sequences up to `close` (or the end, when `None`).
    fn stack(&mut self, close: Option<(char, usize)>) -> Result<Node, PatternError> {
        let mut layers = vec![self.seq(close)?];
        while self.peek() == Some(',') {
            self.at += 1;
            layers.push(self.seq(close)?);
        }
        Ok(if layers.len() == 1 { layers.pop().unwrap_or(Node::Rest) } else { Node::Stack(layers) })
    }

    /// One sequence: steps until `,`, the closing bracket or the end.
    fn seq(&mut self, close: Option<(char, usize)>) -> Result<Node, PatternError> {
        let mut groups: Vec<Vec<(Node, Rat)>> = vec![Vec::new()];
        loop {
            self.skip_space();
            let Some(c) = self.peek() else {
                if let Some((open, col)) = close {
                    return Err(self.err(col, format!("`{open}` is never closed"), Some(closer_hint(open))));
                }
                break;
            };
            if c == ',' || close.is_some_and(|(open, _)| c == closer(open)) {
                break;
            }
            let steps = groups.last_mut().expect("there is always a group");
            match c {
                '.' if !self.digit_after() => {
                    if self.chars.get(self.at + 1) == Some(&'.') {
                        return Err(self.err(self.col(), "`..` ranges aren't read yet", Some("write the notes out")));
                    }
                    self.at += 1;
                    groups.push(Vec::new());
                }
                '_' => {
                    let col = self.col();
                    self.at += 1;
                    let Some(last) = steps.last_mut() else {
                        return Err(self.err(col, "`_` holds the step before it", Some("there is none here")));
                    };
                    last.1 = last.1.add(Rat::ONE).ok_or_else(|| self.err(col, "held too long", None))?;
                }
                '!' if self.no_number_after() => {
                    let col = self.col();
                    self.at += 1;
                    let Some(last) = steps.last().cloned() else {
                        return Err(self.err(col, "`!` repeats the step before it", Some("there is none here")));
                    };
                    steps.push(last);
                }
                _ => self.step(steps)?,
            }
        }
        let mut groups: Vec<_> = groups.into_iter().filter(|g| !g.is_empty()).collect();
        Ok(match groups.len() {
            0 => Node::Rest,
            1 => Node::Seq(groups.pop().unwrap_or_default()),
            _ => Node::Seq(groups.into_iter().map(|g| (Node::Seq(g), Rat::ONE)).collect()),
        })
    }

    fn digit_after(&self) -> bool {
        self.chars.get(self.at + 1).is_some_and(char::is_ascii_digit)
    }

    fn no_number_after(&self) -> bool {
        !self.digit_after()
    }

    /// A term and its operators, onto `steps`.
    fn step(&mut self, steps: &mut Vec<(Node, Rat)>) -> Result<(), PatternError> {
        let mut node = self.term()?;
        let mut weight = Rat::ONE;
        let mut copies = 1;
        while let Some(op) = self.peek() {
            let col = self.col();
            match op {
                '*' | '/' => {
                    self.at += 1;
                    let by = self.factor(col, op)?;
                    let by = if op == '*' { by } else { Rat::ONE.div(by).ok_or_else(|| self.err(col, "too slow", None))? };
                    node = Node::Fast(Box::new(node), by);
                }
                '@' => {
                    self.at += 1;
                    weight = self.factor(col, op)?;
                }
                '!' if self.digit_after() => {
                    self.at += 1;
                    let n = self.whole(col, "`!` takes how many times", 1, MAX_FACTOR)?;
                    copies = n as usize;
                }
                '?' => {
                    self.at += 1;
                    let chance = if self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                        let (text, at) = self.number_text();
                        match text.parse::<f64>() {
                            Ok(p) if (0.0..=1.0).contains(&p) => p,
                            _ => return Err(self.err(at, format!("`?{text}` is not a chance"), Some("from 0 to 1, like ?0.3"))),
                        }
                    } else {
                        0.5
                    };
                    node = Node::Degrade(Box::new(node), chance, self.seeds);
                    self.seeds += 1;
                }
                '(' => {
                    self.at += 1;
                    node = self.euclid(node, col)?;
                }
                ':' => return Err(self.err(col, "`:` picks a drum's second sound", Some("write bd:1 or sn:1 on a drum"))),
                _ => break,
            }
        }
        for _ in 0..copies {
            steps.push((node.clone(), weight));
        }
        Ok(())
    }

    /// `(hits,steps[,rotation])`, after its `(` at `col`.
    fn euclid(&mut self, node: Node, col: usize) -> Result<Node, PatternError> {
        let hint = Some("like bd(3,8) or bd(3,8,2)");
        let mut nums = Vec::new();
        loop {
            self.skip_space();
            let here = self.col();
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                let what = if self.peek() == Some('-') { "negative hits aren't read yet" } else { "`(` needs two or three numbers" };
                return Err(self.err(if nums.is_empty() { col } else { here }, what, hint));
            }
            nums.push(self.whole(here, "a rhythm takes whole numbers", 0, i64::from(u32::MAX))? as u32);
            self.skip_space();
            match self.peek() {
                Some(',') if nums.len() < 3 => self.at += 1,
                Some(')') if nums.len() >= 2 => {
                    self.at += 1;
                    break;
                }
                None => return Err(self.err(col, "`(` is never closed", hint)),
                _ => return Err(self.err(self.col(), "`(` needs two or three numbers", hint)),
            }
        }
        let (hits, steps) = (nums[0], nums[1]);
        if steps == 0 || steps > MAX_EUCLID_STEPS {
            return Err(self.err(col, format!("a rhythm has 1 to {MAX_EUCLID_STEPS} steps"), hint));
        }
        if hits > steps {
            return Err(self.err(col, format!("{hits} hits won't fit in {steps} steps"), hint));
        }
        let rotation = nums.get(2).map_or(0, |r| r % steps);
        Ok(Node::Euclid(Box::new(node), hits, steps, rotation))
    }

    /// A word, a number, a rest or a bracketed group.
    fn term(&mut self) -> Result<Node, PatternError> {
        let col = self.col();
        let c = self.peek().unwrap_or(' ');
        match c {
            '~' => {
                self.at += 1;
                Ok(Node::Rest)
            }
            '-' if !self.digit_after() => {
                self.at += 1;
                Ok(Node::Rest)
            }
            '[' | '<' => {
                self.at += 1;
                let inner = self.stack(Some((c, col)))?;
                self.at += 1; // the closer, which `seq` stopped on
                if c == '[' {
                    return Ok(inner);
                }
                // `<a b c>` is `[a b c]/3`: one step a cycle. A chord of
                // sequences inside takes each at its own pace.
                Ok(slow_each(inner))
            }
            c if c.is_ascii_digit() => {
                let (text, _) = self.number_text();
                match text.parse::<u32>() {
                    Ok(n) if n <= 127 => Ok(Node::Note(n as u8)),
                    Ok(_) => Err(self.err(col, format!("note {text} is past 127"), None)),
                    Err(_) => Err(self.err(col, format!("`{text}` is not a note number"), Some("whole numbers, 0 to 127"))),
                }
            }
            c if c.is_alphabetic() => {
                let start = self.at;
                while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '#') {
                    self.at += 1;
                }
                let word: String = self.chars[start..self.at].iter().collect();
                let index = if self.peek() == Some(':') && self.digit_after() {
                    self.at += 1;
                    let here = self.col();
                    Some(self.whole(here, "`:` takes a whole number", 0, 9)? as u8)
                } else {
                    None
                };
                self.voice.resolve(&word, index).map(Node::Note).map_err(|(what, hint)| self.err(col, what, hint.as_deref()))
            }
            _ => Err(self.stray(c)),
        }
    }

    /// The digits (and one decimal point) at the cursor, and their column.
    fn number_text(&mut self) -> (String, usize) {
        let col = self.col();
        let start = self.at;
        let mut dot = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || (c == '.' && !dot && self.digit_after()) {
                dot |= c == '.';
                self.at += 1;
            } else {
                break;
            }
        }
        (self.chars[start..self.at].iter().collect(), col)
    }

    /// A positive factor after `op` at `col`: `2`, `1.5`, `0.25`.
    fn factor(&mut self, col: usize, op: char) -> Result<Rat, PatternError> {
        let hint = Some(match op {
            '*' => "like hh*4",
            '/' => "like bd/2",
            _ => "like bd@3",
        });
        if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
            return Err(self.err(col, format!("`{op}` needs a number after it"), hint));
        }
        let (text, _) = self.number_text();
        let (whole, frac) = text.split_once('.').unwrap_or((&text, ""));
        if frac.len() > 3 || whole.len() > 4 {
            return Err(self.err(col, format!("`{op}{text}` is too fine"), hint));
        }
        let den = 10i128.pow(frac.len() as u32);
        let num = format!("{whole}{frac}").parse::<i128>().unwrap_or(0);
        match Rat::new(num, den) {
            Some(r) if r.is_positive() && r <= Rat::int(MAX_FACTOR) => Ok(r),
            Some(r) if r.is_positive() => Err(self.err(col, format!("`{op}{text}` is past {MAX_FACTOR}"), hint)),
            _ => Err(self.err(col, format!("`{op}0` would play nothing"), hint)),
        }
    }

    /// A whole number from `lo` to `hi` at the cursor.
    fn whole(&mut self, col: usize, what: &str, lo: i64, hi: i64) -> Result<i64, PatternError> {
        let (text, _) = self.number_text();
        match text.parse::<i64>() {
            Ok(n) if (lo..=hi).contains(&n) => Ok(n),
            _ => {
                let range = format!("{lo} to {hi}");
                Err(self.err(col, what.to_string(), (hi <= 999).then_some(range.as_str())))
            }
        }
    }
}

fn closer(open: char) -> char {
    if open == '[' { ']' } else { '>' }
}

fn closer_hint(open: char) -> &'static str {
    if open == '[' { "add a ]" } else { "add a >" }
}

/// `<…>`: each sequence in it slowed by its own weight, one step a cycle.
fn slow_each(node: Node) -> Node {
    match node {
        Node::Stack(layers) => Node::Stack(layers.into_iter().map(slow_each).collect()),
        Node::Seq(steps) => {
            let total = steps.iter().try_fold(Rat::ZERO, |sum, (_, w)| sum.add(*w)).unwrap_or(Rat::ONE);
            let slower = Rat::ONE.div(total).unwrap_or(Rat::ONE);
            Node::Fast(Box::new(Node::Seq(steps)), slower)
        }
        other => other,
    }
}
