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

/// The largest factor `*`, `/`, `!` or `@` take: far past any musical
/// use, and small enough that the evaluator's budget is what stops a
/// runaway nesting, not arithmetic.
pub(super) const MAX_FACTOR: i64 = 128;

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
    /// Played on the steps whose bits are set, of this many steps — a
    /// Euclidean rhythm, turned and inverted already ([`super::euclid`]).
    Euclid(Box<Node>, u64, u32),
}

/// How many brackets may sit inside each other. Reading and playing a
/// pattern walk it by recursion, and a pasted `[[[[…` thousands deep would
/// run the stack out and take the whole program down, not just refuse.
pub const MAX_NESTING: usize = 64;

/// How deep the tree may grow counting operators too (`bd*2*2*2…` nests
/// as deep as brackets do): each bracket counts three — its sequence, its
/// chord, its `<>` — and each operator one.
const MAX_DEPTH: usize = 256;

/// The most steps `!` and `!n` may copy in all: `[[[bd!128]!128]!128]`
/// would otherwise be two million steps before anything plays.
const MAX_STEPS_COPIED: usize = 20_000;

/// The reader: the text, the cursor, and the limits spent so far. Its
/// number reading is in `parse_numbers`.
pub(super) struct Parser<'a> {
    pub(super) chars: Vec<char>,
    pub(super) at: usize,
    /// Added to every column: where the text sits inside what was typed,
    /// when a `s("…")` around it was taken off.
    offset: usize,
    voice: &'a Voice,
    seeds: u32,
    /// Brackets open around the cursor.
    brackets: usize,
    /// How deep the tree is along the cursor's path — see [`MAX_DEPTH`].
    depth: usize,
    /// Steps copied by `!` so far — see [`MAX_STEPS_COPIED`].
    copied: usize,
}

/// Read `text`, whose first character is at column `offset + 1` of what
/// the player typed.
pub fn parse(text: &str, offset: usize, voice: &Voice) -> Result<Node, PatternError> {
    let mut p = Parser { chars: text.chars().collect(), at: 0, offset, voice, seeds: 0, brackets: 0, depth: 0, copied: 0 };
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
    pub(super) fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    pub(super) fn col(&self) -> usize {
        self.offset + self.at + 1
    }

    pub(super) fn err(&self, col: usize, what: impl Into<String>, hint: Option<&str>) -> PatternError {
        PatternError::new(col, what, hint)
    }

    pub(super) fn skip_space(&mut self) {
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
                    self.copy(&last.0, 1, col)?;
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

    pub(super) fn digit_after(&self) -> bool {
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
        let mut copies_col = 0;
        let before = self.depth;
        while let Some(op) = self.peek() {
            let col = self.col();
            if matches!(op, '*' | '/' | '?' | '(') {
                self.deeper(col, 1)?;
            }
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
                    copies_col = col;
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
                // A step glued to the next — `60*1e9`, `bd(3,8)sn` — is two
                // steps written as one: said, not read as a second note.
                c if c.is_alphanumeric() || matches!(c, '~' | '[' | '<') => {
                    return Err(self.err(col, format!("put a space before `{c}`"), Some("steps are apart, like bd sn")));
                }
                _ => break,
            }
        }
        self.depth = before;
        if copies > 1 {
            self.copy(&node, copies - 1, copies_col)?;
        }
        for _ in 0..copies {
            steps.push((node.clone(), weight));
        }
        Ok(())
    }

    /// Go `by` deeper into the tree at `col`, refusing past [`MAX_DEPTH`].
    fn deeper(&mut self, col: usize, by: usize) -> Result<(), PatternError> {
        self.depth += by;
        if self.depth > MAX_DEPTH {
            return Err(self.err(col, "too deeply nested", Some("fewer operators on one step")));
        }
        Ok(())
    }

    /// Count `times` more copies of `node` against [`MAX_STEPS_COPIED`].
    fn copy(&mut self, node: &Node, times: usize, col: usize) -> Result<(), PatternError> {
        let size = node_count(node, MAX_STEPS_COPIED + 1);
        self.copied = self.copied.saturating_add(size.saturating_mul(times));
        if self.copied > MAX_STEPS_COPIED {
            return Err(self.err(col, "too many steps copied", Some("fewer or smaller ! copies")));
        }
        Ok(())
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
                self.brackets += 1;
                if self.brackets > MAX_NESTING {
                    return Err(self.err(col, "too deeply nested", Some("at most 64 brackets inside each other")));
                }
                let before = self.depth;
                self.deeper(col, 3)?;
                let inner = self.stack(Some((c, col)))?;
                self.brackets -= 1;
                self.depth = before;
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
}

fn closer(open: char) -> char {
    if open == '[' { ']' } else { '>' }
}

fn closer_hint(open: char) -> &'static str {
    if open == '[' { "add a ]" } else { "add a >" }
}

/// How many nodes `node` holds, counted no further than `limit` — what a
/// `!` copy costs. The tree is at most [`MAX_DEPTH`] deep, so the walk's
/// recursion is bounded.
fn node_count(node: &Node, limit: usize) -> usize {
    let mut count = 1;
    let children: Vec<&Node> = match node {
        Node::Note(_) | Node::Rest => Vec::new(),
        Node::Seq(steps) => steps.iter().map(|(n, _)| n).collect(),
        Node::Stack(layers) => layers.iter().collect(),
        Node::Fast(child, _) | Node::Degrade(child, ..) | Node::Euclid(child, ..) => vec![child],
    };
    for child in children {
        if count > limit {
            break;
        }
        count += node_count(child, limit - count.min(limit));
    }
    count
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
